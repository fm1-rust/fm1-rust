// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! The WL82 has one physical radio. Choose its use on CPU0 before starting
//! audio or CPU1. Selecting a client consumes the port without touching
//! hardware. The client's start operation runs the common V15 program once.
//!
//! With the `bluetooth` feature, pass [`RadioPort::bluetooth`]'s result
//! to the BLE driver. The radio remains reserved until reset, even if
//! calibration fails or the client is dropped.

#![cfg_attr(
    not(fm1),
    allow(dead_code, reason = "Only the board starts the physical radio")
)]

#[allow(
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    reason = "Calibration reproduces the signed and unsigned arithmetic of the trim tables"
)]
mod calibration;
mod registers;
#[allow(
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    reason = "RF program counters and field indices follow the fixed V15 table format"
)]
mod rf;
#[allow(
    non_upper_case_globals,
    reason = "Keep the original names of the imported RF tables"
)]
mod tables;

use crate::{Token, bluetooth::BluetoothPort, power::SupplySetup};
pub(crate) use registers::{CYCLES_PER_US, elapsed_us};
pub(crate) use rf::{Rf, Step, Trace};

/// The unique CPU0 owner of the idle WL82 and its startup resources.
///
/// ```
/// fn select(board: fm1::Board) -> fm1::bluetooth::BluetoothPort {
///     board.radio.bluetooth()
/// }
/// ```
///
/// ```compile_fail,E0382
/// fn select_twice(board: fm1::Board) {
///     let first = board.radio.bluetooth();
///     let second = board.radio.bluetooth();
/// }
/// ```
///
/// ```compile_fail,E0277
/// fn require_send<T: Send>() {}
/// require_send::<fm1::radio::RadioPort>();
/// ```
pub struct RadioPort {
    // Keep the original outcome even if the public diagnostic is overwritten.
    pub(super) supply_setup: SupplySetup,
    pub(super) startup: Startup,
    #[cfg(fm1)]
    pub(super) baseband: wl82_pac::Baseband,
    #[cfg(fm1)]
    pub(super) rng: wl82_pac::Rng,
    #[cfg(fm1)]
    pub(super) aes: wl82_pac::Aes,
}

impl core::fmt::Debug for RadioPort {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("RadioPort").finish_non_exhaustive()
    }
}

impl RadioPort {
    /// Reserve the radio for Bluetooth LE. Calibration and interrupt
    /// installation remain deferred until [`BluetoothPort::start`].
    #[must_use]
    pub fn bluetooth(self) -> BluetoothPort {
        BluetoothPort(self)
    }
}

/// The sole right to run the V15 program. Neither the clock selector nor
/// the calibration workspace is needed by steady-state interrupt handlers.
pub(crate) struct Startup {
    _core: Token,
    #[cfg(fm1)]
    clock: wl82_pac::Clock,
}

#[derive(Debug, Eq, PartialEq)]
pub(crate) struct SpiTimeout;

impl Startup {
    pub(super) fn new(#[cfg(fm1)] clock: wl82_pac::Clock) -> Self {
        Self {
            _core: Token::new(),
            #[cfg(fm1)]
            clock,
        }
    }

    // Exercise the real clock and path sequence with reset trims. This
    // lets Miri check the modem handoff without interpreting V15 polling.
    #[cfg(test)]
    pub(crate) fn enable_uncalibrated_path(self) -> Rf {
        registers::enable_path(self);
        Rf::new()
    }

    // Called before either radio vector can run. Keep the modem writes
    // between V15 sections 14 and 15, even on measurement failure. The
    // caller completes baseband setup before acting on the result. A
    // stuck SPI bus instead aborts before enabling the radio path.
    pub(crate) fn configure(
        self,
        trace: &mut Trace,
        modem: impl FnOnce(&Rf),
    ) -> Result<bool, SpiTimeout> {
        trace.step(Step::RfInit);
        let mut rf = Rf::new();
        rf.run(&rf::TRIMS, trace)?;
        rf.section(14, trace);
        registers::enable_path(self);

        modem(&rf);
        rf.section(15, trace);
        Ok(rf.successful())
    }
}

#[cfg(fm1)]
pub(crate) fn cpu1_active() -> bool {
    let c1_con = crate::registers::read(0x01ee_e004);
    crate::cpu1_hold::LIVE_REPLY.load(core::sync::atomic::Ordering::Relaxed) != 0
        || c1_con & 0xa == 8
}

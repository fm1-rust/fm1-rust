// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Leo Kuroshita (@kurogedelic), Hügelton Instruments
//! Byte input from the FM-1's TRS MIDI jack on PH8 (UART1, 31,250 baud).
//! The board wiring and PLL setup follow Felucca's `chip/fm1_uart.h`.

use crate::time;
use core::fmt;
use embedded_hal_nb::{nb, serial};
use wl82_hal::uart::{Batch, Uart1};

#[cfg(feature = "midly")]
mod events;
mod hw;
#[cfg(kani)]
mod proofs;
#[cfg(feature = "midly")]
pub use events::{MidlyRx, midly};
#[cfg(feature = "embedded-io")]
mod blocking;
#[cfg(feature = "embedded-io")]
pub use blocking::Blocking;

const RING: u32 = 1 << u8::BITS;
const WATERMARK: u32 = 8;
const READ_CHUNK: usize = 32;

// Before the next watermark, up to seven newer bytes may be present
// without a pending event. Reserve room for them even during a copy.
const MAX_BACKLOG: u32 = RING - (WATERMARK - 1);
const _: () = assert!(READ_CHUNK <= MAX_BACKLOG as usize);

/// A discontinuity in the incoming serial stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RxError {
    /// Unread bytes may have been overwritten or the receive count was
    /// ambiguous. The receiver discards the backlog and restarts at a known
    /// position. Discard the parser's running status and any held notes.
    Overrun,
}

impl fmt::Display for RxError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("TRS MIDI receive overrun")
    }
}
impl core::error::Error for RxError {}

impl serial::Error for RxError {
    fn kind(&self) -> serial::ErrorKind {
        serial::ErrorKind::Overrun
    }
}

#[derive(Debug)]
struct Stamp {
    cycles: u32,
    ticks: u32,
}

impl Stamp {
    fn now() -> Self {
        Self {
            cycles: time::cycles(),
            ticks: time::ticks(),
        }
    }

    fn count_may_have_wrapped(&self, now: &Self) -> bool {
        // At 31,250 baud and ten bits per byte, 16 seconds allow 50,000
        // bytes. Even with seven previously hidden bytes this is below
        // the 65,536 needed to wrap HRXCNT. The coarse clock also covers
        // absences spanning an entire TIMER4 revolution.
        now.cycles.wrapping_sub(self.cycles) >= 16 * time::Timers::CRYSTAL_HZ
            || now.ticks.wrapping_sub(self.ticks) >= 16 * time::Timers::TICK_HZ
    }
}

/// The unused TRS input. Holding or dropping this port leaves UART1 and
/// PH8 untouched. Only the board can construct it.
///
/// ```compile_fail,E0277
/// fn require_send<T: Send>() {}
/// require_send::<fm1::trs_midi::TrsMidiPort>();
/// ```
#[derive(Debug)]
pub struct TrsMidiPort(Uart1);

impl TrsMidiPort {
    pub(crate) fn new(#[cfg(fm1)] port: wl82_pac::Uart1) -> Self {
        #[cfg(fm1)]
        return Self(Uart1::new(port));
        #[cfg(not(fm1))]
        Self(hw::simulated())
    }

    /// Route PH8 to UART1 and start receiving MIDI at 31,250 baud.
    /// The receiver operates independently of USB MIDI.
    #[must_use]
    pub fn into_rx(self) -> TrsMidiRx {
        let (port, checked) = hw::start(self.0);
        TrsMidiRx {
            port,
            cursor: 0,
            available: 0,
            checked,
        }
    }
}

/// The exclusive CPU0 reader for UART1. Drop requests a stop. The DMA
/// ring remains reserved until reset, even if the receiver is forgotten.
#[derive(Debug)]
pub struct TrsMidiRx {
    port: hw::Receiver,
    cursor: u8,
    available: u32,
    checked: Stamp,
}

impl TrsMidiRx {
    fn restart(&mut self) {
        // Count time spent preempted immediately after enabling DMA.
        self.checked = Stamp::now();
        self.port.restart();
        self.cursor = 0;
        self.available = 0;
    }

    fn collect(&mut self) -> Result<(), RxError> {
        let before = Stamp::now();
        let batch = self.port.capture();
        // A watermark with a short count signals ambiguity. A full turn
        // plus eight bytes could otherwise look like a fresh batch. Use
        // the time after capture for this test and the time before it as
        // the conservative start of the next interval.
        let uncertain = batch.is_some_and(|b| {
            b.watermark
                && (u32::from(b.bytes) < WATERMARK
                    || self.checked.count_may_have_wrapped(&Stamp::now()))
        });
        self.checked = before;
        let bytes = batch.map_or(0, |Batch { bytes, .. }| u32::from(bytes));
        self.available = self.available.saturating_add(bytes);
        if uncertain || self.available > MAX_BACKLOG {
            self.restart();
            return Err(RxError::Overrun);
        }
        Ok(())
    }

    /// Copy up to 32 available bytes in wire order. `Ok(0)` means that the
    /// destination is empty or there is no completed batch. The ring holds
    /// about 80 ms of continuous traffic. Empty reads skip polling.
    ///
    /// If a custom runtime stops the BSP's TIMER5 clock, keep the time
    /// between polls strictly below one TIMER4 revolution (about 179 s),
    /// including preemption and idle time. A full revolution can look like
    /// zero elapsed time and hide a wrapped receive count.
    ///
    /// # Errors
    /// Returns [`RxError::Overrun`] before publishing bytes across a gap.
    /// The destination is unchanged on error.
    pub fn try_read(&mut self, out: &mut [u8]) -> Result<usize, RxError> {
        if out.is_empty() {
            return Ok(0);
        }
        self.collect()?;
        let n = out.len().min(READ_CHUNK).min(self.available as usize);
        if n != 0 {
            let mut stage = [0; READ_CHUNK];
            hw::copy(self.cursor, &mut stage[..n]);
            // A higher-priority task can preempt the copy long enough to lap
            // our original cursor. Retain that cursor until validation ends.
            self.collect()?;
            out[..n].copy_from_slice(&stage[..n]);
            #[allow(
                clippy::cast_possible_truncation,
                reason = "n is at most READ_CHUNK (32)"
            )]
            let taken = n as u8;
            self.cursor = self.cursor.wrapping_add(taken);
            self.available = self.available.saturating_sub(u32::from(taken));
        }
        Ok(n)
    }

    /// Decode live MIDI events with a small fixed buffer.
    #[cfg(feature = "midly")]
    #[must_use]
    pub fn into_midly(self) -> MidlyRx {
        MidlyRx::new(self)
    }

    /// Borrow the receiver for blocking `embedded_io::Read`.
    #[cfg(feature = "embedded-io")]
    #[must_use]
    pub fn blocking(&mut self) -> Blocking<'_> {
        Blocking(self)
    }
}

impl serial::ErrorType for TrsMidiRx {
    type Error = RxError;
}

impl serial::Read<u8> for TrsMidiRx {
    fn read(&mut self) -> nb::Result<u8, RxError> {
        let mut byte = [0];
        match self.try_read(&mut byte)? {
            0 => Err(nb::Error::WouldBlock),
            _ => Ok(byte[0]),
        }
    }
}

#[cfg(test)]
mod tests;

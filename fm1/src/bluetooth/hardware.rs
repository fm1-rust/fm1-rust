// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! WL82 driver and CPU0 interrupt boundary for the FM-1.
//!
//! The adapter serializes access to the radio and its software state. The
//! baseband control block and DMA slots stay in the fixed WL82 memory window.
//! Interrupts dispatch to advertising, scanning, initiating, or a connection.
//! Each role can change during a handler callback.
//!
//! See the BSP README for the origin of the translated radio code.

#![cfg_attr(
    not(fm1),
    allow(
        dead_code,
        reason = "Only the board installs the radio and interrupt handlers"
    )
)]

pub(super) mod adapter;
mod advertising;
mod baseband;
#[allow(
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    reason = "Calibration reproduces the signed and unsigned arithmetic of the trim tables"
)]
mod calibration;
mod connection;
mod dma;
mod initiating;
mod interrupts;
mod registers;
#[allow(
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    reason = "RF program counters and field indices follow the fixed V15 table format"
)]
mod rf;
mod scanning;
mod state;
#[allow(
    non_upper_case_globals,
    reason = "Keep the original names of the four imported RF tables"
)]
mod tables;

use crate::registers::csync as sync_peripherals;
use adapter::Radio;
use core::sync::atomic::{Ordering, compiler_fence};
use state::Mode;

unsafe extern "C" {
    #[link_name = "fm1_irq_save"]
    fn save_interrupts() -> u32;
    #[link_name = "fm1_set_icfg"]
    fn restore_interrupts(saved: u32);
    static isr_ble_event: u8;
    static isr_ble_rx: u8;
}

fn compiler_barrier() {
    compiler_fence(Ordering::SeqCst);
}

#[cfg(fm1)]
fn cpu1_active() -> bool {
    crate::cpu1_hold::LIVE_REPLY.load(Ordering::Relaxed) != 0
}

/// # Safety
/// Enter only from the CPU0 BLE event vector in `ble_entry.S` with the
/// interrupted context saved and both BLE vectors unable to nest.
#[cfg(fm1)]
// SAFETY: This is the unique event entry point called by ble_entry.S.
#[unsafe(no_mangle)]
unsafe extern "C" fn ble_wl82_event_irq() {
    // SAFETY: Startup initializes the radio before enabling this vector.
    unsafe { adapter::dispatch(false) }
}

/// # Safety
/// Enter only from the CPU0 BLE RX vector in `ble_entry.S` with the
/// interrupted context saved and both BLE vectors unable to nest.
#[cfg(fm1)]
// SAFETY: This is the unique RX entry point called by ble_entry.S.
#[unsafe(no_mangle)]
unsafe extern "C" fn ble_wl82_rx_irq() {
    // SAFETY: Startup initializes the radio before enabling this vector.
    unsafe { adapter::dispatch(true) }
}

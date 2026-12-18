// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! WL82 driver and CPU0 interrupt boundary for the FM-1.
//!
//! The adapter serializes access to the radio and its software state. The
//! baseband control block and DMA slots stay in the fixed WL82 memory window.
//! Interrupts dispatch to advertising, scanning, initiating, or a connection.
//! Each role can change during a handler callback.
//!
//! See the BSP README for the origin of the translated radio code.

#![allow(nonstandard_style, dead_code, unused_assignments, unused_variables)]
#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_lossless,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]
#![warn(clippy::unnecessary_cast)]

pub(super) mod adapter;
mod advertising;
mod baseband;
mod calibration;
mod connection;
mod dma;
mod initiating;
mod interrupts;
mod registers;
mod rf;
mod scanning;
mod state;
mod tables;

use crate::registers::csync as sync_peripherals;
use adapter::Radio;
use core::sync::atomic::{AtomicU32, Ordering, compiler_fence};
use state::Mode;

unsafe extern "C" {
    #[link_name = "fm1_ble_irq_save"]
    fn save_interrupts() -> u32;
    #[link_name = "fm1_set_icfg"]
    fn restore_interrupts(saved: u32);
    static fm1_cpu1_live_reply: AtomicU32;
    static isr_ble_event: u8;
    static isr_ble_rx: u8;
}

fn fm1_ble_compiler_barrier() {
    compiler_fence(Ordering::SeqCst);
}

fn cpu1_active() -> bool {
    // SAFETY: The BSP owns this aligned atomic for the duration of the boot.
    unsafe { fm1_cpu1_live_reply.load(Ordering::Relaxed) != 0 }
}

// SAFETY: ble_entry.S calls these unique symbols after saving the CPU
// context. Both vectors run on CPU0 at equal priority and cannot nest.
#[cfg(fm1)]
#[unsafe(no_mangle)]
unsafe extern "C" fn ble_wl82_event_irq() {
    // SAFETY: Startup initializes the radio before enabling this vector.
    unsafe { adapter::dispatch(false) }
}

#[cfg(fm1)]
#[unsafe(no_mangle)]
unsafe extern "C" fn ble_wl82_rx_irq() {
    // SAFETY: Startup initializes the radio before enabling this vector.
    unsafe { adapter::dispatch(true) }
}

//! Platform hooks required when linking the stack into FM-1 firmware.
//! Rust callers and their implementations must use the same toolchain.
//! The two ISR symbols supply vector addresses and are never called by Rust.

use core::sync::atomic::{Ordering, compiler_fence};

pub(crate) fn fm1_ble_compiler_barrier() {
    compiler_fence(Ordering::SeqCst);
}

#[cfg(test)]
pub(crate) use crate::stack::simulation::{
    fm1_ble_link, fm1_ble_pairing_allowed, fm1_ble_rx, fm1_ble_tx_peek, fm1_ble_tx_pop,
};

#[cfg(not(test))]
unsafe extern "Rust" {
    pub(crate) fn fm1_ble_pairing_allowed() -> i32;
    pub(crate) fn fm1_ble_tx_peek(time_ms: *mut u32) -> u32;
    pub(crate) fn fm1_ble_tx_pop();
    pub(crate) fn fm1_ble_rx(packet: u32, time_ms: u16, last_ms: u16);
    pub(crate) fn fm1_ble_link(connected: u32, subscribed: u32, initiating: u32);
}

unsafe extern "Rust" {
    pub(crate) fn fm1_ble_cpu1_active() -> u32;
    #[link_name = "fm1_ble_save_interrupts"]
    pub(crate) fn save_interrupts() -> u32;
    #[link_name = "fm1_ble_restore_interrupts"]
    pub(crate) fn restore_interrupts(saved: u32);
    #[link_name = "fm1_ble_sync_peripherals"]
    pub(crate) fn sync_peripherals();
    pub(crate) static isr_ble_event: u8;
    pub(crate) static isr_ble_rx: u8;
}

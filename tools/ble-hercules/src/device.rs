//! Board and assembly boundary for the standalone firmware. Only the entry
//! stubs use the hardware calling convention. The stack uses Rust throughout.

use core::sync::atomic::{AtomicU32, Ordering};

unsafe extern "C" {
    fn fm1_ble_irq_save() -> u32;
    fn fm1_set_icfg(saved: u32);
    fn fm1_csync();
    static fm1_cpu1_live_reply: AtomicU32;
}

// SAFETY: This firmware provides a single definition of each Rust hook
// imported by fm1-bluetooth's platform module with matching signatures.
#[unsafe(no_mangle)]
fn fm1_ble_pairing_allowed() -> i32 {
    i32::from(cfg!(feature = "pairing"))
}

#[unsafe(no_mangle)]
fn fm1_ble_cpu1_active() -> u32 {
    // SAFETY: The BSP owns the aligned atomic for the duration of the boot.
    unsafe { fm1_cpu1_live_reply.load(Ordering::Relaxed) }
}

#[unsafe(no_mangle)]
unsafe fn fm1_ble_save_interrupts() -> u32 {
    // SAFETY: Called on CPU0. Return the full prior mask to the caller.
    unsafe { fm1_ble_irq_save() }
}

#[unsafe(no_mangle)]
unsafe fn fm1_ble_restore_interrupts(saved: u32) {
    // SAFETY: The stack supplies the prior CPU0 mask from the matched save.
    unsafe { fm1_set_icfg(saved) }
}

#[unsafe(no_mangle)]
unsafe fn fm1_ble_sync_peripherals() {
    // SAFETY: The runtime provides a register synchronization barrier.
    unsafe { fm1_csync() }
}

// SAFETY: entry.S calls these unique symbols after saving the CPU context.
// Both IRQs run on CPU0 at equal priority and cannot nest.
#[unsafe(no_mangle)]
unsafe extern "C" fn ble_wl82_event_irq() {
    // SAFETY: The radio is initialized before the event IRQ is enabled.
    unsafe { crate::stack::driver::ble_wl82_event_irq() }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ble_wl82_rx_irq() {
    // SAFETY: The radio is initialized before the receive IRQ is enabled.
    unsafe { crate::stack::driver::ble_wl82_rx_irq() }
}

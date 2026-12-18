// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! CPU0 critical sections for the foreground monitors. RTICX supplies its own.

unsafe extern "C" {
    fn fm1_ble_irq_save() -> u32;
    fn fm1_set_icfg(saved: u32);
}

struct Cpu0;
critical_section::set_impl!(Cpu0);

// SAFETY: This application runs solely on CPU0 and never starts CPU1.
// The BSP shims mask all local interrupts and restore the saved ICFG
// register, including the already-disabled case for nested sections.
unsafe impl critical_section::Impl for Cpu0 {
    unsafe fn acquire() -> u32 {
        // SAFETY: This returns the previous ICFG and masks CPU0 interrupts.
        unsafe { fm1_ble_irq_save() }
    }

    unsafe fn release(saved: u32) {
        // SAFETY: Each release restores its matching acquire in LIFO order.
        unsafe { fm1_set_icfg(saved) };
    }
}

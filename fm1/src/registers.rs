//! Private AC791N register access. All addresses are aligned 32-bit MMIO.
//! Hardware handles are constructed only by the CPU0 startup path.

/// The AC791N has a 32-bit address bus. Host fixtures model the low register word.
#[cfg_attr(target_pointer_width = "64", allow(clippy::cast_possible_truncation))]
pub(crate) fn bus_address<T>(ptr: *const T) -> u32 {
    ptr.addr() as u32
}

/// Order CPU writes before notifying a peripheral or the bootloader.
pub(crate) fn csync() {
    #[cfg(fm1)]
    {
        unsafe extern "C" {
            // The shim only issues CSYNC and has no caller preconditions.
            safe fn fm1_csync();
        }
        fm1_csync();
    }
}

/// Order CPU loads around DMA reads. The driver still owns the buffer protocol.
pub(crate) fn ssync() {
    #[cfg(fm1)]
    {
        unsafe extern "C" {
            safe fn fm1_ssync();
        }
        fm1_ssync();
    }
}

/// Serialize a short CPU0 register sequence against interrupt handlers.
/// This does not stop DMA or CPU1.
#[inline]
pub(crate) fn with_interrupts_masked<T>(f: impl FnOnce() -> T) -> T {
    #[cfg(fm1)]
    let _restore = {
        struct Restore(u32);
        impl Drop for Restore {
            fn drop(&mut self) {
                unsafe extern "C" {
                    fn fm1_set_icfg(saved: u32);
                }
                // SAFETY: Restore the exact ICFG saved by this CPU0 scope,
                // including a previously masked interrupt state.
                unsafe { fm1_set_icfg(self.0) };
            }
        }
        unsafe extern "C" {
            fn fm1_irq_save() -> u32;
        }
        // SAFETY: The guard restores CPU0's ICFG before leaving this scope.
        Restore(unsafe { fm1_irq_save() })
    };
    f()
}

pub(crate) const PA: usize = 0x50000;
pub(crate) const PB: usize = 0x50040;
#[cfg(any(feature = "audio", test))]
pub(crate) const PC: usize = 0x50080;
pub(crate) const PH: usize = 0x501c0;
pub(crate) const OUT: usize = 0;
pub(crate) const IN: usize = 4;
pub(crate) const DIR: usize = 8;
pub(crate) const DIE: usize = 12;
pub(crate) const PU: usize = 16;
pub(crate) const PD: usize = 20;
pub(crate) const HD0: usize = 24;
pub(crate) const HD: usize = 28;

#[cfg(not(test))]
pub(crate) fn read(addr: usize) -> u32 {
    // SAFETY: the BSP supplies word-aligned addresses of readable AC791N registers.
    unsafe { core::ptr::read_volatile(addr as *const u32) }
}
#[cfg(not(test))]
pub(crate) fn write(addr: usize, value: u32) {
    // SAFETY: the BSP supplies writable, word-aligned registers or words in the
    // bootloader mailbox and interrupt table reserved outside Rust allocations.
    unsafe { core::ptr::write_volatile(addr as *mut u32, value) }
}
pub(crate) fn set(addr: usize, mask: u32) {
    modify(addr, 0, mask);
}
pub(crate) fn clear(addr: usize, mask: u32) {
    modify(addr, mask, 0);
}
// Drivers for disjoint pins may still update the same port register from
// different interrupt priorities.
pub(crate) fn modify(addr: usize, clear: u32, set: u32) {
    with_interrupts_masked(|| write(addr, (read(addr) & !clear) | set));
}
pub(crate) fn level(addr: usize, mask: u32, high: bool) {
    if high {
        set(addr, mask)
    } else {
        clear(addr, mask)
    }
}
#[allow(
    clippy::arithmetic_side_effects,
    reason = "All callers pass fixed AC791N GPIO base addresses and register offsets."
)]
pub(crate) fn outputs(port: usize, mask: u32) {
    set(port + DIE, mask);
    clear(port + OUT, mask);
    clear(port + DIR, mask);
}
#[allow(
    clippy::arithmetic_side_effects,
    reason = "All callers pass fixed AC791N GPIO base addresses and register offsets."
)]
pub(crate) fn pull_up_inputs(port: usize, mask: u32) {
    set(port + DIE, mask);
    set(port + DIR, mask);
    clear(port + PD, mask);
    set(port + PU, mask);
}

#[cfg(test)]
pub(crate) use crate::test_board::{read, write};

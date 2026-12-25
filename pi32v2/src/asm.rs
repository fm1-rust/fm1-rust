//! Individual pi32v2 instructions.
//!
//! The synchronization instructions keep their compiler memory clobber.
//! Drivers still have to establish DMA completion and ownership. Use Rust
//! atomics for synchronization between cores.

use core::arch::asm;

/// Issue one NOP. Its elapsed time depends on the execution environment.
#[inline(always)]
pub fn nop() {
    // SAFETY: NOP has no operands and changes neither the stack nor memory.
    unsafe { asm!("nop", options(nomem, nostack, preserves_flags)) }
}

/// Wait for a hardware wake event on the current core.
///
/// Arrange a wake source first. IDLE does not enable interrupts. With no
/// suitable event the core can remain asleep until reset. Recheck the
/// condition after waking, since an unrelated interrupt can wake the core.
#[inline(always)]
pub fn idle() {
    // SAFETY: IDLE suspends this core without changing the stack or installing
    // a handler. Leave memory effects unconstrained across the wait.
    unsafe { asm!("idle", options(nostack)) }
}

/// Issue CSYNC. FM-1 drivers use this before notifying a peripheral of writes.
#[inline(always)]
pub fn csync() {
    // SAFETY: CSYNC takes no operands and leaves the stack untouched.
    unsafe { asm!("csync", options(nostack)) }
}

/// Issue SSYNC. FM-1 drivers use this around reads of DMA buffers.
#[inline(always)]
pub fn ssync() {
    // SAFETY: SSYNC takes no operands and leaves the stack untouched.
    unsafe { asm!("ssync", options(nostack)) }
}

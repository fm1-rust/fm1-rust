//! Read-only snapshots of the executing pi32v2 core.
//!
//! Each read samples one register. Interrupts and compiler-generated stack
//! frames can change the values between reads. Stack addresses are diagnostic
//! values and confer no right to access the memory they name.

use core::arch::asm;

macro_rules! read {
    ($reg:ident) => {{
        let value: u32;
        // SAFETY: Each register named below can be read into one general
        // register without writing CPU state or accessing stack memory.
        // Keep this opaque so repeated observations cannot be folded together.
        unsafe {
            asm!(concat!("{} = ", stringify!($reg)), out(reg) value, options(nostack));
        }
        value
    }};
}

/// Current hardware core number. On the AC791N, CPU0 reads 0 and CPU1 reads 1.
#[must_use]
#[inline(always)]
pub fn cnum() -> u32 {
    read!(cnum)
}

/// Raw interrupt configuration of this core, including its interrupt gates.
#[must_use]
#[inline(always)]
pub fn icfg() -> u32 {
    read!(icfg)
}

/// Active stack pointer at the read instruction.
#[must_use]
#[inline(always)]
pub fn sp() -> u32 {
    read!(sp)
}

/// User stack pointer.
#[must_use]
#[inline(always)]
pub fn usp() -> u32 {
    read!(usp)
}

/// Supervisor stack pointer.
#[must_use]
#[inline(always)]
pub fn ssp() -> u32 {
    read!(ssp)
}

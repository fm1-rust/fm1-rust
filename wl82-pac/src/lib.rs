//! Register access for the JieLi WL82 (AC791N) peripherals.
//!
//! The register map is partial. New peripherals and interrupt sources may
//! appear in compatible releases. Use `..` when destructuring [`Peripherals`]
//! and a wildcard arm when matching [`Interrupt`].
//!
//! ```
//! use wl82_pac::{Interrupt, Peripherals};
//!
//! if let Some(Peripherals { timer4, timer5, .. }) = wl82_pac::take() {
//!     // Move timer4 and timer5 into their respective drivers.
//! }
//!
//! let source = Interrupt::try_from(63).unwrap();
//! let name = match source {
//!     Interrupt::TIMER4 => "TIMER4",
//!     Interrupt::TIMER5 => "TIMER5",
//!     _ => "other",
//! };
//! assert_eq!(name, "TIMER5");
//! ```
//!
//! [`take`] claims the mapped peripherals once. Applications using the FM-1 BSP
//! should let the BSP claim them. A peripheral can be moved into a driver.
//!
//! ```compile_fail,E0382
//! let p = wl82_pac::take().unwrap();
//! let radio = p.baseband;
//! let second_radio = p.baseband;
//! ```
//!
//! A register view borrows the handle. References point to address
//! descriptors in ordinary Rust memory. Reads and writes use volatile
//! operations on raw pointers. Synchronization belongs to the driver.
//!
//! ```compile_fail,E0505
//! fn give_away(timer: wl82_pac::Timer2) {
//!     let count = timer.cnt();
//!     drop(timer);
//!     let _ = count.read();
//! }
//! ```
//!
//! A peripheral can move to a new owner, but threads cannot share it.
//!
//! ```compile_fail,E0277
//! fn require_sync<T: Sync>() {}
//! require_sync::<wl82_pac::Timer2>();
//! ```
//!
//! The SVD leaves unknown reset values unspecified.
//!
//! ```compile_fail,E0599
//! fn reset(timer: &wl82_pac::Timer2) {
//!     timer.con().reset();
//! }
//! ```
//!
//! Access follows the operations observed in the FM-1 driver. For example,
//! acknowledgements are written directly, without reading the register.
//!
//! ```compile_fail,E0599
//! fn read_ack(bb: &wl82_pac::Baseband) {
//!     let _ = bb.iack().read();
//! }
//! ```
//!
//! ```compile_fail,E0599
//! fn change_random_word(rng: &wl82_pac::Rng) {
//!     rng.word0().modify(|_, w| w);
//! }
//! ```
//!
//! ```compile_fail,E0599
//! fn write_receive_count(uart: &wl82_pac::Uart1) {
//!     unsafe { uart.hrxcnt().write_with_zero(|w| w.bits(0)) };
//! }
//! ```

#![no_std]

// Keep lint exceptions confined to the generated register API.
#[allow(
    missing_copy_implementations,
    missing_debug_implementations,
    missing_docs,
    non_camel_case_types,
    unused_qualifications,
    clippy::arithmetic_side_effects,
    clippy::missing_panics_doc,
    clippy::undocumented_unsafe_blocks,
    clippy::must_use_candidate
)]
mod generated;
pub use generated::generic::*;
pub use generated::{Baseband, Peripherals, Rng, baseband, generic, rng};
pub use generated::{Clock, Iomap, clock, iomap};

pub use generated::{
    Alnk0, Dcp, Dma, Spi0, Spi1, Spi2, Spi3, Uart0, Uart1, Uart2, alnk0, dcp, dma, spi0, spi1,
    spi2, spi3, uart0, uart1, uart2,
};
pub use generated::{
    Interrupt, Pa, Pb, Pc, Pd, Pe, Pf, Pg, Ph, Timer0, Timer1, Timer2, Timer3, Timer4, Timer5, pa,
    pb, pc, pd, pe, pf, pg, ph, timer0, timer1, timer2, timer3, timer4, timer5,
};

// Enabling the generated take() would introduce an independent claim flag.
#[cfg(feature = "critical-section")]
compile_error!("The WL82 PAC uses a single atomic claim, independent of critical-section.");

/// Claim the complete register map once per reset on pi32v2.
///
/// Returns `None` on the host and after the first successful call, even
/// after dropping the handles. The claim does not initialize the radio
/// or synchronize accesses to registers shared with interrupt handlers.
/// Unsafe callers of `steal` must exclude all other users, including
/// subsequent safe callers of this function.
#[must_use]
pub fn take() -> Option<Peripherals> {
    #[cfg(target_arch = "pi32v2")]
    {
        claim()
    }
    #[cfg(not(target_arch = "pi32v2"))]
    {
        None
    }
}

#[cfg(any(test, target_arch = "pi32v2"))]
fn claim() -> Option<Peripherals> {
    use core::sync::atomic::{AtomicBool, Ordering};

    // The flag only arbitrates ownership. It publishes no other data.
    static TAKEN: AtomicBool = AtomicBool::new(false);
    if TAKEN.swap(true, Ordering::Relaxed) {
        return None;
    }
    // SAFETY: Only the winner can reach this point. The flag is never
    // cleared and the generated critical-section claim path is disabled.
    Some(unsafe { Peripherals::steal() })
}

#[cfg(test)]
mod tests;

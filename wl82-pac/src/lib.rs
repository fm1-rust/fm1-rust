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
//! A peripheral claim grants access to registers. It cannot establish
//! ownership of memory used by DMA. Every register store requires
//! `unsafe`, even when the closure uses only typed fields or returns
//! the original value. Use a driver that owns the transfer buffers.
//!
//! ```compile_fail,E0133
//! #![forbid(unsafe_code)]
//! fn update_control(uart: &wl82_pac::Uart1) {
//!     uart.con0().modify(|_, w| w);
//! }
//! ```
//!
//! `from_modify` also writes the register after the closure returns.
//!
//! ```compile_fail,E0133
//! #![forbid(unsafe_code)]
//! fn update_address(uart: &wl82_pac::Uart1) {
//!     uart.rxeadr().from_modify(|_, _| ());
//! }
//! ```
//!
//! The SVD leaves unknown reset values unspecified.
//!
//! ```compile_fail,E0599
//! fn reset(timer: &wl82_pac::Timer2) {
//!     unsafe { timer.con().reset() };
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
//!     unsafe { rng.word0().modify(|_, w| w) };
//! }
//! ```
//!
//! ```compile_fail,E0599
//! fn write_receive_count(uart: &wl82_pac::Uart1) {
//!     unsafe { uart.hrxcnt().write_with_zero(|w| w.bits(0)) };
//! }
//! ```
//!
//! A published descriptor must remain reserved while the FFT engine
//! owns it. The PAC exposes only the descriptor address store.
//!
//! ```compile_fail,E0599
//! fn read_descriptor(engine: &wl82_pac::Fft) {
//!     let _ = engine.cadr().read();
//! }
//! ```
//!
//! The AES engine has one owner across key setup and block operations.
//!
//! ```compile_fail,E0382
//! let p = wl82_pac::take().unwrap();
//! let first = p.aes;
//! let second = p.aes;
//! ```
//!
//! Key and block input ports accept writes only. Result words are read-only.
//!
//! ```compile_fail,E0599
//! fn read_key(aes: &wl82_pac::Aes) {
//!     let _ = aes.key().read();
//! }
//! ```
//!
//! ```compile_fail,E0599
//! fn read_input(aes: &wl82_pac::Aes) {
//!     let _ = aes.datin().read();
//! }
//! ```
//!
//! ```compile_fail,E0599
//! fn write_result(aes: &wl82_pac::Aes) {
//!     unsafe { aes.encres0().write_with_zero(|w| w.bits(0)) };
//! }
//! ```
//!
//! ```compile_fail,E0599
//! fn write_inverse_result(aes: &wl82_pac::Aes) {
//!     unsafe { aes.decres0().write_with_zero(|w| w.bits(0)) };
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
pub use generated::{Aes, aes};
pub use generated::{Baseband, Peripherals, Rng, baseband, generic, rng};
pub use generated::{Clock, Iomap, clock, iomap};
pub use generated::{Fft, fft};

pub use generated::{
    Alnk0, Dcp, Dma, Spi0, Spi1, Spi2, Spi3, Uart0, Uart1, Uart2, alnk0, dcp, dma, spi0, spi1,
    spi2, spi3, uart0, uart1, uart2,
};
pub use generated::{
    Interrupt, Pa, Pb, Pc, Pd, Pe, Pf, Pg, Ph, Timer0, Timer1, Timer2, Timer3, Timer4, Timer5, pa,
    pb, pc, pd, pe, pf, pg, ph, timer0, timer1, timer2, timer3, timer4, timer5,
};

use core::sync::atomic::{AtomicBool, Ordering};

// SAFETY: Keep svd2rust's reserved device symbol as the claim flag.
// This PAC supplies its sole definition and all uses are atomic.
// The final image must exclude conflicting definitions.
#[unsafe(no_mangle)]
static DEVICE_PERIPHERALS: AtomicBool = AtomicBool::new(false);

impl Peripherals {
    /// Obtain the full map even if already claimed. Future safe claims fail.
    /// This neither accesses registers nor synchronizes peripheral state.
    ///
    /// # Safety
    ///
    /// The caller must exclude conflicting use of every returned handle
    /// for as long as it can be used. This includes existing owners,
    /// interrupts, other cores, and racing claims. Uphold any uniqueness
    /// guarantees other drivers rely on. Access registers only on the
    /// matching device with the required MMIO mapping. Concurrent calls
    /// that simply discard their handles are permitted.
    #[inline]
    pub unsafe fn steal() -> Self {
        DEVICE_PERIPHERALS.store(true, Ordering::Relaxed);
        // SAFETY: The flag excludes later safe claims. The caller excludes
        // conflicting use by earlier owners and concurrent claimants.
        unsafe { Self::new_unchecked() }
    }
}

/// Claim the complete register map once per reset on pi32v2.
///
/// Returns `None` on the host and after the first successful call, even
/// after dropping the handles. The claim does not initialize the radio
/// or synchronize accesses to registers shared with interrupt handlers.
/// [`Peripherals::steal`] also consumes the claim. Stealing an individual
/// peripheral leaves it available, so that caller must exclude conflicting
/// use even by subsequent safe callers of this function.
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
    // The flag only arbitrates ownership. It publishes no other data.
    if DEVICE_PERIPHERALS.swap(true, Ordering::Relaxed) {
        return None;
    }
    // SAFETY: Only the first swap can observe false. No code clears the
    // flag. Unsafe acquisitions must exclude conflicting use by the winner.
    Some(unsafe { Peripherals::new_unchecked() })
}

#[cfg(test)]
mod tests;

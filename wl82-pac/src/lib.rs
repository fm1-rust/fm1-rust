//! Register access for the JieLi WL82 (AC791N) Bluetooth baseband and RNG.
//!
//! [`take`] claims both peripherals once. Applications using the FM-1 BSP
//! should let the BSP claim them. A peripheral can be moved into a driver.
//!
//! ```compile_fail,E0382
//! let p = wl82_pac::take().unwrap();
//! let radio = p.baseband;
//! let second_radio = p.baseband;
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

#![no_std]

// Keep lint exceptions confined to unedited svd2rust output.
#[allow(
    missing_copy_implementations,
    missing_debug_implementations,
    missing_docs,
    unused_qualifications,
    clippy::arithmetic_side_effects,
    clippy::missing_panics_doc,
    clippy::undocumented_unsafe_blocks,
    clippy::must_use_candidate
)]
mod generated;
pub use generated::generic::*;
pub use generated::{Baseband, Peripherals, Rng, baseband, generic, rng};

// Enabling the generated take() would introduce an independent claim flag.
#[cfg(feature = "critical-section")]
compile_error!("The WL82 PAC uses a single atomic claim, independent of critical-section.");

/// Claim the complete register map once per reset on pi32v2.
///
/// Returns `None` on the host and after the first successful call, even
/// after dropping both handles. The claim does not initialize the radio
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

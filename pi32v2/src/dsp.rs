//! Signed dot products and arithmetic on two independent lanes. The two-lane
//! operations keep their input order, so a stereo pair stays `[left, right]`.
//!
//! Products are unscaled. For example, two samples with 15 fractional bits
//! produce a product with 30 fractional bits. Accumulate in those units and
//! round when converting to the desired output format. Each accumulating
//! lane operation saturates separately, so changing the order can change the
//! result. For a single wide accumulator use [`wrapping_dot_i32`].
//!
//! On the AC791N, build with `--cfg pi32v2_dsp` to select the native DSP
//! instructions. Other builds use the same integer operations in Rust.
//! The [instruction table] lists the packed forms as absent on r1 and r5.
//!
//! [instruction table]: https://github.com/jvitkauskas/pi32v2-isa/blob/252f224d3f35598d65120ec32558a6cc2166785e/isa/pi32v2.toml#L25322

mod dot;
pub use dot::wrapping_dot_i32;

mod pair;
pub use pair::{
    I16x2, saturating_dot_i16x2, saturating_dot_i16x2_rev, saturating_dot_i16x2_scalar,
};

#[cfg(all(target_arch = "pi32v2", pi32v2_dsp))]
#[path = "dsp/packed.rs"]
mod backend;

#[cfg(not(all(target_arch = "pi32v2", pi32v2_dsp)))]
#[path = "dsp/scalar.rs"]
mod backend;

/// Whether this build uses the packed backend. This is a compile-time
/// selection. It does not probe the processor.
pub const USES_PACKED_INSTRUCTIONS: bool = backend::PACKED;

/// Multiply corresponding signed halfwords, retaining both exact products.
///
/// ```
/// use pi32v2::dsp::mul_i16x2;
/// assert_eq!(mul_i16x2([-3, i16::MIN], [5, i16::MIN]), [-15, 1 << 30]);
/// ```
#[inline(always)]
#[must_use]
pub fn mul_i16x2(a: [i16; 2], b: [i16; 2]) -> [i32; 2] {
    backend::mul(a, b)
}

/// Add corresponding lanes, clamping each sum to the signed 32-bit range.
#[inline(always)]
#[must_use]
pub fn saturating_add_i32x2(a: [i32; 2], b: [i32; 2]) -> [i32; 2] {
    backend::add(a, b)
}

/// Subtract each lane of `b` from `a`, clamping each difference to `i32`.
#[inline(always)]
#[must_use]
pub fn saturating_sub_i32x2(a: [i32; 2], b: [i32; 2]) -> [i32; 2] {
    backend::sub(a, b)
}

/// Compute `acc + a * b` in each lane, saturating the sum to `i32`.
///
/// ```
/// use pi32v2::dsp::saturating_mac_i16x2;
/// assert_eq!(saturating_mac_i16x2([i32::MAX, 10], [2, -3], [3, 4]), [i32::MAX, -2]);
/// ```
#[inline(always)]
#[must_use]
pub fn saturating_mac_i16x2(acc: [i32; 2], a: [i16; 2], b: [i16; 2]) -> [i32; 2] {
    backend::mac(acc, a, b)
}

/// Compute `acc - a * b` in each lane, saturating the difference to `i32`.
#[inline(always)]
#[must_use]
pub fn saturating_msub_i16x2(acc: [i32; 2], a: [i16; 2], b: [i16; 2]) -> [i32; 2] {
    backend::msub(acc, a, b)
}

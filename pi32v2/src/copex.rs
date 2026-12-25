//! Approximate single-precision math using the AC791N CORDIC unit.
//!
//! Use these inline functions for finite signals within their documented
//! ranges. Use [`full`] for arbitrary inputs. Host builds use `libm`.

pub mod full;
mod unit;

use core::f32::consts::{FRAC_1_PI, FRAC_PI_2, LN_2, LOG2_E, LOG10_E, PI};

/// sin(πx), for an oscillator whose phase runs from -1 to 1.
///
/// The error is within 2e-7 for |x| ≤ 1. A larger phase also works but has
/// fewer digits left for its fraction.
#[inline]
#[must_use]
pub fn sin_pi(x: f32) -> f32 {
    unit::cos_sin_pi(x).1
}

/// cos(πx), with the range and error of [`sin_pi`].
#[inline]
#[must_use]
pub fn cos_pi(x: f32) -> f32 {
    unit::cos_sin_pi(x).0
}

/// (sin(πx), cos(πx)) for the price of one, with the range and error of [`sin_pi`].
#[inline]
#[must_use]
pub fn sin_cos_pi(x: f32) -> (f32, f32) {
    let (cos, sin) = unit::cos_sin_pi(x);
    (sin, cos)
}

/// sin(x), within 3e-7 for |x| ≤ π and 1e-6 for |x| ≤ 10.
///
/// The error grows with |x|. [`sin_pi`] saves a multiplication when the phase
/// is yours to scale.
#[inline]
#[must_use]
pub fn sin(x: f32) -> f32 {
    sin_pi(x * FRAC_1_PI)
}

/// cos(x), with the range and error of [`sin`].
#[inline]
#[must_use]
pub fn cos(x: f32) -> f32 {
    cos_pi(x * FRAC_1_PI)
}

/// (sin(x), cos(x)) for the price of one, with the range and error of [`sin`].
#[inline]
#[must_use]
pub fn sin_cos(x: f32) -> (f32, f32) {
    sin_cos_pi(x * FRAC_1_PI)
}

/// tan(x), within 4e-7 for |x| ≤ π/4.
///
/// Up to |x| = 1.5, the error stays within 4e-7 of the result times
/// 1 + |tan(x)|. It grows without bound at ±π/2.
#[inline]
#[must_use]
pub fn tan(x: f32) -> f32 {
    let (sin, cos) = sin_cos(x);
    sin / cos
}

/// eˣ, within 3e-7 of the result for |x| ≤ 31.99.
///
/// Beyond that it stays at the value for ±31.99 (about 7.8e13 and 1.3e-14).
#[inline]
#[must_use]
pub fn exp(x: f32) -> f32 {
    unit::exp(x.clamp(-31.99, 31.99))
}

/// 2ˣ, within 3e-6 of the result for |x| ≤ 46. See [`exp`] for larger |x|.
#[inline]
#[must_use]
pub fn exp2(x: f32) -> f32 {
    exp(x * LN_2)
}

/// The natural logarithm, for x from 2⁻⁶⁴ to 2⁶³ (about 5e-20 to 9e18).
///
/// The error is within 4e-7, or 3e-7 of the result if that is larger. An x
/// outside the range, zero, or a negative x gives the value at the nearer end.
#[inline]
#[must_use]
pub fn ln(x: f32) -> f32 {
    const MIN: f32 = f32::from_bits(0x1f80_0000);
    // The largest value below 2^63. The instruction is off by 128 ln(2) from there up.
    const MAX: f32 = f32::from_bits(0x5eff_ffff);
    unit::ln(x.clamp(MIN, MAX))
}

/// The base-2 logarithm, with the range of [`ln`] and 1.5 times its error.
#[inline]
#[must_use]
pub fn log2(x: f32) -> f32 {
    ln(x) * LOG2_E
}

/// The base-10 logarithm, with the range of [`ln`] and half its error.
#[inline]
#[must_use]
pub fn log10(x: f32) -> f32 {
    ln(x) * LOG10_E
}

/// xʸ, for x from 2⁻⁶⁴ to 2⁶³ and a result between 1.3e-14 and 7.8e13.
///
/// The error is within 4e-7 · (1 + |y| · max(1, |ln(x)|)) of the result.
#[inline]
#[must_use]
pub fn powf(x: f32, y: f32) -> f32 {
    exp(y * ln(x))
}

/// tanh(x), within 3e-7 for every finite x.
#[inline]
#[must_use]
pub fn tanh(x: f32) -> f32 {
    let x = x.clamp(-9.0, 9.0);
    1.0 - 2.0 / (unit::exp(x + x) + 1.0)
}

/// √x for positive normal inputs and +0, within 3e-7 of the result.
/// Use [`full::sqrt`] for negative zero or subnormal inputs.
#[inline]
#[must_use]
pub fn sqrt(x: f32) -> f32 {
    unit::gain_sqrt(x) * 1.207_497_1
}

/// √(x² + y²) for normal inputs and +0, within 3e-7 of the result, which
/// must stay below 2e38. Use [`full::hypot`] for negative zero or subnormals.
#[inline]
#[must_use]
pub fn hypot(x: f32, y: f32) -> f32 {
    if exponents_far_apart(x, y) {
        return x.abs().max(y.abs());
    }
    unit::hypot_angle(x, y).0 * 0.607_252_9
}

/// The angle of the point (x, y) from -π to π for normal inputs and +0,
/// within 4e-7. (+0, +0) gives 0. Use [`full::atan2`] for negative zero
/// or subnormal inputs.
#[inline]
#[must_use]
pub fn atan2(y: f32, x: f32) -> f32 {
    if exponents_far_apart(x, y) {
        let angle = if y.abs() > x.abs() {
            FRAC_PI_2
        } else if x < 0.0 {
            PI
        } else {
            0.0
        };
        return angle.copysign(y);
    }
    unit::hypot_angle(x, y).1 * PI
}

/// The instruction aligns two operands by the difference of their exponents
/// modulo 32, so a much smaller one would count as a large one.
#[inline]
fn exponents_far_apart(x: f32, y: f32) -> bool {
    let exponent = |v: f32| v.to_bits() >> 23 & 0xff;
    exponent(x).abs_diff(exponent(y)) >= 32
}

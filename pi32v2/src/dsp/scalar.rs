//! Portable definitions. The FM-1 benchmark also times these on the same inputs.
#![forbid(unsafe_code)]

pub(super) const PACKED: bool = false;

#[inline(always)]
#[allow(
    clippy::arithmetic_side_effects,
    reason = "Each product has magnitude at most 2^15 * 2^15 = 2^30."
)]
pub(super) fn mul(a: [i16; 2], b: [i16; 2]) -> [i32; 2] {
    [
        i32::from(a[0]) * i32::from(b[0]),
        i32::from(a[1]) * i32::from(b[1]),
    ]
}

#[inline(always)]
pub(super) fn add(a: [i32; 2], b: [i32; 2]) -> [i32; 2] {
    [a[0].saturating_add(b[0]), a[1].saturating_add(b[1])]
}

#[inline(always)]
pub(super) fn sub(a: [i32; 2], b: [i32; 2]) -> [i32; 2] {
    [a[0].saturating_sub(b[0]), a[1].saturating_sub(b[1])]
}

#[inline(always)]
pub(super) fn mac(acc: [i32; 2], a: [i16; 2], b: [i16; 2]) -> [i32; 2] {
    add(acc, mul(a, b))
}

#[inline(always)]
pub(super) fn msub(acc: [i32; 2], a: [i16; 2], b: [i16; 2]) -> [i32; 2] {
    sub(acc, mul(a, b))
}

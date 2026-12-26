//! Two signed dot products in parallel, with one saturation per lane per term.
#![forbid(unsafe_code)]

use super::saturating_mac_i16x2;

/// Two signed halfwords aligned for a single 32-bit load.
///
/// Each element of an `[I16x2; N]` starts on a word boundary. Convert
/// individual values to and from `[i16; 2]` in lane order. An ordinary
/// array of halfwords can have weaker alignment.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[repr(C, align(4))]
pub struct I16x2([i16; 2]);

impl I16x2 {
    /// Pack two values without changing lane order.
    #[must_use]
    pub const fn from_array(lanes: [i16; 2]) -> Self {
        Self(lanes)
    }

    /// Extract the two signed values in lane order.
    #[must_use]
    pub const fn to_array(self) -> [i16; 2] {
        self.0
    }

    /// Put the same value in both lanes, for example in a coefficient table.
    #[must_use]
    pub const fn splat(value: i16) -> Self {
        Self([value; 2])
    }
}

impl From<[i16; 2]> for I16x2 {
    fn from(lanes: [i16; 2]) -> Self {
        Self::from_array(lanes)
    }
}

impl From<I16x2> for [i16; 2] {
    fn from(pair: I16x2) -> Self {
        pair.to_array()
    }
}

/// Compute the signed dot product of each lane independently.
///
/// Start both sums at zero. For each index `i` in increasing order, add
/// `a[i] * b[i]` lane by lane and clamp each sum to the `i32` range.
/// This gives `[0, 0]` for empty arrays. A later term can move a saturated
/// sum back into range, so clamping only the final result can differ.
///
/// ```
/// use pi32v2::dsp::{I16x2, saturating_dot_i16x2};
/// let a = [I16x2::from([1, 2]), I16x2::from([-3, 4])];
/// let b = [I16x2::from([5, 6]), I16x2::from([7, -8])];
/// assert_eq!(saturating_dot_i16x2(&a, &b), [-16, -20]);
/// ```
#[inline(always)]
#[must_use]
pub fn saturating_dot_i16x2<const N: usize>(a: &[I16x2; N], b: &[I16x2; N]) -> [i32; 2] {
    dot(a, false, |i| b[i])
}

/// Compute [two saturating dot products](saturating_dot_i16x2) with `b` in reverse.
///
/// Pair `a[i]` with `b[N - 1 - i]` without copying either array. Keep
/// `a` in increasing index order to preserve the order of saturation.
#[inline(always)]
#[must_use]
pub fn saturating_dot_i16x2_rev<const N: usize>(a: &[I16x2; N], b: &[I16x2; N]) -> [i32; 2] {
    dot(a, true, |i| b[i])
}

/// Compute [two saturating dot products](saturating_dot_i16x2) sharing one scalar per index.
///
/// This broadcasts each `b[i]` to both lanes as it is read. To trade table
/// space for fewer instructions on repeated calls, store `I16x2::splat(b[i])`
/// in advance and use [`saturating_dot_i16x2`].
#[inline(always)]
#[must_use]
pub fn saturating_dot_i16x2_scalar<const N: usize>(a: &[I16x2; N], b: &[i16; N]) -> [i32; 2] {
    dot(a, false, |i| I16x2::splat(b[i]))
}

#[inline(always)]
#[allow(
    clippy::arithmetic_side_effects,
    reason = "The complete blocks and tail partition 0..N, so i + k < N for every step."
)]
fn dot<const N: usize>(a: &[I16x2; N], reverse: bool, b: impl Fn(usize) -> I16x2) -> [i32; 2] {
    // Keep one running pair. Splitting into partial sums would move the
    // saturation points and require more accumulator registers on AC791N.
    let mut sums = [0; 2];
    let mut step = |i: usize, k: usize| {
        // For a block starting at i and an offset k, the reverse index
        // N - 1 - (i + k) is (N - i - 1) - k. Keep the block base separate
        // so the AC791N can encode the negative offset in the load.
        let j = if reverse { N - i - 1 - k } else { i + k };
        sums = saturating_mac_i16x2(sums, a[i + k].0, b(j).0);
    };

    // At opt-level "s" the compiler keeps a branch per term in a short
    // inner loop. Spell out 16 consecutive terms to share a single branch
    // and two pointer updates without expanding the whole dot product.
    let blocks = N / 16;
    for block in 0..blocks {
        let i = block * 16;
        step(i, 0);
        step(i, 1);
        step(i, 2);
        step(i, 3);
        step(i, 4);
        step(i, 5);
        step(i, 6);
        step(i, 7);
        step(i, 8);
        step(i, 9);
        step(i, 10);
        step(i, 11);
        step(i, 12);
        step(i, 13);
        step(i, 14);
        step(i, 15);
    }

    // The tail follows the same index mapping, including when b runs
    // backward and the last terms use the beginning of its storage.
    for i in blocks * 16..N {
        step(i, 0);
    }
    sums
}

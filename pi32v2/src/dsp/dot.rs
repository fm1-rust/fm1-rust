//! Signed word products with a single double-word accumulator.

/// Return the sum of `a[i] * b[i]` modulo 2^64, interpreted as a signed integer.
///
/// Each signed 32 x 32 product fits in 64 bits. Only the sum can wrap. There
/// is no rounding, scaling, or saturation. Empty arrays produce zero.
///
/// On the AC791N with `--cfg pi32v2_dsp`, lengths 1 through 32 use the
/// [multiply] and [multiply-add] instructions with two memory operands.
/// Longer arrays use a loop to keep generated code bounded.
///
/// [multiply]: https://github.com/jvitkauskas/pi32v2-isa/blob/252f224d3f35598d65120ec32558a6cc2166785e/isa/pi32v2.toml#L6963-L6971
/// [multiply-add]: https://github.com/jvitkauskas/pi32v2-isa/blob/252f224d3f35598d65120ec32558a6cc2166785e/isa/pi32v2.toml#L7151-L7159
///
/// ```
/// use pi32v2::dsp::wrapping_dot_i32;
/// assert_eq!(wrapping_dot_i32(&[-1, 2], &[65_535, -65_535]), -196_605);
/// assert_eq!(wrapping_dot_i32(&[i32::MIN; 2], &[i32::MIN; 2]), i64::MIN);
/// ```
#[inline(always)]
#[must_use]
pub fn wrapping_dot_i32<const N: usize>(a: &[i32; N], b: &[i32; N]) -> i64 {
    #[cfg(all(target_arch = "pi32v2", pi32v2_dsp))]
    if (1..=32).contains(&N) {
        // The first product initializes the pair. The remaining N - 1 products
        // accumulate into it. Keep the assembler count bounded for all N, even
        // when instantiating this function for the empty or long-array paths.
        let lo: u32;
        let hi: i32;
        // SAFETY: The board flag selects the AC791N forms linked above. Each
        // shared reference supplies N initialized, aligned words for this call.
        // The N instructions read offset 4*i from each base for 0 <= i < N,
        // incrementing after each load. Neither final one-past pointer is used.
        // The inputs may overlap because both are read-only. The two pointer
        // updates and both halves of the result have distinct declared registers.
        // No writes to memory, stack use, or dependence on incoming flags occur.
        // The add can change carry, so flags are not declared preserved.
        unsafe {
            core::arch::asm!(
                "r1_r0 = [r2 ++= 4] * [r3 ++= 4] (s)",
                ".rept {rest}",
                "r1_r0 += [r2 ++= 4] * [r3 ++= 4] (s)",
                ".endr",
                rest = const { if N <= 32 { N.saturating_sub(1) } else { 0 } },
                inout("r2") a.as_ptr() => _,
                inout("r3") b.as_ptr() => _,
                out("r0") lo,
                out("r1") hi,
                options(pure, readonly, nostack),
            );
        }

        // r1 holds the signed high half. Zero-extend r0 so its sign bit
        // cannot replace any of the upper 32 bits.
        return (i64::from(hi) << 32) | i64::from(lo);
    }

    a.iter().zip(b).fold(0i64, |sum, (&x, &y)| {
        sum.wrapping_add(i64::from(x).wrapping_mul(i64::from(y)))
    })
}

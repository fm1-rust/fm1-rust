//! AC791N register forms, verified in the [DSP hardware report].
//! The assembler names the high lane first. In `r1_r0`, lane zero lives
//! in r0 and lane one in r1. The Rust operands describe each word separately.
//!
//! The board build asserts AC791N packed instruction support via `pi32v2_dsp`.
//! For `pure` we rely on the register forms below completing for every word
//! pattern, producing deterministic results from just their operands and
//! changing only the destination pair. The report records unchanged PSR
//! bits for all five forms, including the two-lane accumulates.
//!
//! [DSP hardware report]: https://github.com/jvitkauskas/pi32v2-isa/blob/252f224d3f35598d65120ec32558a6cc2166785e/hw/report-r.md

use core::arch::asm;

pub(super) const PACKED: bool = true;

#[inline(always)]
fn pack([lo, hi]: [i16; 2]) -> u32 {
    // Keep the low half's sign bit from extending into the high half.
    // The instruction interprets each halfword as signed again.
    u32::from(lo.cast_unsigned()) | (u32::from(hi.cast_unsigned()) << 16)
}

#[inline(always)]
pub(super) fn mul(a: [i16; 2], b: [i16; 2]) -> [i32; 2] {
    let (lo, hi);
    // SAFETY: The target opts into the packed instructions. MUL2 reads two
    // initialized words and writes both halves of r1_r0 for every input.
    // It has no other inputs or effects on memory or the stack.
    unsafe {
        asm!(
            "r1_r0 = r2.h,r2.l *|* r3.h,r3.l (ssat)",
            in("r2") pack(a), in("r3") pack(b),
            out("r0") lo, out("r1") hi,
            options(pure, nomem, nostack),
        );
    }
    [lo, hi]
}

#[inline(always)]
pub(super) fn add([mut lo, mut hi]: [i32; 2], b: [i32; 2]) -> [i32; 2] {
    // SAFETY: On this DSP the signed add reads only these four words and
    // saturates in r1_r0 for all inputs. It touches neither memory nor stack.
    unsafe {
        asm!(
            "r1_r0 = r1,r0 +|+ r3,r2 (ssat)",
            inout("r0") lo, inout("r1") hi,
            in("r2") b[0], in("r3") b[1],
            options(pure, nomem, nostack),
        );
    }
    [lo, hi]
}

#[inline(always)]
pub(super) fn sub([mut lo, mut hi]: [i32; 2], b: [i32; 2]) -> [i32; 2] {
    // SAFETY: On this DSP the signed subtract reads only these four words and
    // saturates in r1_r0 for all inputs. It touches neither memory nor stack.
    unsafe {
        asm!(
            "r1_r0 = r1,r0 -|- r3,r2 (ssat)",
            inout("r0") lo, inout("r1") hi,
            in("r2") b[0], in("r3") b[1],
            options(pure, nomem, nostack),
        );
    }
    [lo, hi]
}

#[inline(always)]
pub(super) fn mac([mut lo, mut hi]: [i32; 2], a: [i16; 2], b: [i16; 2]) -> [i32; 2] {
    // SAFETY: MADD.MUL2 on this DSP takes the initialized accumulator pair and
    // two packed words. It always writes the saturated sums to that pair,
    // with no other inputs or effects on memory or the stack.
    unsafe {
        asm!(
            "r1_r0 += r2.h,r2.l *|* r3.h,r3.l (ssat)",
            inout("r0") lo, inout("r1") hi,
            in("r2") pack(a), in("r3") pack(b),
            options(pure, nomem, nostack),
        );
    }
    [lo, hi]
}

#[inline(always)]
pub(super) fn msub([mut lo, mut hi]: [i32; 2], a: [i16; 2], b: [i16; 2]) -> [i32; 2] {
    // SAFETY: MSUB.MUL2 on this DSP takes the initialized accumulator pair and
    // two packed words. It always writes the saturated differences to that
    // pair, with no other inputs or effects on memory or the stack.
    unsafe {
        asm!(
            "r1_r0 -= r2.h,r2.l *|* r3.h,r3.l (ssat)",
            inout("r0") lo, inout("r1") hi,
            in("r2") pack(a), in("r3") pack(b),
            options(pure, nomem, nostack),
        );
    }
    [lo, hi]
}

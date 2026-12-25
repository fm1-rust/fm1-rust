//! Check the two-lane arithmetic against a widened scalar calculation.
#![forbid(unsafe_code)]

use pi32v2::dsp::{
    mul_i16x2, saturating_add_i32x2, saturating_mac_i16x2, saturating_msub_i16x2,
    saturating_sub_i32x2,
};

fn clamp(value: i64) -> i32 {
    i32::try_from(value.clamp(i64::from(i32::MIN), i64::from(i32::MAX))).expect("clamped to i32")
}

// FM-1 captures at lines 236, 242, 340, 344, and 348 of
// https://github.com/jvitkauskas/pi32v2-isa/blob/252f224d3f35598d65120ec32558a6cc2166785e/hw/fm1-2026-10-24/followup-r.jsonl
#[test]
fn matches_ac791n_register_results() {
    // For r3_r2 = r4,r5 op r6,r7 the low lane uses r5 and r7 and lands in r2.
    let lhs = [i32::MAX, i32::MIN];
    let rhs = [-1, i32::MAX];
    assert_eq!(saturating_add_i32x2(lhs, rhs), [i32::MAX - 1, -1]);
    assert_eq!(saturating_sub_i32x2(lhs, rhs), [i32::MAX, i32::MIN]);

    // Both source words were 0xffff_0100. The accumulator is [r4, r5].
    let pair = [256, -1];
    let acc = [i32::MIN, -16];
    assert_eq!(mul_i16x2(pair, pair), [65_536, 1]);
    assert_eq!(saturating_mac_i16x2(acc, pair, pair), [-2_147_418_112, -15]);
    assert_eq!(saturating_msub_i16x2(acc, pair, pair), [i32::MIN, -17]);
}

#[test]
#[allow(
    clippy::arithmetic_side_effects,
    reason = "Two i32 operands or an i32 and a signed 16-bit product fit in an i64 sum or difference."
)]
fn saturate_each_lane_after_the_operation() {
    let samples = [i16::MIN, i16::MIN + 1, -17, -1, 0, 1, 7, i16::MAX];
    let words = [i32::MIN, i32::MIN + 1, -1, 0, 1, i32::MAX - 1, i32::MAX];

    for x in words {
        let acc = [x, !x];
        for y in words {
            let rhs = [y, !y];
            let add = saturating_add_i32x2(acc, rhs);
            let sub = saturating_sub_i32x2(acc, rhs);
            for lane in 0..2 {
                let start = i64::from(acc[lane]);
                let term = i64::from(rhs[lane]);
                assert_eq!(add[lane], clamp(start + term));
                assert_eq!(sub[lane], clamp(start - term));
            }
        }
        for a in samples {
            for b in samples {
                // Distinct halfwords expose lane swaps and sign extension
                // from the low lane into the high lane.
                let lhs = [a, !a];
                let rhs = [b, !b];
                let mul = mul_i16x2(lhs, rhs);
                let mac = saturating_mac_i16x2(acc, lhs, rhs);
                let msub = saturating_msub_i16x2(acc, lhs, rhs);
                for lane in 0..2 {
                    let start = i64::from(acc[lane]);
                    let product = i64::from(lhs[lane]) * i64::from(rhs[lane]);
                    assert_eq!(i64::from(mul[lane]), product);
                    assert_eq!(mac[lane], clamp(start + product));
                    assert_eq!(msub[lane], clamp(start - product));
                }
            }
        }
    }
}

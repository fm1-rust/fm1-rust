//! In-place DMA diagnostic for the `fft-smoke` example.
//!
//! Only a board run exercises the actual scaling schedule. The emulator
//! derives the gain from the length and direction alone.

#![forbid(unsafe_code)]

use super::{Error, Fft, Plan};

const GUARD: usize = 16;
const CANARY: i32 = 0x5a5a_5a5a;

/// Space for the largest complex job and 64 bytes on either side.
pub const WORDS: usize = GUARD + 2 * 2048 + GUARD;

/// First failure during a guarded transform.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Failure {
    /// The driver rejected the request or timed out.
    Driver(Error),
    /// A word before the input changed.
    Before,
    /// A word past the plan's footprint changed.
    After,
    /// A result exceeded the diagnostic tolerance.
    Output {
        /// Zero-based output word, including interleaved imaginary parts.
        index: usize,
        /// Exact mathematical result.
        expected: i32,
        /// Integer returned by the engine.
        actual: i32,
    },
}

/// Run two known inputs, replacing the entire buffer. Return the largest
/// absolute error in integer output units.
///
/// # Errors
///
/// Stop on the first driver error, guard change, or error over four
/// units. A timeout or guard failure requires a reset.
pub fn check(fft: &mut Fft<WORDS>, plan: Plan, poll_budget: u32) -> Result<u32, Failure> {
    let mut peak = 0;
    for impulse in [true, false] {
        let data = fft.words().map_err(Failure::Driver)?;
        data.fill(CANARY);
        let frame = &mut data[GUARD..][..plan.words()];
        let input = if plan.is_real() && !plan.is_inverse() {
            &mut frame[..plan.len()]
        } else {
            frame
        };
        for (i, value) in input.iter_mut().enumerate() {
            *value = word(plan, impulse, false, i);
        }
        // Exercise the driver's clearing of imaginary DC and Nyquist.
        if plan.is_real() && plan.is_inverse() {
            input[1] = 1 << 16;
            input[plan.len()..][1] = 1 << 16;
        }

        // Never inspect even the guards after a timeout. A late transfer
        // still owns the entire allocation.
        fft.run_inner::<GUARD>(plan, poll_budget)
            .map_err(Failure::Driver)?;
        let data = fft.words().map_err(Failure::Driver)?;
        let output = match payload(data, plan) {
            Ok(output) => output,
            Err(error) => {
                fft.poisoned = true;
                return Err(error);
            }
        };
        for (index, &actual) in output.iter().enumerate() {
            let expected = word(plan, impulse, true, index);
            let error = actual.abs_diff(expected);
            // Allow small differences from rounding between stages.
            // This is a smoke-test threshold, not an accuracy guarantee.
            if error > 4 {
                return Err(Failure::Output {
                    index,
                    expected,
                    actual,
                });
            }
            peak = peak.max(error);
        }
    }
    Ok(peak)
}

fn payload(data: &[i32], plan: Plan) -> Result<&[i32], Failure> {
    let (before, rest) = data.split_at(GUARD);
    let (frame, after) = rest.split_at(plan.words());
    if before.iter().any(|&x| x != CANARY) {
        return Err(Failure::Before);
    }
    // Check from the first unused word, even for the smallest plan.
    if after.iter().any(|&x| x != CANARY) {
        return Err(Failure::After);
    }

    // The last pair in a real inverse belongs to the input spectrum.
    // It is inside the allowed footprint but outside the N output samples.
    Ok(if plan.is_real() && plan.is_inverse() {
        &frame[..plan.len()]
    } else {
        frame
    })
}

// Two exact Fourier pairs exercise both sparse and dense writes.
// In a real transform only the time-domain side uses single words.
#[allow(
    clippy::arithmetic_side_effects,
    reason = "N <= 2048 and the largest input word is 4096 * 2048"
)]
fn word(plan: Plan, impulse: bool, output: bool, index: usize) -> i32 {
    let n = plan.len();
    let paired = !plan.is_real() || output != plan.is_inverse();
    let k = if paired { index / 2 } else { index };

    // A pulse at N/2 has phase exp(+/- i pi k) = (-1)^k. For odd N
    // use a pulse at zero instead, which gives unit phase everywhere.
    // Transforming that dense sequence gives the pulse back with
    // gain N. Elsewhere the phases sum to zero over whole periods.
    let even = n.is_multiple_of(2);
    let pulse = if even { n / 2 } else { 0 };

    // A single pulse can be larger than a dense input. With inverse
    // divisor P = 2^floor(log2(N)), even the sum before division is at
    // most 32 * N * P <= 2^27 per component for the dense frame. This
    // leaves headroom in a signed 29-bit result.
    let amplitude = if impulse { 4096 } else { 32 };
    let mut value = if impulse != output {
        if k == pulse { amplitude } else { 0 }
    } else if even && !k.is_multiple_of(2) {
        -amplitude
    } else {
        amplitude
    };

    // Cancel the inverse divisor P on input.
    // A dense input contributes N terms to its single nonzero output.
    if plan.is_inverse() && !output {
        value <<= n.ilog2();
    } else if !impulse && output {
        value *= i32::try_from(n).expect("12-bit length");
    }

    // Both phases are real, so complex inputs preserve the ratio
    // Im/Re = -1/2. The real test signals have purely real spectra.
    if paired && !index.is_multiple_of(2) {
        if plan.is_real() { 0 } else { -value / 2 }
    } else {
        value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guards_touch_both_ends_of_each_footprint() {
        for plan in [
            Plan::real(128, false),
            Plan::real(2048, true),
            Plan::complex(10, false),
            Plan::complex(2048, true),
        ] {
            let plan = plan.expect("supported");
            let mut data = [CANARY; WORDS];
            data[GUARD..][..plan.words()].fill(0);
            let expected = if plan.is_real() && plan.is_inverse() {
                plan.len()
            } else {
                plan.words()
            };
            assert_eq!(payload(&data, plan).expect("intact").len(), expected);
            data[GUARD - 1] = 0;
            assert_eq!(payload(&data, plan), Err(Failure::Before));
            data[GUARD - 1] = CANARY;
            data[GUARD..][plan.words()] = 0;
            assert_eq!(payload(&data, plan), Err(Failure::After));
        }
    }

    #[test]
    fn mixed_radix_inverse_uses_the_power_of_two_divisor() {
        let real = Plan::real(160, true).expect("supported");
        // The last real component is Nyquist. A single pulse there
        // gives alternating samples. An alternating spectrum gives
        // one sample at N/2 with the unnormalized gain N.
        assert_eq!(word(real, true, false, 160), 4096 * 128);
        assert_eq!(word(real, true, true, 0), 4096);
        assert_eq!(word(real, true, true, 159), -4096);
        assert_eq!(word(real, false, true, 80), 160 * 32);
        assert_eq!(word(real, false, true, 81), 0);

        let odd = Plan::complex(15, true).expect("supported");
        assert_eq!(word(odd, true, false, 1), -2048 * 8);
        assert_eq!(word(odd, true, true, 29), -2048);
        assert_eq!(word(odd, false, true, 0), 15 * 32);
        assert_eq!(word(odd, false, true, 1), -15 * 16);
    }
}

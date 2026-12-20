//! Estimate ALNK0 half-buffer releases between two samples of the active
//! half. TIMER4 bounds the elapsed time and the half bit gives the parity
//! of the count. The two sample windows must span less than one timer turn.

use super::RefillInterval;
use core::num::NonZeroU32;

#[derive(Clone, Copy, Debug)]
pub(super) struct Observation {
    before: u32,
    after: u32,
    active: u16,
}

impl Observation {
    pub(super) fn new(before: u32, after: u32, active: u16) -> Self {
        Self {
            before,
            after,
            active,
        }
    }

    #[allow(
        clippy::arithmetic_side_effects,
        reason = "Every supported DMA half lasts at least 544 ticks."
    )]
    #[inline]
    pub(super) fn interval_since(self, prev: Self, period: u32) -> RefillInterval {
        let shortest = self.before.wrapping_sub(prev.after);
        let longest = self.after.wrapping_sub(prev.before);
        if longest < shortest {
            return RefillInterval::Uncertain;
        }
        // The phase within either half is unknown. In d ticks the DAC can cross
        // floor(d / period) or ceil(d / period) boundaries. Allow a tick for
        // clock quantization, and a full sample window for interrupt preemption.
        let lower = (shortest.saturating_sub(1) / period).max(1);
        let upper = longest.saturating_add(1).div_ceil(period);
        Self::classify(lower, upper, self.active != prev.active)
    }

    #[allow(
        clippy::arithmetic_side_effects,
        reason = "Dividing the time by at least 544 leaves room to add three to the lower bound."
    )]
    #[inline]
    fn classify(lower: u32, upper: u32, changed: bool) -> RefillInterval {
        // Each boundary toggles the active half. All candidates with matching
        // parity are two apart. Return a count only when exactly one fits.
        let parity = u32::from(changed);
        let first = lower + ((lower & 1) ^ parity);
        if first > upper || first + 2 <= upper {
            return RefillInterval::Uncertain;
        }
        NonZeroU32::new(first).map_or(RefillInterval::Uncertain, RefillInterval::Elapsed)
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;
    use crate::audio::{BLOCK_FRAMES, FRAME_RATE};

    #[kani::proof]
    fn alnk0_refill_interval() {
        // Each observation brackets a read of the active half with two
        // TIMER4 samples. Leave their order and wraparound unconstrained.
        let observation =
            || Observation::new(kani::any(), kani::any(), u16::from(kani::any::<bool>()));
        let prev = observation();
        let next = observation();
        // Cover 1..=256 without an assumption on a wide symbolic multiplier.
        const { assert!(BLOCK_FRAMES == 256) };
        let frames = u32::from(kani::any::<u8>()) + 1;
        let period = frames * FRAME_RATE.1;
        let result = next.interval_since(prev, period);

        let shortest = next.before.wrapping_sub(prev.after);
        let longest = next.after.wrapping_sub(prev.before);
        if longest < shortest {
            assert!(result == RefillInterval::Uncertain);
        }
        if let RefillInterval::Elapsed(count) = result {
            assert!((count.get() % 2 == 1) == (prev.active != next.active));
            kani::cover!(next.after < prev.before && count.get() > 1);
        }
    }

    #[kani::proof]
    fn alnk0_unique_count() {
        // Check the decision independently of division. Even a one-frame
        // half takes 544 ticks, so these ranges include every possible
        // quantized time window, including windows with no positive count.
        let lo: u32 = kani::any();
        let hi: u32 = kani::any();
        let changed: bool = kani::any();
        let max = u32::MAX.div_ceil(FRAME_RATE.1);
        kani::assume((1..=max).contains(&lo) && hi <= max);
        let fits = |n: u32| lo <= n && n <= hi && (n % 2 == 1) == changed;
        let candidate: u32 = kani::any();
        match Observation::classify(lo, hi, changed) {
            RefillInterval::Elapsed(count) => {
                // Every admissible candidate must agree with the estimate.
                assert!(fits(count.get()));
                assert!(!fits(candidate) || candidate == count.get());
            }
            RefillInterval::Uncertain => {
                // If any count fits, at least one of its same-parity
                // neighbors must fit as well. Otherwise it was unique.
                kani::cover!(fits(candidate));
                if fits(candidate) {
                    assert!(fits(candidate.saturating_sub(2)) || fits(candidate + 2));
                }
            }
            RefillInterval::First => unreachable!("a previous observation exists"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn observation(before: u32, after: u32, active: bool) -> Observation {
        Observation::new(before, after, u16::from(active))
    }

    #[test]
    fn coalesced_releases_include_even_and_odd_counts_across_timer_wrap() {
        let p = 69_632;
        let base = u32::MAX - p;
        for halves in 1..=12 {
            // Vary the service phase between opposite ends of the DMA half.
            for (previous_phase, phase) in [(9, p - 10), (p - 10, 9), (340, 340)] {
                let a = base.wrapping_add(previous_phase);
                let b = base.wrapping_add(halves * p).wrapping_add(phase);
                let prev = observation(a.wrapping_sub(3), a.wrapping_add(3), false);
                let next = observation(b.wrapping_sub(3), b.wrapping_add(3), halves % 2 != 0);
                assert_eq!(
                    next.interval_since(prev, p),
                    RefillInterval::Elapsed(halves.try_into().expect("positive count"))
                );
            }
        }
    }

    #[test]
    fn long_preemption_preserves_ambiguity() {
        let p = 69_632;
        let prev = observation(10, 20, false);
        let next = observation(p, 4 * p, true);
        assert_eq!(next.interval_since(prev, p), RefillInterval::Uncertain);
        let next = observation(100, 110, false);
        assert_eq!(next.interval_since(prev, p), RefillInterval::Uncertain);
    }

    #[test]
    fn an_estimate_matches_the_edges_for_every_phase() {
        let period = 16;
        for count in 1..=5 {
            for first in 0..period {
                for last in 0..period {
                    let a = period + first;
                    let b = (count + 1) * period + last;
                    for width in [0, 1, 4, 15, 19] {
                        if a + width > b {
                            continue;
                        }
                        let prev = observation(a - 3, a + width, false);
                        let next = observation(b, b + width, count % 2 == 1);
                        if let RefillInterval::Elapsed(n) = next.interval_since(prev, period) {
                            assert_eq!(n.get(), count);
                        }
                    }
                }
            }
        }
    }
}

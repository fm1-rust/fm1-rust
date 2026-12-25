/// Four-sweep pulse-width modulation for the FM-1 lamp matrix.
///
/// Call [`Self::sample`] once per complete sweep. A pulse lasts zero to
/// four sweeps. Carrying the fractional part to the next pulse gives 129
/// average brightness levels without slowing down the carrier. One clock
/// can drive any number of lamps that share a brightness envelope.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct LedPwm {
    phase: u8,
    remaining: u8,
}

impl LedPwm {
    /// Begin a new pulse with no fraction left over.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            phase: 0,
            remaining: 0,
        }
    }

    /// Raised cosine with 65536 phase steps per turn. The brightness starts
    /// at zero, reaches 32767 at phase 32768, and returns to zero at wrap.
    #[must_use]
    #[allow(
        clippy::cast_possible_truncation,
        reason = "Interpolation adds at most the difference between adjacent Q15 levels"
    )]
    pub fn sine(phase: u16) -> u16 {
        // TODO(copex): Once the compiler exposes the target feature, benchmark
        // the full Q16-to-Q15 conversion on the FM-1 against this 66-byte
        // table. Check symmetry and both endpoints before changing the path.
        // Sample 32767 * (1 - cos(pi * i / 32)) / 2 for i = 0..=32, rounded
        // to the nearest integer. Reflect the falling half onto the same curve.
        const RISE: [u16; 33] = [
            0, 79, 315, 705, 1247, 1935, 2761, 3719, 4799, 5990, 7281, 8660, 10114, 11628, 13187,
            14778, 16384, 17989, 19580, 21139, 22653, 24107, 25486, 26777, 27968, 29048, 30006,
            30832, 31520, 32062, 32452, 32688, 32767,
        ];
        // The rising half spans 32768 steps. The top five bits of
        // its 15-bit position select one of 32 intervals. Interpolate
        // the remaining ten bits and round to the nearest Q15 value.
        let x = phase.min(phase.wrapping_neg());
        let i = usize::from(x >> 10);
        if i == 32 {
            return RISE[32];
        }
        let lo = RISE[i];
        let rise = u32::from(RISE[i + 1].wrapping_sub(lo));
        let offset = rise.wrapping_mul(u32::from(x & 1023)).wrapping_add(512) >> 10;
        lo.wrapping_add(offset as u16)
    }

    /// Scale an envelope (unipolar Q15) into the range from `floor`
    /// lit sweeps per 128 up to full duty. Clamp both inputs. A floor of
    /// zero is useful for a calibration sweep with no action bound.
    #[must_use]
    pub fn scale_from_floor(floor: u8, level_q15: u16) -> u16 {
        // A floor of f/128 is 256*f in Q15. Scale the envelope by the
        // remaining (128-f)/128 and round to the nearest count. The
        // largest product is 128 * 32767, so a u32 holds the numerator.
        let f = u32::from(floor.min(128));
        let span = 128_u32.wrapping_sub(f);
        let rise = span
            .wrapping_mul(u32::from(level_q15.min(32767)))
            .wrapping_add(64)
            >> 7;

        // Unity is 32768. The largest Q15 value lies one count below
        // that and still rounds to all 128 units in the PWM driver.
        u16::try_from((f << 8).wrapping_add(rise))
            .unwrap_or(32767)
            .min(32767)
    }

    /// Return whether the next sweep should be lit. Sample the input at
    /// the start of each four-sweep period. Zero is dark, 32767 is full.
    #[inline]
    #[must_use]
    pub fn sample(&mut self, level_q15: u16) -> bool {
        self.sample_with(|| level_q15)
    }

    /// Skip the rest of this pulse when its source disappears. Each
    /// whole sweep costs 32 units. Carry only the fraction into the next
    /// pulse so switching pages cannot repeatedly erase a dim lamp's credit.
    pub(super) fn unlatch(&mut self) {
        self.phase = 0;
        self.remaining &= 31;
    }

    /// Only evaluate a shared envelope when a new pulse can latch it.
    #[inline]
    pub(super) fn sample_with(&mut self, level: impl FnOnce() -> u16) -> bool {
        // A full pulse is 4 sweeps of 32 units each. Round Q15 to these
        // 128 units by adding half a step before shifting by eight. The
        // previous period leaves at most 31 units, so the sum fits u8.
        if self.phase == 0 {
            let units = level().min(32767).wrapping_add(128).to_be_bytes()[0];
            self.remaining = self.remaining.wrapping_add(units);
        }
        self.phase = self.phase.wrapping_add(1) & 3;

        // Spend whole sweeps from the leading edge of each pulse. The
        // leftover fraction changes the width of a later pulse by one.
        if self.remaining < 32 {
            return false;
        }
        self.remaining = self.remaining.wrapping_sub(32);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::LedPwm;

    #[test]
    fn sine_is_symmetric_monotone_and_hits_both_endpoints() {
        assert_eq!(LedPwm::sine(0), 0);
        assert_eq!(LedPwm::sine(32768), 32767);
        let mut previous = 0;
        for phase in 0..=32768_u16 {
            let level = LedPwm::sine(phase);
            assert!(level >= previous);
            assert_eq!(level, LedPwm::sine(phase.wrapping_neg()));
            previous = level;
        }
    }

    #[test]
    fn evaluate_the_envelope_only_when_latching_a_new_pulse() {
        let mut pwm = LedPwm::new();
        let mut calls = 0_u8;
        for _ in 0..128 {
            let _ = pwm.sample_with(|| {
                calls = calls.saturating_add(1);
                0
            });
        }
        assert_eq!(calls, 32);
    }

    #[test]
    fn interruption_drops_stale_width_but_preserves_fraction() {
        let mut pwm = LedPwm::new();
        // A 127-unit pulse leaves 95 after the first lit sweep.
        // Skip the two remaining whole sweeps, keeping 31 units.
        assert!(pwm.sample(127 << 8));
        pwm.unlatch();
        assert!(!pwm.sample(0));
        pwm.unlatch();
        assert!(pwm.sample(1 << 8));
    }

    #[test]
    fn width_is_latched_until_the_next_period() {
        let mut pwm = LedPwm::new();
        let output = [16384, 0, 32767, 0, 32767, 0, 0, 0].map(|v| pwm.sample(v));
        assert_eq!(output, [true, true, false, false, true, true, true, true]);
    }

    #[test]
    fn each_width_has_one_leading_pulse_and_the_expected_average() {
        for units in 0..=128_u16 {
            let mut pwm = LedPwm::new();
            let mut count = 0_u16;
            for _ in 0..32 {
                let pulse: [bool; 4] = core::array::from_fn(|_| pwm.sample(units << 8));
                assert!(!pulse.windows(2).any(|pair| pair == [false, true]));
                for lit in pulse {
                    count = count.saturating_add(u16::from(lit));
                }
            }
            assert_eq!(count, units);
        }
    }
}

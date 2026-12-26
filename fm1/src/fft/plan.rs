//! Configuration words for the AC791N FFT descriptor.
//!
//! The [SDK tables] select a radix schedule and a final division for
//! each length and direction. The [driver] uses the same words for
//! separate buffers and sets bit 0 when the two addresses coincide.
//!
//! The archived implementation and the SDK disagree on bit 4 for the
//! 10-point complex inverse and 960-point real forward transforms. The
//! [FM-1 captures] use separate buffers and cover neither case. Omit
//! those two directions pending in-place hardware measurements.
//!
//! [FM-1 captures]: https://github.com/joakimeriksson/fm1-emu/blob/80943d68cb508865701e057a755be468e51d8837/tests/hwdsp/fm1.txt
//! [SDK tables]: https://github.com/GizClaw/fw-AC791N_SDK/blob/eb04f1966cf2b7cbb72cbb54db906bcb293b5a4a/apps/common/jl_math/fftvec_math_drv.h#L11-L87
//! [driver]: https://github.com/GizClaw/fw-AC791N_SDK/blob/eb04f1966cf2b7cbb72cbb54db906bcb293b5a4a/apps/common/jl_math/jl_fft.c#L744-L756

#![forbid(unsafe_code)]

/// One supported in-place FFT configuration, independent of buffer addresses.
///
/// A plan describes the transform and its entire DMA footprint. Preparing
/// one is a constant expression and does not claim or start the device.
/// The forward transform is unscaled. The hardware divides the inverse by
/// the largest power of two at most `N`, so a round trip has gain
/// `N / (1 << N.ilog2())` before rounding, provided no stage overflows.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Plan(u32);

const IN_PLACE: u32 = 1;
const REAL: u32 = 1 << 1;
const INVERSE: u32 = 1 << 2;

impl Plan {
    /// Select a transform of `n` complex samples. Returns `None` for
    /// lengths outside the SDK's complex table or the 10-point inverse
    /// whose intermediate scaling is unresolved.
    #[must_use]
    pub const fn complex(n: usize, inverse: bool) -> Option<Self> {
        // For N = 2^a * 3^b * 5^c the low half contains a in bits
        // 8..11, b in bit 12 and c in bit 13. The upper half contains
        // the length in bits 16..27 and the terminal division in 28..31.
        // The stage settings starting at bit 4 can change with direction.
        let (forward, backward) = match n {
            10 if !inverse => return Some(Self(0x200a_2100 | IN_PLACE)),
            15 => (0x200f_3000, 0x200f_3004),
            20 => (0x2014_2200, 0x3014_2204),
            30 => (0x201e_3100, 0x301e_3104),
            32 => (0x2020_0510, 0x4020_0514),
            40 => (0x2028_2300, 0x4028_2304),
            60 => (0x203c_3200, 0x203c_3204),
            64 => (0x2040_0620, 0x3040_0604),
            80 => (0x2050_2410, 0x3050_2404),
            120 => (0x2078_3300, 0x3078_3304),
            128 => (0x2080_0720, 0x4080_0714),
            160 => (0x20a0_2510, 0x40a0_2504),
            240 => (0x20f0_3410, 0x40f0_3414),
            256 => (0x2100_0830, 0x3100_0804),
            320 => (0x2140_2620, 0x3140_2604),
            480 => (0x21e0_3520, 0x31e0_3504),
            512 => (0x2200_0930, 0x4200_0914),
            960 => (0x23c0_3620, 0x43c0_3614),
            1024 => (0x2400_0a40, 0x3400_0a04),
            2048 => (0x2800_0b40, 0x4800_0b14),
            _ => return None,
        };
        Some(Self((if inverse { backward } else { forward }) | IN_PLACE))
    }

    /// Select a transform of `n` real samples. Returns `None` for
    /// lengths outside the SDK's real table or the 960-point forward
    /// transform whose intermediate scaling is unresolved.
    #[must_use]
    pub const fn real(n: usize, inverse: bool) -> Option<Self> {
        // The real engine packs adjacent samples, so it encodes the
        // factors of N/2 below bit 16 while keeping the full length N
        // above it. Its stage and division settings also differ.
        let (forward, backward) = match n {
            20 => (0x3014_2102, 0x3014_2106),
            30 => (0x301e_3002, 0x301e_3006),
            40 => (0x3028_2202, 0x4028_2206),
            60 => (0x303c_3102, 0x403c_3106),
            64 => (0x3040_0512, 0x3040_0506),
            80 => (0x3050_2312, 0x3050_2306),
            120 => (0x3078_3202, 0x3078_3206),
            128 => (0x3080_0622, 0x4080_0606),
            160 => (0x30a0_2412, 0x40a0_2406),
            240 => (0x30f0_3312, 0x40f0_3316),
            256 => (0x3100_0732, 0x3100_0706),
            320 => (0x3140_2522, 0x3140_2506),
            480 => (0x31e0_3422, 0x31e0_3406),
            512 => (0x3200_0832, 0x4200_0806),
            960 if inverse => return Some(Self(0x43c0_3506 | IN_PLACE)),
            1024 => (0x3400_0942, 0x3400_0906),
            2048 => (0x3800_0a42, 0x4800_0a06),
            _ => return None,
        };
        Some(Self((if inverse { backward } else { forward }) | IN_PLACE))
    }

    /// Number of time-domain samples, real or complex.
    #[must_use]
    pub const fn len(&self) -> usize {
        ((self.0 >> 16) & 0xfff) as usize
    }

    /// Always false. Every supported length is positive.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        false
    }

    /// Whether the time-domain samples are real.
    #[must_use]
    pub const fn is_real(&self) -> bool {
        self.0 & REAL != 0
    }

    /// Whether the engine transforms frequency bins into time samples.
    #[must_use]
    pub const fn is_inverse(&self) -> bool {
        self.0 & INVERSE != 0
    }

    /// Number of 32-bit words required by the in-place buffer.
    ///
    /// Complex transforms use two words per sample. The real spectrum
    /// has `N/2 + 1` complex bins including DC and Nyquist. Reserve its
    /// `N + 2` words in both directions, even though time uses only `N`.
    #[must_use]
    #[allow(
        clippy::arithmetic_side_effects,
        reason = "the largest supported transform has 2048 points and needs at most 4096 words"
    )]
    pub const fn words(&self) -> usize {
        if self.is_real() {
            self.len() + 2
        } else {
            self.len() * 2
        }
    }

    pub(super) const fn control(&self) -> u32 {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn complete_in_place_words_match_sdk_macros() {
        // Expand the pinned fftvec_math_drv.h macros independently and
        // set FFT_SAME_ADR as in jl_fft.c. Check every bit because the
        // emulator derives normalization from length and direction alone.
        // Columns are complex forward, complex inverse, real forward,
        // and real inverse. Zero marks an absent or disputed schedule.
        let cases: [(usize, [u32; 4]); 20] = [
            (10, [0x200a_2101, 0, 0, 0]),
            (15, [0x200f_3001, 0x200f_3005, 0, 0]),
            (20, [0x2014_2201, 0x3014_2205, 0x3014_2103, 0x3014_2107]),
            (30, [0x201e_3101, 0x301e_3105, 0x301e_3003, 0x301e_3007]),
            (32, [0x2020_0511, 0x4020_0515, 0, 0]),
            (40, [0x2028_2301, 0x4028_2305, 0x3028_2203, 0x4028_2207]),
            (60, [0x203c_3201, 0x203c_3205, 0x303c_3103, 0x403c_3107]),
            (64, [0x2040_0621, 0x3040_0605, 0x3040_0513, 0x3040_0507]),
            (80, [0x2050_2411, 0x3050_2405, 0x3050_2313, 0x3050_2307]),
            (120, [0x2078_3301, 0x3078_3305, 0x3078_3203, 0x3078_3207]),
            (128, [0x2080_0721, 0x4080_0715, 0x3080_0623, 0x4080_0607]),
            (160, [0x20a0_2511, 0x40a0_2505, 0x30a0_2413, 0x40a0_2407]),
            (240, [0x20f0_3411, 0x40f0_3415, 0x30f0_3313, 0x40f0_3317]),
            (256, [0x2100_0831, 0x3100_0805, 0x3100_0733, 0x3100_0707]),
            (320, [0x2140_2621, 0x3140_2605, 0x3140_2523, 0x3140_2507]),
            (480, [0x21e0_3521, 0x31e0_3505, 0x31e0_3423, 0x31e0_3407]),
            (512, [0x2200_0931, 0x4200_0915, 0x3200_0833, 0x4200_0807]),
            (960, [0x23c0_3621, 0x43c0_3615, 0, 0x43c0_3507]),
            (1024, [0x2400_0a41, 0x3400_0a05, 0x3400_0943, 0x3400_0907]),
            (2048, [0x2800_0b41, 0x4800_0b15, 0x3800_0a43, 0x4800_0a07]),
        ];
        for (n, expected) in cases {
            let plans = [
                Plan::complex(n, false),
                Plan::complex(n, true),
                Plan::real(n, false),
                Plan::real(n, true),
            ];
            assert_eq!(
                plans.map(|plan| plan.as_ref().map(Plan::control)),
                expected.map(|word| (word != 0).then_some(word)),
                "N={n}",
            );
        }
    }

    #[test]
    fn only_documented_lengths_encode_a_complete_transform() {
        // Enumerate the entire 12-bit length field. Include an oversized
        // request with valid low bits to catch truncation before dispatch.
        let real_lengths = [
            20, 30, 40, 60, 64, 80, 120, 128, 160, 240, 256, 320, 480, 512, 960, 1024, 2048,
        ];
        for n in (0..=4096).chain([4096 + 128, usize::MAX]) {
            for inverse in [false, true] {
                let real = real_lengths.contains(&n);
                let complex = real || matches!(n, 10 | 15 | 32);
                let r = Plan::real(n, inverse);
                let c = Plan::complex(n, inverse);
                assert_eq!(r.is_some(), real && (n != 960 || inverse));
                assert_eq!(c.is_some(), complex && (n != 10 || !inverse));

                for (plan, is_real) in [(r, true), (c, false)] {
                    let Some(plan) = plan else { continue };
                    assert_eq!(plan.len(), n);
                    assert!(!plan.is_empty());
                    assert_eq!(plan.is_real(), is_real);
                    assert_eq!(plan.is_inverse(), inverse);
                    assert_eq!(plan.control() & IN_PLACE, IN_PLACE);
                    let m = if is_real { n / 2 } else { n };
                    assert_eq!((plan.control() >> 8) & 15, m.trailing_zeros());
                    assert_eq!(plan.control() & (1 << 12) != 0, m.is_multiple_of(3));
                    assert_eq!(plan.control() & (1 << 13) != 0, m.is_multiple_of(5));
                    assert_eq!(plan.words(), if is_real { n + 2 } else { 2 * n });
                }
            }
        }
    }
}

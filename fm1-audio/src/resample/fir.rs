//! Select the low-pass kernel for one rational input position.

use super::Target;

#[cfg(fm1_dsp)]
#[allow(
    unsafe_code,
    reason = "Synchronous calls on checked internal stereo windows"
)]
#[path = "native.rs"]
mod native;

include!(concat!(env!("OUT_DIR"), "/filters.rs"));

// Each row holds 64 consecutive i16 taps. A word-aligned first row
// and a 128-byte stride align every adjacent pair for a single load.
#[repr(C, align(4))]
struct Rows<const N: usize>([[i16; 64]; N]);

// SAFETY: fm1.ld places .data.* in ordinary word-aligned SRAM. Startup
// copies its initialized bytes from flash before any Rust code uses the
// bank. It stays immutable and disjoint from the stacks and DMA buffers.
// Only placement changes. All decks share this single allocation.
#[cfg_attr(
    all(fm1_dsp, feature = "resample-dac-ram"),
    allow(unsafe_code, reason = "Place the DAC rows in the BSP startup copy"),
    unsafe(link_section = ".data.fm1_audio_dac48")
)]
static BOARD_48: Rows<63> = Rows(BOARD_TAPS);
static FILE_48: Rows<73> = Rows(FILE_TAPS);

// Divide a cycle into 32 intervals with 256 fractional steps each.
// The phase numerator p is in 0..P, where P is the reduced output rate.
#[allow(
    clippy::arithmetic_side_effects,
    reason = "0 <= phase < phases <= 750000"
)]
fn phase_position(phase: u32, phases: u32) -> usize {
    // The FM-1 takes 2500 frames per 2499 at 44.1 kHz. Compute exactly
    // floor(p * 8192/2500) = floor(p * 2048/625) with one multiply and
    // a shift. M = ceil(2^30 / 625) satisfies 625*M = 2^30 + 51.
    // The excess p*51/(625*2^19) is < 1/625, the smallest possible
    // distance to the next integer. Even 2499*M fits in u32.
    if phases == 2500 {
        const M: u32 = (1_u32 << 30).div_ceil(625);
        return ((phase * M) >> 19) as usize;
    }
    // Widen only when 13 more bits would overflow, so common ratios
    // such as 125/272 at 96 kHz use the processor's word divide.
    if phase < 1 << 19 {
        return ((phase << 13) / phases) as usize;
    }
    usize::try_from((u64::from(phase) << 13) / u64::from(phases))
        .expect("phase position is below 8192")
}

#[test]
fn dac_schedule_matches_integer_division() {
    for phase in 0..2500 {
        let exact = u64::from(phase) * 8192 / 2500;
        assert_eq!(phase_position(phase, 2500) as u64, exact);
    }
}

// Each row has absolute sum <= 65,535. Even a full-scale PCM16 window
// gives partial sums bounded by 32,768 * 65,535 < 2^31. Saturating MACs
// therefore give exact sums. Both lanes use the same signed coefficient.
#[inline(always)]
fn mac<const C: usize>(acc: &mut [i32; C], frame: [i16; C], weight: i16) {
    if C == 2 {
        let [l, r] =
            pi32v2::dsp::saturating_mac_i16x2([acc[0], acc[1]], [frame[0], frame[1]], [weight; 2]);
        acc[0] = l;
        acc[1] = r;
    } else {
        acc[0] = acc[0].wrapping_add(i32::from(frame[0]).wrapping_mul(i32::from(weight)));
    }
}

// An exact delay p/P and its reflection (P-p)/P have reversed taps.
// In sum x[k] h[63-k], substitute j = 63-k. Reading x backwards lets
// both directions load adjacent weights forwards, low halfword first.
// The absolute-sum bound above holds for either order of accumulation.
#[allow(
    clippy::arithmetic_side_effects,
    reason = "0 <= phase < phases, index zero is handled by the DAC bank"
)]
fn exact<const C: usize>(window: &[[i16; C]], target: Target, phase: u32, phases: u32) -> [i32; C] {
    let reflected = phases - phase;
    let reverse = phase > reflected;
    let index = phase.min(reflected) as usize;
    let weights = match target {
        Target::Fm1 => &BOARD_48.0[index],
        Target::File44100 if index == 0 => &BOARD_48.0[0],
        Target::File44100 => &FILE_48.0[index - 1],
    };

    let mut sum = [0; C];
    #[cfg(fm1_dsp)]
    if C == 2 {
        let stereo = window.as_flattened().as_chunks::<2>().0;
        sum.copy_from_slice(&native::words(stereo, weights, reverse));
        return sum;
    }
    let mut frames = window.iter();
    for &weight in weights {
        let &frame = if reverse {
            frames.next_back()
        } else {
            frames.next()
        }
        .expect("one frame per tap");
        mac(&mut sum, frame, weight);
    }
    sum
}

#[test]
fn every_exact_tap_matches_the_unfolded_filter() {
    assert_eq!(size_of_val(&BOARD_48), 8_064);
    assert_eq!(size_of_val(&FILE_48), 9_344);
    assert_eq!(align_of_val(&BOARD_48), 4);
    assert_eq!(align_of_val(&FILE_48), 4);

    // A unit impulse at k exposes the original Q14 coefficient directly
    // in the unrounded sum. Give the other channel the opposite sign.
    // Check every tap, including phase zero and both sides of each fold.
    let mut stereo = super::History([[0; 2]; 256]);
    let mut mono = [[0; 1]; 64];
    for (target, rows) in [
        (Target::Fm1, &BOARD_FULL[..]),
        (Target::File44100, &FILE_FULL[..]),
    ] {
        let phases = u32::try_from(rows.len()).expect("at most 147 phases");
        for (phase, row) in (0..phases).zip(rows) {
            for (k, &tap) in row.iter().enumerate() {
                stereo.0[k] = [1, -1];
                mono[k] = [1];
                let weight = i32::from(tap);
                assert_eq!(
                    exact(&stereo.0[..64], target, phase, phases),
                    [weight, -weight]
                );
                assert_eq!(exact(&mono, target, phase, phases), [weight]);
                stereo.0[k] = [0; 2];
                mono[k] = [0];
            }
        }
    }
}

// Read each frame once. The low and high halfwords give the coefficients
// for the two ends of an interval. Reflecting a stored interval reverses
// the tap order and swaps the endpoints, preserving the original Q14 rows.
fn dual<const C: usize>(samples: &[[i16; C]], weights: &[u32], reverse: bool) -> [[i32; C]; 2] {
    let mut sums = [[0; C]; 2];
    // The streaming history is word aligned, but a borrowed [i16; 2]
    // only requires two-byte alignment. Every stereo frame has a four-
    // byte stride, so the first address decides whether all word loads
    // are valid. Use the same two dot products in Rust otherwise.
    #[cfg(fm1_dsp)]
    if C == 2 && samples.as_ptr().cast::<u32>().is_aligned() {
        let stereo = samples.as_flattened().as_chunks::<2>().0;
        sums.as_flattened_mut()
            .copy_from_slice(native::pair(stereo, weights, reverse).as_flattened());
        return sums;
    }
    let mut words = weights.iter().copied();
    for &frame in samples {
        let word = if reverse {
            words.next_back().map(|pair| pair.rotate_left(16))
        } else {
            words.next()
        }
        .expect("one coefficient pair per frame");
        let [a, b, c, d] = word.to_le_bytes();
        mac(&mut sums[0], frame, i16::from_le_bytes([a, b]));
        mac(&mut sums[1], frame, i16::from_le_bytes([c, d]));
    }
    sums
}

#[allow(
    clippy::arithmetic_side_effects,
    reason = "The row norm bounds each sum by 32768 * 65535, leaving room to round"
)]
pub(super) fn sample<const C: usize>(
    window: &[[i16; C]],
    input_hz: u32,
    target: Target,
    phase: u32,
    phases: u32,
) -> [i32; C] {
    // 48 kHz has a precomputed row for every phase. Q15 input times
    // Q14 taps gives Q29. Drop six bits to get Q23, rounding ties up.
    // Keep the mix headroom for overshoot until the final DAC clip.
    if input_hz == 48_000 {
        return exact(&window[64..], target, phase, phases).map(|sum| (sum + 32) >> 6);
    }

    let position = phase_position(phase, phases);
    let (slot, reverse) = interval(position);
    let (samples, weights): (&[_], &[_]) = match input_hz {
        88_200 => (window, &HIGH_88[slot]),
        96_000 => (window, &HIGH_96[slot]),
        _ => (&window[64..], &LOW[slot]),
    };
    let [left, right] = dual(samples, weights, reverse);

    core::array::from_fn(|ch| blend(left[ch], right[ch], position))
}

// The high five bits of a 13-bit position select one of 32 intervals.
// Complementing five bits maps i to 31 - i for the reflected half.
// Slots 0..16 store the first half. Slot 16 stores the last interval
// explicitly because quantization can break symmetry at the endpoints.
#[inline]
fn interval(position: usize) -> (usize, bool) {
    match position >> 8 {
        i @ 0..=15 => (i, false),
        31 => (16, false),
        i => (i ^ 31, true),
    }
}

// The low byte locates the sample between the two Q29 dot products.
// Weights sum to 256, so DC gain is unchanged. Round once after
// removing the eight interpolation bits and six excess filter bits.
#[inline]
#[allow(
    clippy::arithmetic_side_effects,
    reason = "A convex combination of i32 endpoints scaled by 256 fits i64"
)]
fn blend(left: i32, right: i32, position: usize) -> i32 {
    let fraction = i64::from(position.to_le_bytes()[0]);
    let value = i64::from(left) * (256 - fraction) + i64::from(right) * fraction;
    i32::try_from((value + 8192) >> 14).expect("convex average fits after downshift")
}

/// A stateless fractional-delay FIR for a stereo or mono PCM16 playhead.
///
/// Select the bank for the source clock. The caller owns rate, motion,
/// and boundary extension. The nominal passband ends at 18.5 kHz and
/// the stopband starts at 22.05 kHz. Fast playback can still alias when
/// the effective output Nyquist frequency falls below that stopband.
///
/// Supply 64 chronological frames, even in reverse. The Q16 fraction
/// `phase` places the playhead at frame `31 + phase / 65536`. This
/// requires 31 frames before the integer position and 32 after.
/// Negative sidelobes can push Q23 output outside the nominal 24-bit
/// range. Keep this headroom or saturate before use.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FractionalDelay {
    /// Input sampled at 44,100 Hz.
    Hz44100,
    /// Input sampled at 48,000 Hz.
    Hz48000,
}

impl FractionalDelay {
    /// Number of consecutive input frames per output frame.
    pub const TAPS: usize = 64;
    /// Index of the integer part of the requested source position.
    pub const CENTER: usize = 31;

    // There are 32 intervals with 256 steps each, or 2^13 positions.
    // Discard the low three Q16 bits only here, preserving the caller's
    // full clock precision across successive frames.
    #[inline]
    fn lookup(self, phase: u16) -> (usize, bool, &'static [u32; Self::TAPS]) {
        let position = usize::from(phase >> 3);
        let (slot, reverse) = interval(position);
        let weights = match self {
            Self::Hz44100 => &LOW[slot],
            Self::Hz48000 => &VARIABLE_48[slot],
        };
        (position, reverse, weights)
    }

    /// Reconstruct a Q23 `[left, right]` frame at a shared Q16 phase.
    ///
    /// On the FM-1 with `dsp`, four-byte-aligned input uses the native
    /// stereo kernel. Two-byte alignment also works without a copy.
    #[inline]
    #[must_use]
    pub fn interpolate_stereo(self, window: &[[i16; 2]; Self::TAPS], phase: u16) -> [i32; 2] {
        // Filter both channels against the same pair of phase rows.
        // Blend between time positions independently in each channel.
        let (position, reverse, weights) = self.lookup(phase);
        let [early, late] = dual(window, weights, reverse);
        core::array::from_fn(|ch| blend(early[ch], late[ch], position))
    }

    /// Reconstruct a mono Q23 sample at the supplied Q16 phase.
    #[inline]
    #[must_use]
    #[allow(
        clippy::arithmetic_side_effects,
        reason = "Each bank row has exactly 64 packed coefficient pairs"
    )]
    pub fn interpolate(self, window: &[i16; Self::TAPS], phase: u16) -> i32 {
        let (position, reverse, weights) = self.lookup(phase);

        // Use both DSP lanes for adjacent phases of one mono sample.
        // The build bounds every row's L1 norm, so neither lane clips.
        // Reflect the input index and swap endpoints once at the end.
        let mut sums = [0; 2];
        for (i, &pair) in weights.iter().enumerate() {
            let j = if reverse { 63 - i } else { i };
            let [a, b, c, d] = pair.to_le_bytes();
            let taps = [i16::from_le_bytes([a, b]), i16::from_le_bytes([c, d])];
            sums = pi32v2::dsp::saturating_mac_i16x2(sums, [window[j]; 2], taps);
        }
        if reverse {
            sums.swap(0, 1);
        }
        blend(sums[0], sums[1], position)
    }
}

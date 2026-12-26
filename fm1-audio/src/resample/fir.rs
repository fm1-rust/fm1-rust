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
    #[cfg(fm1_dsp)]
    if C == 2 {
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
    reason = "Bounded phases and tap sums, i64 holds a Q29 value times 256"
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
    let interval = position >> 8;
    let fraction = i64::from(u8::try_from(position & 255).expect("eight-bit fraction"));

    // Slots 0..16 store the first half. Slot 16 stores the last interval
    // explicitly because quantization can break symmetry at the endpoints.
    let (slot, reverse) = match interval {
        0..=15 => (interval, false),
        31 => (16, false),
        _ => (31 - interval, true),
    };
    let (samples, weights): (&[_], &[_]) = match input_hz {
        88_200 => (window, &HIGH_88[slot]),
        96_000 => (window, &HIGH_96[slot]),
        _ => (&window[64..], &LOW[slot]),
    };
    let [left, right] = dual(samples, weights, reverse);

    // Weights sum to 256, so DC gain is unchanged. Round once after
    // removing the eight interpolation bits and six excess filter bits.
    core::array::from_fn(|ch| {
        let value = i64::from(left[ch]) * (256 - fraction) + i64::from(right[ch]) * fraction;
        i32::try_from((value + 8192) >> 14).expect("convex average fits after downshift")
    })
}

//! Check the streaming contract against independent rational frame counts.

extern crate alloc;
extern crate std;

use super::{Error, FractionalDelay, Mono, Progress, Resampler, Stereo, Target};
use alloc::{vec, vec::Vec};

const CLOCKS: [Target; 2] = [Target::File44100, Target::Fm1];
const RATES: [u32; 9] = [8000, 11025, 22050, 32000, 44099, 44100, 48000, 88200, 96000];

fn frames(rate: u32, clock: Target, length: usize) -> usize {
    let (p, q) = match clock {
        Target::File44100 => (44100u64, 1u64),
        Target::Fm1 => (750000, 17),
    };
    let input = u64::try_from(length).expect("small fixture");
    usize::try_from(
        input
            .wrapping_mul(p)
            .div_ceil(u64::from(rate).wrapping_mul(q)),
    )
    .expect("short output")
}

fn convert(rate: u32, clock: Target, input: &[[i16; 2]], chunk: usize) -> Vec<[i32; 2]> {
    let mut deck = Stereo::new(rate, clock).expect("supported");
    let mut out = vec![[i32::MIN; 2]; chunk];
    let mut all = Vec::new();
    for mut part in input.chunks(chunk) {
        while !part.is_empty() {
            out.fill([i32::MIN; 2]);
            let p = deck.process(part, &mut out).expect("open");
            assert!(p.consumed != 0 || p.produced != 0);
            all.extend_from_slice(&out[..p.produced]);
            assert!(out[p.produced..].iter().all(|&s| s == [i32::MIN; 2]));
            part = &part[p.consumed..];
        }
    }
    loop {
        let n = deck.finish(&mut out);
        if n == 0 {
            break;
        }
        all.extend_from_slice(&out[..n]);
    }
    assert_eq!(deck.finish(&mut out), 0);
    assert_eq!(deck.process(input, &mut out), Err(Error::Finished));
    assert_eq!(all.len(), frames(rate, clock, input.len()));
    all
}

#[test]
fn fragmented_input_and_short_tails_are_exact() {
    let mut sequence = 0i16;
    let input = core::array::from_fn::<_, 587, _>(|_| {
        sequence = sequence.wrapping_mul(17197).wrapping_add(43);
        [sequence, !sequence]
    });
    for rate in RATES {
        for clock in CLOCKS {
            for len in [0, 1, 31, 32, 33, 63, 64, 65, input.len()] {
                let slice = &input[..len];
                let reference = convert(rate, clock, slice, 4096);
                assert_eq!(convert(rate, clock, slice, 7), reference);
                if len <= 65 {
                    assert_eq!(convert(rate, clock, slice, 1), reference);
                }
            }
        }
    }
}

#[test]
fn no_clock_drift_and_no_overconsumption() {
    let mut deck = Stereo::new(48000, Target::Fm1).expect("48k");
    assert_eq!(deck.ratio(), (125, 136));
    assert_eq!(deck.input_needed(128), Some(171));
    assert_eq!(deck.input_needed(usize::MAX), None);
    let input = [[i16::MIN, i16::MAX]; 192];
    let mut out = [[0; 2]; 128];
    assert_eq!(deck.process(&input, &mut []), Ok(Progress::default()));
    assert_eq!(deck.finish(&mut []), 0);
    let mut used = 0usize;
    for block in 0..=125 {
        let expected = deck.input_needed(128).expect("one block");
        let p = deck.process(&input, &mut out).expect("open");
        assert_eq!(
            p,
            Progress {
                consumed: expected,
                produced: 128
            }
        );
        if block != 0 {
            assert!(
                out.iter()
                    .all(|&pair| pair == [i32::from(i16::MIN) << 8, i32::from(i16::MAX) << 8])
            );
            used = used.saturating_add(p.consumed);
        }
    }
    // Over 125 whole blocks the phase returns to its starting point.
    assert_eq!(used, 136 * 128);
    assert_eq!(
        Stereo::new(48000, Target::File44100).expect("file").ratio(),
        (147, 160)
    );
}

#[test]
fn one_input_can_emit_multiple_outputs_and_seek_discards_history() {
    let mut mono = Mono::new(8_000, Target::File44100).expect("8k");
    let mut sample = [0];
    assert_eq!(
        mono.process_mono(&[1; 32], &mut sample)
            .expect("prime")
            .produced,
        0
    );
    assert_eq!(
        mono.process_mono(&[123], &mut sample)
            .expect("start")
            .produced,
        1
    );
    assert_eq!(mono.input_needed(1), Some(0));
    assert_eq!(
        mono.process_mono(&[], &mut sample),
        Ok(Progress {
            consumed: 0,
            produced: 1
        })
    );
    assert_eq!(mono.finish_mono(&mut sample), 1);
    mono.reset();
    assert_eq!(mono.input_needed(1), Some(33));
    assert_eq!(
        mono.process_mono(&[0; 33], &mut sample)
            .expect("reset")
            .produced,
        1
    );
    assert_eq!(sample, [0]);
}

#[test]
fn bypass_and_channel_isolation() {
    let mut impulse = [[0, 0]; 337];
    impulse[100] = [2345, 0];
    let bypass = convert(44_100, Target::File44100, &impulse, 13);
    assert_eq!(
        bypass,
        impulse.map(|frame| frame.map(|v| i32::from(v) << 8))
    );
    for rate in RATES {
        let output = convert(rate, Target::Fm1, &impulse, 29);
        assert!(output.iter().all(|&[_, r]| r == 0));
        let peak = output
            .iter()
            .enumerate()
            .max_by_key(|(_, f)| f[0])
            .expect("nonempty");
        assert!(peak.1[0] > 0);
        assert!(peak.0.abs_diff(frames(rate, Target::Fm1, 100)) <= 1);
    }
}

#[test]
fn rejects_unknown_rates_and_channel_counts() {
    for hz in [0, 7999, 44_101, 65_536, 192_000, u32::MAX] {
        assert_eq!(
            Stereo::new(hz, Target::Fm1).err(),
            Some(Error::InputRate(hz))
        );
    }
    assert_eq!(
        Resampler::<0>::new(48000, Target::Fm1).err(),
        Some(Error::Channels)
    );
    assert_eq!(
        Resampler::<3>::new(48000, Target::Fm1).err(),
        Some(Error::Channels)
    );
}

#[test]
fn fractional_delay_keeps_dc_in_both_directions() {
    for bank in [FractionalDelay::Hz44100, FractionalDelay::Hz48000] {
        for sample in [i16::MIN, i16::MAX, 0, 1, -1] {
            let window = [sample; FractionalDelay::TAPS];
            for phase in [0, 1, 2047, 2048, 32767, 32768, 63487, 63488, 65535] {
                assert_eq!(bank.interpolate(&window, phase), i32::from(sample) << 8);
            }
        }
    }
}

#[test]
fn stereo_fractional_delay_matches_two_independent_mono_playheads() {
    // Exercise all 8192 distinct delays on unrelated channels. Include
    // a halfword offset, which a caller may get by slicing a PCM buffer.
    #[repr(C, align(4))]
    struct Offset(i16, [[i16; 2]; FractionalDelay::TAPS]);

    let mut state = 1_i16;
    let mut next = || {
        state = state.wrapping_mul(17197).wrapping_add(43);
        state
    };
    let stereo = core::array::from_fn(|_| [next(), next()]);
    let offset = Offset(0, stereo);
    assert!(!offset.1.as_ptr().cast::<u32>().is_aligned());
    let left = stereo.map(|[l, _]| l);
    let right = stereo.map(|[_, r]| r);
    for bank in [FractionalDelay::Hz44100, FractionalDelay::Hz48000] {
        for phase in (0..=u16::MAX).step_by(8) {
            let expected = [
                bank.interpolate(&left, phase),
                bank.interpolate(&right, phase),
            ];
            assert_eq!(bank.interpolate_stereo(&stereo, phase), expected);
            assert_eq!(bank.interpolate_stereo(&offset.1, phase), expected);
        }
    }
}

#[test]
fn stereo_fractional_delay_preserves_opposite_polarity_and_silent_channels() {
    // A centered impulse with opposite polarity cancels under a downmix.
    // Each of the two Q23 results should instead retain its own sign.
    for bank in [FractionalDelay::Hz44100, FractionalDelay::Hz48000] {
        for pair in [[24000_i16, -24000], [24000, 0], [0, -24000]] {
            let mut frames = [[0; 2]; FractionalDelay::TAPS];
            frames[FractionalDelay::CENTER] = pair;
            for phase in [0, 32767, 32768, 32769, 65535] {
                let output = bank.interpolate_stereo(&frames, phase);
                assert_eq!(output.map(i32::signum), pair.map(|x| i32::from(x.signum())));
            }
        }
    }
}

#[test]
#[allow(
    clippy::cast_possible_truncation,
    reason = "Both quadrature signals are bounded by 24000"
)]
fn variable_phase_rejects_interpolation_images() {
    // A complex tone at angular frequency w advances by w*p radians
    // over a fractional delay p. Remove that rotation to measure just
    // the error of the filter, with no dependence on a playback clock.
    for (bank, rate, hz) in [
        (FractionalDelay::Hz44100, 44100, 10000),
        (FractionalDelay::Hz44100, 44100, 16000),
        (FractionalDelay::Hz44100, 44100, 18000),
        (FractionalDelay::Hz48000, 48000, 16000),
    ] {
        let w = core::f64::consts::TAU * f64::from(hz) / f64::from(rate);
        let mut window = [[0; 2]; FractionalDelay::TAPS];
        for (i, [a, b]) in window.iter_mut().enumerate() {
            let offset = f64::from(u8::try_from(i).expect("tap")) - 31.0;
            let (sin, cos) = (w * offset).sin_cos();
            *a = (24000.0 * cos).round() as i16;
            *b = (24000.0 * sin).round() as i16;
        }

        // Each 32nd Q16 delay covers 64 samples per table interval.
        // By Parseval, variance after derotation is the total image
        // power. Bounding that sum bounds every individual image too.
        let (mut re, mut im, mut power) = (0.0, 0.0, 0.0);
        for phase in (0..=u16::MAX).step_by(32) {
            let (sin, cos) = (w * f64::from(phase) / 65536.0).sin_cos();
            let [a, b] = bank
                .interpolate_stereo(&window, phase)
                .map(|x| f64::from(x) / (24000.0 * 256.0));
            re += a * cos + b * sin;
            im += b * cos - a * sin;
            power += a * a + b * b;
        }
        re /= 2048.0;
        im /= 2048.0;
        let carrier = re * re + im * im;
        let images = power / 2048.0 - carrier;
        assert!((re - 1.0).abs() < 0.003 && im.abs() < 0.001);
        assert!(images < carrier * 1e-6, "{rate} Hz, {hz} Hz, {images}");
    }
}

// Measure gain in dB and timing error in source frames. Drive the two
// lanes in quadrature, so each output gives both a magnitude and a phase
// even when one channel crosses zero. Use the DAC crystal and divider
// directly, independent of the converter's phase accumulator and tables.
#[allow(
    clippy::cast_possible_truncation,
    reason = "Amplitude is 24000, safely inside PCM16"
)]
fn check_tone(rate: u32, hz: u32) {
    // At 96 kHz even the last requested position, 2627 * 96000 * 544 /
    // 24000000, plus 64 frames of lookahead fits in 6000 inputs.
    const AMPLITUDE: f64 = 24_000.0;
    let omega = core::f64::consts::TAU * f64::from(hz);
    let input_step = omega / f64::from(rate);
    let output_step = omega * 544.0 / 24_000_000.0;
    let input: Vec<_> = (0..6000)
        .map(|i| {
            let (sin, cos) = (input_step * f64::from(i)).sin_cos();
            [cos, sin].map(|x| (AMPLITUDE * x).round() as i16)
        })
        .collect();

    // For 44100 Hz each DAC frame advances by 2499/2500 input frames.
    // The fractional part visits every phase once in 2500 frames. Skip
    // 128 outputs so no comparison sees the zero-padded start.
    let mut output = vec![[0; 2]; 128 + 2500];
    let mut deck = Stereo::new(rate, Target::Fm1).expect("supported rate");
    let step = deck.process(&input, &mut output).expect("open");
    assert_eq!(step.produced, output.len());
    for (j, &[left, right]) in (128..).zip(&output[128..]) {
        // Q23 has eight more fractional bits than PCM16. Check every
        // phase, allowing 0.02 dB passband ripple including quantization.
        // At 20 kHz the transition band should already attenuate the tone.
        let [x, y] = [left, right].map(|v| f64::from(v) / (AMPLITUDE * 256.0));
        let db = 20.0 * x.hypot(y).log10();
        let band = if hz == 20_000 {
            -3.6..=-3.2
        } else {
            -0.02..=0.02
        };
        assert!(
            band.contains(&db),
            "{rate} Hz, tone {hz} Hz, frame {j}: {db} dB"
        );

        // At 18 kHz a small timing error gives a measurable angle. Rotate
        // by the negative ideal angle and divide the residual by radians
        // per input frame. Require less than one 1/2500-frame phase step.
        if hz != 18_000 {
            continue;
        }
        let (sin, cos) = (output_step * f64::from(j)).sin_cos();
        let error = (y * cos - x * sin).atan2(x * cos + y * sin) / input_step;
        assert!(
            error.abs() < 1.0 / 2500.0,
            "{rate} Hz, frame {j}: {error} input frames"
        );
    }
}

#[test]
fn passband_and_fractional_delay() {
    for rate in [44_100, 48_000, 88_200, 96_000] {
        for hz in [1000, 10_000, 18_000, 18_500, 20_000] {
            check_tone(rate, hz);
        }
    }
}

#[test]
#[allow(
    clippy::cast_possible_truncation,
    reason = "Sine amplitude is 24000, safely inside PCM16"
)]
fn ultrasonic_energy_is_rejected_before_decimation() {
    // A 23 kHz tone aliases into the audible output band under simple
    // decimation. Ignore the zero-padded ends and require at least 55 dB
    // of peak attenuation, allowing for PCM16 input quantization.
    for rate in [48_000, 88_200, 96_000] {
        let step = core::f64::consts::TAU * 23_000.0 / f64::from(rate);
        let input: Vec<_> = (0..2048)
            .map(|i| [(24000.0 * (step * f64::from(i)).sin()).round() as i16, 0])
            .collect();
        for clock in CLOCKS {
            let out = convert(rate, clock, &input, 128);
            let interior = &out[128..out.len().saturating_sub(128)];
            assert!(!interior.is_empty());
            assert!(interior.iter().all(|s| s[0].unsigned_abs() < 10_926));
        }
    }
}

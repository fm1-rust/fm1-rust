//! Measure the software stereo FIR without enabling audio or JL_SRC DMA.
//! Check absolute stereo samples, split input, the tail, and every timed block.
//! PLAY exits.
#![cfg_attr(target_os = "none", no_std)]
#![cfg_attr(target_os = "none", no_main)]
#![forbid(unsafe_code)]

use core::hint::black_box;
use fm1::{Board, display::SpiClock, enter_download_mode, entry, time::cycles};
use fm1_audio::{
    BLOCK_TICKS, OUTPUT_FRAMES, OutputBlock,
    resample::{Stereo, Target},
};
use fm1_graphics::{TextGrid, palette};

// Check the actual FIR backend. Packed instructions in a dependency alone
// do not establish that this library selected the fused stereo kernel.
#[cfg(target_os = "none")]
const _: () = assert!(
    fm1_audio::resample::USES_NATIVE_STEREO,
    "Build for AC791N with fm1/scripts/build-example.sh resample-bench"
);

entry!(bench);

// At 44.1 kHz the input position advances by 2499/2500. Any 2500
// consecutive outputs therefore exercise every fractional delay once.
const PASSES: usize = 2500_usize.div_ceil(OUTPUT_FRAMES);

struct Case {
    hz: u32,
    target: Target,
    len: usize,
    probes: [[i32; 2]; 4],
}

// Frozen Q23 results of an offline scalar convolution using the original
// Q14 coefficients at 8339dc7. Evaluate output j at t = j * hz / sink_hz
// directly, with sink_hz = 24_000_000/544 or 44_100. Stop at t >= 75.
// For input i use tap i - floor(t) + N/2 - 1, skipping taps outside
// 0..N. For interpolated rows, blend the two tap weights first using
// floor(fract(t) * 8192) in Q8 row units. Sum in i64 and round once.
// This reference uses no streaming phase, mirrored history, or packed MAC.
static CASES: [Case; 6] = [
    Case {
        hz: 32_000,
        target: Target::Fm1,
        len: 104,
        probes: [
            [-6205906, -1197044],
            [4827608, 4352096],
            [-1533680, 3870666],
            [1280177, 153926],
        ],
    },
    Case {
        hz: 44_100,
        target: Target::Fm1,
        len: 76,
        probes: [
            [-6205906, -1197044],
            [7411423, 3098350],
            [-1620867, 3949837],
            [983287, -291387],
        ],
    },
    Case {
        hz: 48_000,
        target: Target::Fm1,
        len: 69,
        probes: [
            [-5019721, -2458971],
            [178713, 1221248],
            [-3446901, 2724029],
            [-1569679, 4004855],
        ],
    },
    Case {
        hz: 88_200,
        target: Target::Fm1,
        len: 38,
        probes: [
            [-1218538, -2948139],
            [1701468, -681670],
            [763162, -4983913],
            [-2352447, 3784079],
        ],
    },
    Case {
        hz: 96_000,
        target: Target::Fm1,
        len: 35,
        probes: [
            [-1608018, -1672266],
            [2272274, -298505],
            [1095679, -4557436],
            [-2289190, 2854517],
        ],
    },
    Case {
        hz: 48_000,
        target: Target::File44100,
        len: 69,
        probes: [
            [-5019721, -2458971],
            [146211, 1214842],
            [-3543060, 2952847],
            [-1428580, 3866526],
        ],
    },
];

fn capture(stream: &mut Stereo, out: &mut OutputBlock, chunk: usize) -> Option<usize> {
    // Consecutive terms of this recurrence modulo 2^16 give distinct
    // left and right samples. A reversed window or lane swap changes
    // the probes even when the filter still preserves constant signals.
    let mut source = [[0; 2]; 75];
    let mut x = 1i16;
    for sample in source.as_flattened_mut() {
        x = x.wrapping_mul(25173).wrapping_add(13849);
        *sample = x;
    }
    stream.reset();

    // Advance only by the accepted counts. The FIR can consume lookahead
    // without producing a sample, or emit several frames on one input.
    let mut input = source.as_slice();
    let mut made = 0usize;
    loop {
        let room = out.get_mut(made..)?;
        let limit = chunk.min(room.len());
        if limit == 0 {
            return None;
        }
        let dst = &mut room[..limit];
        if input.is_empty() {
            let tail = stream.finish(dst);
            if tail == 0 {
                return Some(made);
            }
            if tail > limit {
                return None;
            }
            made = made.checked_add(tail)?;
        } else {
            let offered = chunk.min(input.len());
            let step = stream.process(&input[..offered], dst).ok()?;
            if (step.produced == 0 && step.consumed == 0)
                || step.consumed > offered
                || step.produced > limit
            {
                return None;
            }
            input = &input[step.consumed..];
            made = made.checked_add(step.produced)?;
        }
    }
}

#[inline(never)]
fn continuity(case: &Case, stream: &mut Stereo, reference: &mut OutputBlock) -> Option<()> {
    let len = capture(stream, reference, OUTPUT_FRAMES)?;
    let mut split = [[0; 2]; OUTPUT_FRAMES];
    let chopped = capture(stream, &mut split, 7)?;
    if len != case.len || chopped != len || reference[..len] != split[..len] {
        return None;
    }
    // Frame 0 uses the integer phase. Frame 5 is fractional and still
    // available before EOF even at 96 kHz. The last two require draining.
    let [first, _, _, _, _, sixth, .., penultimate, last] = &reference[..len] else {
        return None;
    };
    ([*first, *sixth, *penultimate, *last] == case.probes).then_some(())
}

#[inline(never)]
fn measure(case: &Case) -> Option<u32> {
    let mut stream = Stereo::new(case.hz, case.target).ok()?;
    let mut out = [[0; 2]; OUTPUT_FRAMES];
    continuity(case, &mut stream, &mut out)?;
    stream.reset();

    // Feed an endless constant signal in 96-frame chunks. Four chunks
    // cover 128 outputs at 96 kHz including 64 frames of initial lookahead.
    // Both lanes have unity DC gain. Moving from Q15 to Q23 adds eight bits.
    let input = black_box([[12_345i16, -23_456]; 96]);
    let expected = input[0].map(|x| i32::from(x) << 8);
    let mut worst = 0;
    for pass in 0..=PASSES {
        // Poison old results outside the timer so a missed write cannot
        // pass merely because the previous block carried the same signal.
        out.fill([i32::MIN; 2]);
        let needed = stream.input_needed(OUTPUT_FRAMES)?;
        let mut consumed = 0usize;
        let mut room = out.as_mut_slice();
        let start = cycles();
        for _ in 0..4 {
            let step = stream.process(black_box(&input), room).ok()?;
            consumed = consumed.checked_add(step.consumed)?;
            room = room.get_mut(step.produced..)?;
            if room.is_empty() {
                break;
            }
        }
        if !room.is_empty() || consumed != needed {
            return None;
        }
        black_box(&out);
        let ticks = cycles().wrapping_sub(start);

        // Discard only the warmup block. Every subsequent output sample
        // must match, including passes that don't set a new maximum.
        if pass != 0 {
            if out.iter().any(|frame| *frame != expected)
                || (cfg!(target_os = "none") && ticks == 0)
            {
                return None;
            }
            worst = worst.max(ticks);
        }
    }
    Some(worst)
}

fn bench(board: Board) -> ! {
    show(board, CASES.each_ref().map(measure))
}

// Keep the display and its paint scratch off the stack during measurement.
#[inline(never)]
fn show(mut board: Board, times: [Option<u32>; CASES.len()]) -> ! {
    let mut lcd = board.display.init_with_clock(SpiClock::Div1).expect("LCD");
    let mut grid = TextGrid::new();
    grid.invalidate();
    let title = if cfg!(feature = "resample-dac-ram") {
        "FIR / 128 / RAMF"
    } else {
        "FIR / 128 / FLASH"
    };
    grid.text(0, 0, title, palette::WHITE);
    grid.text(0, 1, "WORST OF    / 24 MHZ", palette::MUTED);
    grid.number(
        9,
        1,
        2,
        u32::try_from(PASSES).expect("two digits"),
        palette::MUTED,
    );
    grid.text(0, 3, "   HZ SINK     TICKS", palette::CYAN);
    for ((case, ticks), row) in CASES.iter().zip(times).zip(4..) {
        grid.number(0, row, 5, case.hz, palette::WHITE);
        let sink = if matches!(case.target, Target::Fm1) {
            "FM1"
        } else {
            "FILE"
        };
        grid.text(6, row, sink, palette::MUTED);
        if let Some(ticks) = ticks {
            let ink = if ticks < BLOCK_TICKS {
                palette::GREEN
            } else {
                palette::AMBER
            };
            grid.number(11, row, 9, ticks, ink);
        } else {
            grid.text(16, row, "FAIL", palette::RED);
        }
    }
    grid.text(0, 11, "FM1 BUDGET", palette::CYAN);
    grid.number(11, 11, 9, BLOCK_TICKS, palette::WHITE);
    if times.contains(&None) {
        grid.text(0, 12, "CHECK FAILED", palette::RED);
    } else if times.iter().flatten().any(|&ticks| ticks >= BLOCK_TICKS) {
        grid.text(0, 12, "AMBER NO HEADROOM", palette::AMBER);
    } else {
        grid.text(0, 12, "ALL CHECKS PASS", palette::GREEN);
    }
    grid.text(0, 14, "PLAY TO EXIT", palette::MUTED);
    grid.paint(&mut lcd).expect("write timings");
    lcd.flush().expect("finish display transfer");
    while !board.panel.button().is_pressed() {}
    enter_download_mode()
}

#[cfg(target_os = "none")]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    enter_download_mode()
}

#[test]
fn every_rate_matches_probes_fragmented_input_and_dc() {
    for case in &CASES {
        assert!(
            measure(case).is_some(),
            "{} Hz to {:?}",
            case.hz,
            case.target
        );
    }
}

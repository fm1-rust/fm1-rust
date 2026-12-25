//! Check both lanes on the FM-1 and time 128 pairs per operation.
//! PLAY returns to download mode.
#![cfg_attr(target_os = "none", no_std)]
#![cfg_attr(target_os = "none", no_main)]
#![forbid(unsafe_code)]

use core::hint::black_box;
use fm1::{Board, display::SpiClock, enter_download_mode, entry, time::cycles};
use fm1_graphics::{TextGrid, palette};
use pi32v2::dsp;

// Time the same portable definitions used on CPUs without packed arithmetic.
#[path = "../src/dsp/scalar.rs"]
mod scalar;

// `cargo rustc --example ... -- --cfg pi32v2_dsp` can set the flag for
// this example alone. Check the backend compiled into the library.
const _: () = assert!(!scalar::PACKED);
#[cfg(target_arch = "pi32v2")]
const _: () = assert!(
    dsp::USES_PACKED_INSTRUCTIONS,
    "Build dsp-bench for AC791N with fm1/scripts/build-example.sh dsp-bench"
);

entry!(bench);

const PAIRS: usize = 128;
type Output = [[i32; 2]; PAIRS];

#[derive(Clone, Copy, Default)]
struct Input {
    acc: [i32; 2],
    rhs: [i32; 2],
    a: [i16; 2],
    b: [i16; 2],
}

fn halves(word: i32) -> [i16; 2] {
    let [a, b, c, d] = word.to_le_bytes();
    [i16::from_le_bytes([a, b]), i16::from_le_bytes([c, d])]
}

// The first cases force both saturation directions, a product of 2^30,
// one-sided overflow, and a zero product next to a negative product.
// Fill the rest from a repeatable stream so the two lanes rarely agree.
#[inline(never)]
fn fill(inputs: &mut [Input; PAIRS]) {
    let mut state = 1_u32;
    let mut word = || {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        state.cast_signed()
    };
    for input in &mut *inputs {
        *input = Input {
            acc: [word(), word()],
            rhs: [word(), word()],
            a: halves(word()),
            b: halves(word()),
        };
    }
    let limits = [i32::MAX, i32::MIN];
    inputs[0] = Input {
        acc: limits,
        rhs: [1, -1],
        a: [i16::MIN; 2],
        b: [i16::MIN, i16::MAX],
    };
    inputs[1] = Input {
        acc: [i32::MIN, i32::MAX],
        ..inputs[0]
    };
    inputs[2] = Input {
        acc: limits,
        rhs: [i32::MIN, 0],
        a: [-1, i16::MIN],
        b: [1, 0],
    };
    inputs[3] = Input {
        acc: [-1, i32::MIN],
        rhs: [i32::MAX, i32::MIN],
        a: [23, -1],
        b: [-7, 1],
    };
}

struct Reading {
    rust: u32,
    packed: u32,
    mismatch: Option<usize>,
}

#[inline(always)]
fn timed(input: &[Input; PAIRS], out: &mut Output, op: impl Fn(&Input) -> [i32; 2]) -> u32 {
    let start = cycles();
    for (dst, src) in out.iter_mut().zip(black_box(input)) {
        *dst = op(src);
    }
    black_box(&*out);
    cycles().wrapping_sub(start)
}

// Reuse the two output buffers for each operation. The LCD grid is in a
// separate frame after these buffers and the inputs have left the stack.
#[inline(never)]
fn compare(
    input: &[Input; PAIRS],
    scalar: impl Fn(&Input) -> [i32; 2],
    dsp: impl Fn(&Input) -> [i32; 2],
) -> Reading {
    let mut want = [[0; 2]; PAIRS];
    let mut got = [[0; 2]; PAIRS];
    let mut best = Reading {
        rust: u32::MAX,
        packed: u32::MAX,
        mismatch: None,
    };
    for _ in 0..8 {
        best.rust = best.rust.min(timed(input, &mut want, &scalar));
        best.packed = best.packed.min(timed(input, &mut got, &dsp));
        // Keep the first failure before the next pass overwrites both buffers.
        if best.mismatch.is_none() {
            best.mismatch = got.iter().zip(&want).position(|(a, b)| a != b);
        }
    }
    best
}

#[inline(never)]
fn measurements() -> [Reading; 5] {
    let mut input = [Input::default(); PAIRS];
    fill(&mut input);
    let input = &input;
    [
        compare(
            input,
            |i| scalar::mul(i.a, i.b),
            |i| dsp::mul_i16x2(i.a, i.b),
        ),
        compare(
            input,
            |i| scalar::add(i.acc, i.rhs),
            |i| dsp::saturating_add_i32x2(i.acc, i.rhs),
        ),
        compare(
            input,
            |i| scalar::sub(i.acc, i.rhs),
            |i| dsp::saturating_sub_i32x2(i.acc, i.rhs),
        ),
        compare(
            input,
            |i| scalar::mac(i.acc, i.a, i.b),
            |i| dsp::saturating_mac_i16x2(i.acc, i.a, i.b),
        ),
        compare(
            input,
            |i| scalar::msub(i.acc, i.a, i.b),
            |i| dsp::saturating_msub_i16x2(i.acc, i.a, i.b),
        ),
    ]
}

fn bench(board: Board) -> ! {
    show(board, measurements())
}

#[inline(never)]
fn show(mut board: Board, readings: [Reading; 5]) -> ! {
    let mut lcd = board.display.init_with_clock(SpiClock::Div1).expect("LCD");
    let mut grid = TextGrid::new();
    grid.invalidate();
    grid.text(0, 0, "PI32V2  PACKED DSP", palette::WHITE);
    grid.text(0, 1, "128 PAIRS / 24 MHZ", palette::MUTED);
    grid.text(0, 3, "OP      RUST  PACKED", palette::CYAN);
    let passed = readings.iter().all(|r| r.mismatch.is_none());
    for ((name, r), row) in ["MUL", "ADD", "SUB", "MAC", "MSUB"]
        .into_iter()
        .zip(readings)
        .zip(4..)
    {
        grid.text(0, row, name, palette::WHITE);
        grid.number(6, row, 6, r.rust, palette::MUTED);
        if let Some(index) = r.mismatch {
            grid.text(13, row, "ERR", palette::RED);
            let pair = u32::try_from(index).expect("at most 128 pairs");
            grid.number(17, row, 3, pair, palette::RED);
        } else {
            grid.number(14, row, 6, r.packed, palette::GREEN);
        }
    }
    if passed {
        grid.text(0, 10, "PASS  BOTH LANES", palette::GREEN);
    } else {
        grid.text(0, 10, "FAIL  ERR IS PAIR #", palette::RED);
    }
    grid.text(0, 11, "TICKS / BEST OF 8", palette::MUTED);
    grid.text(0, 14, "PLAY TO EXIT", palette::CYAN);
    grid.paint(&mut lcd).expect("paint");
    lcd.flush().expect("flush");
    while !board.panel.button().is_pressed() {}
    enter_download_mode()
}

#[cfg(target_os = "none")]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    enter_download_mode()
}

#[test]
fn compares_every_lane() {
    assert!(measurements().iter().all(|r| r.mismatch.is_none()));
    let mut input = [Input::default(); PAIRS];
    input[127].rhs = [0, 1];
    let bad = compare(&input, |_| [0, 0], |i| i.rhs);
    assert_eq!(bad.mismatch, Some(127));
}

#[test]
fn catches_a_transient_mismatch() {
    use core::cell::Cell;

    let input = [Input::default(); PAIRS];
    let first = Cell::new(true);
    let result = compare(&input, |_| [0, 0], |_| [0, i32::from(first.replace(false))]);
    assert_eq!(result.mismatch, Some(0));
}

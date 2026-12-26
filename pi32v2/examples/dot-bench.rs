//! Compare register and two-memory-operand dot products on an FM-1.
//! Each row times 128 dependent predictions, as in a lossless audio decoder.
#![cfg_attr(target_os = "none", no_std)]
#![cfg_attr(target_os = "none", no_main)]
#![forbid(unsafe_code)]

use core::hint::black_box;
use fm1::{Board, display::SpiClock, enter_download_mode, entry, time::cycles};
use fm1_graphics::{TextGrid, palette};
use pi32v2::dsp::wrapping_dot_i32;

// MEM2 and the packed backend share the library's pi32v2_dsp gate. A
// flag passed only to the example leaves wrapping_dot_i32 on its Rust path.
#[cfg(target_arch = "pi32v2")]
const _: () = assert!(
    pi32v2::dsp::USES_PACKED_INSTRUCTIONS,
    "Use fm1/scripts/build-example.sh dot-bench to enable AC791N instructions"
);

entry!(bench);

const SAMPLES: usize = 128;
const MAX_TAPS: usize = 32;
type Block = [i32; MAX_TAPS + SAMPLES];

// Expand the small predictors in pairs so the compiler can hoist coefficients
// even with size optimization. The 32-tap baseline trades unrolling for space.
#[inline(always)]
fn register_dot<const N: usize>(a: &[i32; N], b: &[i32; N]) -> i64 {
    let product = |i: usize| i64::from(a[i]).wrapping_mul(i64::from(b[i]));
    let mut sum = 0i64;
    if N <= 12 {
        macro_rules! pair {
            ($i:literal) => {
                if N >= $i + 2 {
                    sum = sum.wrapping_add(product($i)).wrapping_add(product($i + 1));
                }
            };
        }
        pair!(0);
        pair!(2);
        pair!(4);
        pair!(6);
        pair!(8);
        pair!(10);
    } else {
        for i in 0..N {
            sum = sum.wrapping_add(product(i));
        }
    }
    sum
}

#[inline(never)]
#[allow(
    clippy::cast_possible_truncation,
    reason = "The recurrence is modulo 2^32."
)]
fn run<const N: usize, const NATIVE: bool>(a: &[i32; N], block: &mut Block, shift: u32) {
    // Moving one sample at a time makes the newest result the last input of
    // the next prediction. The first N samples supply the initial history.
    for i in 0..SAMPLES {
        let (history, output) = block[i..]
            .split_first_chunk_mut::<N>()
            .expect("N past samples");
        let sum = if NATIVE {
            wrapping_dot_i32(a, history)
        } else {
            register_dot(a, history)
        };
        output[0] = output[0].wrapping_add((sum >> shift) as i32);
    }
}

struct Reading {
    taps: u32,
    rust: u32,
    dsp: u32,
    matches: bool,
}

#[inline(never)]
fn compare<const N: usize>() -> Reading {
    const { assert!(N > 0 && N <= MAX_TAPS && N.is_multiple_of(2)) };
    // Use identical signed 15-bit taps and signed 25-bit starting values
    // for both kernels. Keep generation and resetting outside the timer.
    let mut state = 1u32;
    let mut word = || {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        state.cast_signed()
    };
    let taps = black_box(core::array::from_fn::<_, N, _>(|_| word() >> 17));
    let input: Block = core::array::from_fn(|_| word() >> 7);
    let mut rust = u32::MAX;
    let mut dsp = u32::MAX;
    let mut matches = true;
    let shift = black_box(13);

    // Include every output in the comparison. Take the minimum of eight
    // passes to reduce the influence of interrupt latency on the timer.
    for _ in 0..8 {
        let mut a = input;
        let mut b = input;
        let start = cycles();
        run::<N, false>(&taps, &mut a, shift);
        black_box(&a);
        rust = rust.min(cycles().wrapping_sub(start));

        let start = cycles();
        run::<N, true>(&taps, &mut b, shift);
        black_box(&b);
        dsp = dsp.min(cycles().wrapping_sub(start));
        matches &= a == b;
    }

    // Compare all 64 bits as well. Squaring i32::MIN gives 2^62, so
    // even the shortest benchmark row exercises carry and wraparound.
    let limit = black_box([i32::MIN; N]);
    matches &= wrapping_dot_i32(&limit, &limit) == register_dot(&limit, &limit);
    matches &= wrapping_dot_i32(&limit, &taps) == register_dot(&limit, &taps);

    // The predictor discards 13 low bits, and multiplying by i32::MIN
    // leaves the low 31 bits zero. Make the last product the only nonzero
    // term so the exact sum is -1, with all 64 bits set.
    let mut impulse = [0; N];
    *impulse.last_mut().expect("nonempty predictor") = -1;
    matches &= wrapping_dot_i32(black_box(&impulse), black_box(&[1; N])) == -1;

    Reading {
        taps: u32::try_from(N).expect("bounded taps"),
        rust,
        dsp,
        matches,
    }
}

fn measurements() -> [Reading; 6] {
    [
        compare::<4>(),
        compare::<6>(),
        compare::<8>(),
        compare::<10>(),
        compare::<12>(),
        compare::<32>(),
    ]
}

fn bench(board: Board) -> ! {
    show(board, measurements())
}

#[inline(never)]
fn show(mut board: Board, readings: [Reading; 6]) -> ! {
    let mut lcd = board.display.init_with_clock(SpiClock::Div1).expect("LCD");
    let mut grid = TextGrid::new();
    grid.invalidate();
    grid.text(0, 0, "PI32V2  LPC DOT", palette::WHITE);
    grid.text(0, 1, "128 SAMPLES / 24 MHZ", palette::MUTED);
    grid.text(0, 3, "TAPS    RUST    MEM2", palette::CYAN);
    let passed = readings.iter().all(|r| r.matches);
    for (row, r) in (4..).zip(readings) {
        grid.number(0, row, 4, r.taps, palette::WHITE);
        grid.number(6, row, 6, r.rust, palette::MUTED);
        if r.matches {
            grid.number(14, row, 6, r.dsp, palette::GREEN);
        } else {
            grid.text(14, row, "ERROR", palette::RED);
        }
    }
    if passed {
        grid.text(0, 11, "PASS  ALL LENGTHS", palette::GREEN);
    } else {
        grid.text(0, 11, "FAIL  SUM MISMATCH", palette::RED);
    }
    grid.text(0, 12, "TICKS / BEST OF 8", palette::MUTED);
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
fn kernels_agree() {
    assert!(measurements().iter().all(|r| r.matches));
}

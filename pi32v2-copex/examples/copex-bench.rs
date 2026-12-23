//! Time 256 calls with libm, the runtime, and the inline instruction, and check
//! the results. PLAY returns to download mode.
#![cfg_attr(target_os = "none", no_std)]
#![cfg_attr(target_os = "none", no_main)]

use core::hint::black_box;
use fm1::{Board, display::SpiClock, enter_download_mode, entry, time::cycles};
use fm1_graphics::{TextGrid, palette};
use pi32v2_copex::{self as fast, full};

entry!(bench);

const CALLS: usize = 256;

#[derive(Clone, Copy)]
struct Reading {
    name: &'static str,
    libm: u32,
    full: u32,
    fast: u32,
    accurate: bool,
}

#[inline(always)]
fn timed(input: &[f32; CALLS], out: &mut [f32; CALLS], f: impl Fn(f32) -> f32) -> u32 {
    let mut best = u32::MAX;
    for _ in 0..8 {
        let start = cycles();
        for (y, &x) in out.iter_mut().zip(black_box(input)) {
            *y = f(x);
        }
        black_box(&mut *out);
        best = best.min(cycles().wrapping_sub(start));
    }
    best
}

#[inline(always)]
fn compare(
    name: &'static str,
    input: &[f32; CALLS],
    libm: impl Fn(f32) -> f32,
    full: impl Fn(f32) -> f32,
    fast: impl Fn(f32) -> f32,
) -> Reading {
    let mut want = [0.0; CALLS];
    let mut got = [0.0; CALLS];
    let close = |got: &[f32; CALLS], want: &[f32; CALLS]| {
        got.iter()
            .zip(want)
            .all(|(g, w)| (g - w).abs() <= 1e-6 * w.abs().max(1.0))
    };
    let libm = timed(input, &mut want, libm);
    let full = timed(input, &mut got, full);
    let accurate = close(&got, &want);
    let fast = timed(input, &mut got, fast);
    Reading {
        name,
        libm,
        full,
        fast,
        accurate: accurate && close(&got, &want),
    }
}

#[inline(never)]
fn measurements() -> [Reading; 8] {
    let mut next = 0.3;
    let input = core::array::from_fn(|_| {
        next += 1.2 / 256.0;
        next
    });
    let input = &input;
    [
        compare("SIN", input, libm::sinf, full::sin, fast::sin),
        compare("EXP", input, libm::expf, full::exp, fast::exp),
        compare("LN", input, libm::logf, full::ln, fast::ln),
        compare(
            "POWF",
            input,
            |x| libm::powf(x, 0.7),
            |x| full::powf(x, 0.7),
            |x| fast::powf(x, 0.7),
        ),
        compare("TANH", input, libm::tanhf, full::tanh, fast::tanh),
        compare("SQRT", input, libm::sqrtf, full::sqrt, fast::sqrt),
        compare(
            "HYPOT",
            input,
            |x| libm::hypotf(x, 0.7),
            |x| full::hypot(x, 0.7),
            |x| fast::hypot(x, 0.7),
        ),
        compare(
            "ATAN2",
            input,
            |x| libm::atan2f(x, 0.7),
            |x| full::atan2(x, 0.7),
            |x| fast::atan2(x, 0.7),
        ),
    ]
}

fn bench(board: Board) -> ! {
    show(board, measurements())
}

#[inline(never)]
fn show(mut board: Board, results: [Reading; 8]) -> ! {
    let mut lcd = board.display.init_with_clock(SpiClock::Div1).expect("LCD");
    let mut grid = TextGrid::new();
    grid.invalidate();
    grid.text(0, 0, "256 CALLS / 24 MHZ", palette::WHITE);
    grid.text(0, 2, "       LIBM FULL FAST", palette::CYAN);
    for (r, row) in results.into_iter().zip(3..) {
        grid.text(0, row, r.name, palette::WHITE);
        grid.number(5, row, 6, r.libm, palette::MUTED);
        if r.accurate {
            grid.number(12, row, 4, r.full, palette::GREEN);
            grid.number(17, row, 4, r.fast, palette::GREEN);
        } else {
            grid.text(12, row, "FAIL", palette::RED);
        }
    }
    grid.text(0, 13, "PLAY TO EXIT", palette::MUTED);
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

#[cfg(test)]
#[test]
fn results_agree_with_libm() {
    for r in measurements() {
        assert!(r.accurate, "{}", r.name);
    }
}

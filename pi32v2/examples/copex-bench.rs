//! Time 256 calls with libm, the runtime, and the inline instruction, and check
//! the results. PLAY returns to download mode.
#![cfg_attr(target_os = "none", no_std)]
#![cfg_attr(target_os = "none", no_main)]

use core::hint::black_box;
use fm1::{Board, display::SpiClock, enter_download_mode, entry, time::cycles};
use fm1_graphics::{TextGrid, palette};
use pi32v2::copex::{self as fast, full};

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
    let start = cycles();
    for (y, &x) in out.iter_mut().zip(black_box(input)) {
        *y = f(x);
    }
    black_box(&mut *out);
    cycles().wrapping_sub(start)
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
    // Use an absolute tolerance near zero and a relative one above unit
    // magnitude. Reject nonfinite references first. An infinite reference
    // makes both the error and tolerance infinite for a finite result.
    let close = |got: &[f32; CALLS], want: &[f32; CALLS]| {
        got.iter()
            .zip(want)
            .all(|(g, w)| w.is_finite() && (g - w).abs() <= 1e-6 * w.abs().max(1.0))
    };
    let mut best = Reading {
        name,
        libm: u32::MAX,
        full: u32::MAX,
        fast: u32::MAX,
        accurate: true,
    };
    for _ in 0..8 {
        // Both paths share one output buffer. Check each against this
        // pass's reference before reusing it, outside the timed intervals.
        best.libm = best.libm.min(timed(input, &mut want, &libm));
        best.full = best.full.min(timed(input, &mut got, &full));
        best.accurate &= close(&got, &want);
        best.fast = best.fast.min(timed(input, &mut got, &fast));
        best.accurate &= close(&got, &want);
    }
    best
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
    timings(&mut grid, results);
    #[cfg(target_arch = "pi32v2")]
    cpu(&mut grid);
    grid.text(0, 14, "PLAY TO EXIT", palette::MUTED);
    grid.paint(&mut lcd).expect("write timings");
    lcd.flush().expect("finish display transfer");
    while !board.panel.button().is_pressed() {}
    enter_download_mode()
}

fn timings(grid: &mut TextGrid, results: [Reading; 8]) {
    grid.text(0, 0, "256 CALLS / 24 MHZ", palette::WHITE);
    grid.text(0, 1, "      LIBM FULL FAST", palette::CYAN);
    for (r, row) in results.into_iter().zip(2..) {
        grid.text(0, row, r.name, palette::WHITE);
        // Borrow the gap before FULL when a slow LIBM run needs six digits.
        let width = if r.libm >= 100_000 { 6 } else { 5 };
        grid.number(5, row, width, r.libm, palette::MUTED);
        if r.accurate {
            grid.number(11, row, 4, r.full, palette::GREEN);
            grid.number(16, row, 4, r.fast, palette::GREEN);
        } else {
            grid.text(11, row, "FAIL", palette::RED);
        }
    }
}

#[cfg(target_arch = "pi32v2")]
fn cpu(grid: &mut TextGrid) {
    use pi32v2::{asm, register};

    // Exercise the instructions outside the timed loops. The polling demo
    // has no interrupt set up to wake the core from IDLE.
    asm::nop();
    asm::csync();
    asm::ssync();
    grid.text(0, 10, "CPU    ICFG", palette::CYAN);
    grid.number(3, 10, 1, register::cnum(), palette::WHITE);
    grid.text(12, 10, hex(register::icfg()), palette::WHITE);
    for (row, name, value) in [
        (11, "SP", register::sp()),
        (12, "USP", register::usp()),
        (13, "SSP", register::ssp()),
    ] {
        grid.text(0, row, name, palette::CYAN);
        grid.text(4, row, hex(value), palette::WHITE);
    }
}

#[cfg(any(target_arch = "pi32v2", test))]
fn hex(mut value: u32) -> [u8; 8] {
    let mut digits = [0; 8];
    for digit in digits.iter_mut().rev() {
        *digit = b"0123456789ABCDEF"[(value & 15) as usize];
        value >>= 4;
    }
    digits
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

#[test]
fn catches_a_transient_mismatch_in_each_column() {
    use core::cell::Cell;

    // Inject one wrong sample on the first pass. All later passes agree.
    let input = [0.0; CALLS];
    for bad in 0..3 {
        let first = Cell::new(true);
        let sample = |column| {
            if column == bad && first.replace(false) {
                1.0
            } else {
                0.0
            }
        };
        let result = compare("TEST", &input, |_| sample(0), |_| sample(1), |_| sample(2));
        assert!(!result.accurate, "missed a mismatch in column {bad}");
    }
}

#[test]
fn rejects_an_infinite_reference() {
    use core::cell::Cell;

    for bad in [f32::INFINITY, f32::NEG_INFINITY] {
        let first = Cell::new(true);
        let reference = |x| if first.replace(false) { bad } else { x };
        let result = compare("TEST", &[1.0; CALLS], reference, |x| x, |x| x);
        assert!(!result.accurate);
    }
}

#[cfg(test)]
#[test]
fn timings_fit_the_lcd() {
    let reading = Reading {
        name: "ATAN2",
        libm: 12345,
        full: 6789,
        fast: 1234,
        accurate: true,
    };
    let mut grid = TextGrid::new();
    grid.invalidate();
    let mut results = [reading; 8];
    results[1].libm = 123_456;
    timings(&mut grid, results);
    let pending = grid.pending().expect("redraw");
    let mut bytes = pending.cells().skip(TextGrid::COLUMNS).map(|cell| cell.ch);
    for row in [
        b"      LIBM FULL FAST",
        b"ATAN212345 6789 1234",
        b"ATAN21234566789 1234",
    ] {
        assert_eq!(row.len(), TextGrid::COLUMNS);
        assert!(
            bytes
                .by_ref()
                .take(TextGrid::COLUMNS)
                .eq(row.iter().copied())
        );
    }
    assert_eq!(hex(0x01c7_c000), *b"01C7C000");
}

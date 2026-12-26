//! Check every supported in-place FFT on the FM-1. Press PLAY to exit.
#![cfg_attr(target_os = "none", no_std)]
#![cfg_attr(target_os = "none", no_main)]
#![forbid(unsafe_code)]

use fm1::{
    Board,
    display::{
        SpiClock,
        graphics::embedded_graphics::{
            mono_font::{MonoTextStyle, ascii::FONT_8X13},
            pixelcolor::Rgb565,
            prelude::*,
            text::{Baseline, Text},
        },
    },
    enter_download_mode, entry,
    fft::{
        Plan, Storage,
        probe::{self, Failure},
    },
};
use heapless::format;

entry!(smoke);

fn smoke(mut board: Board) -> ! {
    static STORAGE: Storage<{ probe::WORDS }> = Storage::new();
    let claim = board.take_fft(&STORAGE);
    let mut lcd = board
        .display
        .init_mipidsi(SpiClock::Div1, &mut board.timers)
        .expect("LCD");
    lcd.clear(Rgb565::BLACK).expect("clear LCD");
    let mut line = |y, color, msg: &str| {
        Text::with_baseline(
            msg,
            Point::new(8, y),
            MonoTextStyle::new(&FONT_8X13, color),
            Baseline::Top,
        )
        .draw(&mut lcd)
        .expect("LCD text");
    };
    line(12, Rgb565::CYAN, "AC791N  /  IN-PLACE FFT");
    match claim {
        Ok(mut fft) => exercise(&mut fft, &mut line),
        Err(error) => line(
            50,
            Rgb565::RED,
            &format!(32; "CLAIM {error:?}").expect("claim"),
        ),
    }
    line(210, Rgb565::CYAN, "PLAY  /  DOWNLOAD MODE");
    while board.panel.button().is_pressed() {}
    while !board.panel.button().is_pressed() {}
    enter_download_mode()
}

fn exercise(fft: &mut fm1::fft::Fft<{ probe::WORDS }>, line: &mut impl FnMut(i32, Rgb565, &str)) {
    // Start with the voice effect's real 128-point pair. Enumerate
    // the remaining lengths once, skipping unsupported directions.
    let lengths = [
        128, 10, 15, 20, 30, 32, 40, 60, 64, 80, 120, 160, 240, 256, 320, 480, 512, 960, 1024, 2048,
    ];
    let plans = lengths
        .into_iter()
        .flat_map(|n| {
            [
                Plan::real(n, false),
                Plan::real(n, true),
                Plan::complex(n, false),
                Plan::complex(n, true),
            ]
        })
        .flatten();

    let mut peak = 0;
    let mut passed = 0u32;
    for plan in plans {
        match probe::check(fft, plan, 1_000_000) {
            Ok(error) => {
                peak = peak.max(error);
                passed = passed.saturating_add(1);
            }
            Err(failure) => {
                let kind = if plan.is_real() { "REAL" } else { "COMPLEX" };
                let dir = if plan.is_inverse() { "INV" } else { "FWD" };
                let header = format!(48; "FFT FAIL {passed}/72\n{kind} {dir}  N={}",plan.len())
                    .expect("header");
                line(50, Rgb565::RED, &header);
                match failure {
                    Failure::Output {
                        index,
                        expected,
                        actual,
                    } => {
                        let detail = format!(80; "OUTPUT WORD {index}\nEXPECTED  {expected}\nACTUAL    {actual}").expect("output");
                        line(105, Rgb565::WHITE, &detail);
                    }
                    Failure::Before => line(105, Rgb565::WHITE, "LEADING GUARD CHANGED"),
                    Failure::After => line(105, Rgb565::WHITE, "TRAILING GUARD CHANGED"),
                    Failure::Driver(error) => line(
                        105,
                        Rgb565::WHITE,
                        &format!(32; "DRIVER {error:?}").expect("driver"),
                    ),
                }
                return;
            }
        }
    }

    if passed == 72 {
        line(50, Rgb565::GREEN, "FFT PASS 72/72");
        line(80, Rgb565::WHITE, "144 JOBS  /  GUARDS OK");
        line(
            105,
            Rgb565::WHITE,
            &format!(32; "MAX ERROR  {peak} LSB").expect("peak"),
        );
    } else {
        line(
            50,
            Rgb565::RED,
            &format!(32; "PLAN COUNT {passed}/72").expect("count"),
        );
    }
}

#[cfg(target_os = "none")]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    enter_download_mode()
}

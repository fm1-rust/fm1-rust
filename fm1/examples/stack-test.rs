//! FM-1 stack-limit survey. REC starts all trials. Results survive soft reset.
#![cfg_attr(target_os = "none", no_std)]
#![cfg_attr(target_os = "none", no_main)]

#[cfg(not(target_os = "none"))]
fn main() {}

#[cfg(target_os = "none")]
#[path = "stack-test/survey.rs"]
mod survey;

#[cfg(target_os = "none")]
mod target {
    use super::survey::{N, Survey, TOTAL};
    use core::fmt::Write;
    use fm1::{
        Board,
        display::{
            SpiClock,
            graphics::embedded_graphics::{
                mono_font::{MonoTextStyle, ascii::FONT_7X13},
                pixelcolor::Rgb565,
                prelude::*,
                text::{Baseline, Text},
            },
        },
        embedded_hal::delay::DelayNs,
        panel::{Button, Leds},
        power::WatchdogTimeout,
    };
    use heapless::String;

    const CASES: [&str; N as usize] = [
        "off large",
        "floor word",
        "move low",
        "push one",
        "push nine",
        "large push",
        "large GPR",
        "GPR below",
        "empty top",
        "move high",
        "top store",
        "SP store",
        "top pop",
    ];
    const BANKS: [&str; 4] = ["C0 USP", "C0 SSP", "C1 USP", "C1 SSP"];
    // SAFETY: the strong reference to the probe archive selects its early
    // hold before CRT. This image is the only owner of these vectors and RAM.
    #[unsafe(export_name = "main")]
    extern "C" fn start() -> ! {
        // SAFETY: crt0 transferred control once to CPU0, after RAM initialization.
        let mut board = unsafe { Board::from_reset() };
        let mut power = board.take_power().expect("power controller");
        let disarmed = power.disarm_watchdog().is_ok();
        // SAFETY: The probe prefix holds CPU1 before the CRT and stack-test.x
        // excludes the retained SRAM from both cores' stacks and statics.
        // This is the only claim and only this survey can release CPU1.
        let mut survey = unsafe { Survey::claim() };
        let next = survey.next();
        let mut stalled = !disarmed;
        if next < TOTAL && disarmed {
            if power.arm_watchdog(WatchdogTimeout::Sec2).is_ok() {
                // SAFETY: The watchdog is armed. This terminal bench owns
                // both timers, vectors, debug state, mailbox, and stacks
                // through reset. The board cannot be used again.
                unsafe { survey.run(next) }
            }
            stalled = true;
        }

        let mut lcd = board
            .display
            .init_mipidsi(SpiClock::Div1, &mut board.timers)
            .expect("LCD");
        let mut controls = board.panel.into_controls();
        let mut page = 0u32;
        loop {
            lcd.clear(Rgb565::BLACK).expect("LCD");
            let mut y = 4i32;
            let mut line = |s: &str| {
                Text::with_baseline(
                    s,
                    Point::new(3, y),
                    MonoTextStyle::new(&FONT_7X13, Rgb565::WHITE),
                    Baseline::Top,
                )
                .draw(&mut lcd)
                .expect("LCD");
                y = y.wrapping_add(16);
            };
            let mut buf = String::<42>::new();
            line("FM-1 stack-limit survey");
            if stalled {
                line("Watchdog unavailable. Trial held.");
            } else if next != TOTAL {
                line("REC  Run all 52 trials");
                line("One automatic reboot per trial");
            } else if page == 0 {
                line("        Write  Fault  Missing");
                for (base, bank) in (0..TOTAL).step_by(N as usize).zip(BANKS) {
                    let (mut writes, mut faults, mut missing) = (0u32, 0u32, 0u32);
                    for i in 0..N {
                        let seq = base.wrapping_add(i);
                        let bit = 1 << i;
                        let [status, end, msg, outside, ..] = survey.read(seq);
                        if status != 0 {
                            missing |= bit;
                        }
                        if status < 2 && outside != 0 {
                            writes |= bit;
                        }
                        if status == 0 && end == 2 && msg == 8 {
                            faults |= bit;
                        }
                    }
                    buf.clear();
                    write!(buf, "{bank}  {writes:04X}   {faults:04X}   {missing:04X}")
                        .expect("line");
                    line(&buf);
                }
                line("Bit 0 = disabled control");
                line("OCT+/-  Inspect trials");
            } else {
                let seq = page.wrapping_sub(1);
                let row = survey.read(seq);
                write!(
                    buf,
                    "{}  {}  #{:02}",
                    BANKS[(seq / N) as usize],
                    CASES[(seq % N) as usize],
                    seq
                )
                .expect("line");
                line(&buf);
                for (label, a, b) in [
                    ("status/end", 0, 1),
                    ("cause/EMU_CON", 2, 12),
                    ("out/in words", 3, 4),
                    ("first/last", 5, 6),
                    ("test/RETI", 11, 7),
                    ("USP/SSP", 8, 9),
                    ("SP/phase", 17, 21),
                    ("USP lo/hi", 16, 15),
                    ("SSP lo/hi", 14, 13),
                    ("boot/handler", 18, 20),
                    ("markers/R4", 10, 19),
                ] {
                    buf.clear();
                    write!(buf, "{label:<13}{:08X} {:08X}", row[a], row[b]).expect("line");
                    line(&buf);
                }
            }
            line("PLAY  Download mode");
            loop {
                board.timers.delay_us(100);
                let Some(scan) = controls.scan(&Leds::default()) else {
                    continue;
                };
                if scan.released(Button::Play) {
                    fm1::enter_download_mode()
                }
                if !stalled && next > TOTAL && scan.released(Button::Rec) {
                    survey.begin();
                    power.reboot();
                }
                if next == TOTAL {
                    if scan.released(Button::OctaveUp) {
                        page = page.wrapping_add(1) % (TOTAL + 1);
                        break;
                    }
                    if scan.released(Button::OctaveDown) {
                        page = page.wrapping_add(TOTAL) % (TOTAL + 1);
                        break;
                    }
                    if scan.released(Button::Home) {
                        page = 0;
                        break;
                    }
                    if scan.released(Button::Rec) {
                        survey.begin();
                        power.reboot();
                    }
                }
            }
        }
    }
}

#[cfg(target_os = "none")]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    fm1::enter_download_mode()
}

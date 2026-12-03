//! FM-1 stack-limit survey. REC starts all trials. Results survive soft reset.
#![cfg_attr(target_os = "none", no_std)]
#![cfg_attr(target_os = "none", no_main)]

#[cfg(not(target_os = "none"))]
fn main() {}

#[cfg(target_os = "none")]
mod target {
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

    #[link(name = "fm1_stack_test", kind = "static")]
    #[link(name = "fm1_cpu1_probe", kind = "static")]
    unsafe extern "C" {
        fn fm1_stack_survey_next() -> u32;
        fn fm1_stack_survey_begin();
        fn fm1_stack_survey_run(seq: u32) -> !;
        fn fm1_stack_survey_read(seq: u32, field: u32) -> u32;
    }
    const CASES: [&str; 13] = [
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
    const N: u32 = CASES.len() as u32;
    const TOTAL: u32 = N * 4;

    fn word(seq: u32, field: u32) -> u32 {
        // SAFETY: CPU0 reads by bounded indices. The peer is held on every results screen.
        unsafe { fm1_stack_survey_read(seq, field) }
    }
    // SAFETY: the strong reference to the probe archive selects its early
    // hold before CRT. This image is the only owner of these vectors and RAM.
    #[unsafe(export_name = "main")]
    extern "C" fn start() -> ! {
        // SAFETY: crt0 transferred control once to CPU0, after RAM initialization.
        let mut board = unsafe { Board::from_reset() };
        let mut power = board.take_power().expect("power controller");
        let disarmed = power.disarm_watchdog().is_ok();
        // SAFETY: CPU1 is held. Validate retained state before indexing it.
        let next = unsafe { fm1_stack_survey_next() };
        let mut stalled = !disarmed;
        if next < TOTAL && disarmed {
            if power.arm_watchdog(WatchdogTimeout::Sec2).is_ok() {
                // SAFETY: this terminal bench owns CPU0 timers, the two vectors,
                // the permanently reserved stacks, journal and test SRAM.
                unsafe { fm1_stack_survey_run(next) }
            }
            stalled = true;
        }

        let mut lcd = board
            .display
            .init_mipidsi(SpiClock::Div1, &mut board.timers)
            .expect("LCD");
        let mut controls = board.panel.into_controls();
        let mut page = 0;
        loop {
            lcd.clear(Rgb565::BLACK).expect("LCD");
            let mut y = 4;
            let mut line = |s: &str| {
                Text::with_baseline(
                    s,
                    Point::new(3, y),
                    MonoTextStyle::new(&FONT_7X13, Rgb565::WHITE),
                    Baseline::Top,
                )
                .draw(&mut lcd)
                .expect("LCD");
                y += 16;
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
                for (group, bank) in BANKS.iter().enumerate() {
                    let (mut writes, mut faults, mut missing) = (0u32, 0u32, 0u32);
                    for i in 0..N {
                        let seq = (group as u32) * N + i;
                        let bit = 1 << i;
                        let status = word(seq, 0);
                        if status != 0 {
                            missing |= bit;
                        }
                        if status < 2 && word(seq, 3) != 0 {
                            writes |= bit;
                        }
                        if status == 0 && word(seq, 1) == 2 && word(seq, 2) == 8 {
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
                let seq = page - 1;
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
                    write!(buf, "{label:<13}{:08X} {:08X}", word(seq, a), word(seq, b))
                        .expect("line");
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
                    // SAFETY: explicit survey start, CPU0 owns the journal.
                    unsafe { fm1_stack_survey_begin() };
                    power.reboot();
                }
                if next == TOTAL {
                    if scan.released(Button::OctaveUp) {
                        page = (page + 1) % (TOTAL + 1);
                        break;
                    }
                    if scan.released(Button::OctaveDown) {
                        page = (page + TOTAL) % (TOTAL + 1);
                        break;
                    }
                    if scan.released(Button::Home) {
                        page = 0;
                        break;
                    }
                    if scan.released(Button::Rec) {
                        // SAFETY: re-running the finished diagnostic replaces only its journal.
                        unsafe { fm1_stack_survey_begin() };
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

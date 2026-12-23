//! Draw complete pages between USB sessions. The LEDs carry live status.
#![forbid(unsafe_code)]

use crate::Report;
use core::fmt::Write;
use fm1::display::{
    Display,
    graphics::{
        Framebuffer,
        embedded_graphics::{
            mono_font::{
                MonoTextStyle,
                ascii::{FONT_7X13_BOLD, FONT_9X15_BOLD},
            },
            pixelcolor::Rgb565,
            prelude::*,
            primitives::Rectangle,
            text::{Baseline, Text},
        },
    },
};
use heapless::String;
use static_cell::ConstStaticCell;

type Frame = Framebuffer<240, 240>;
const INK: Rgb565 = Rgb565::new(1, 4, 6);
const WHITE: Rgb565 = Rgb565::WHITE;
const MINT: Rgb565 = Rgb565::new(9, 62, 22);
const GOLD: Rgb565 = Rgb565::new(31, 45, 6);
const BLUE: Rgb565 = Rgb565::new(13, 47, 31);

pub struct Screen {
    lcd: Display,
    frame: &'static mut Frame,
}

impl Screen {
    pub fn new(lcd: Display) -> Self {
        static FRAME: ConstStaticCell<Frame> = ConstStaticCell::new(Frame::new());
        Self {
            lcd,
            frame: FRAME.take(),
        }
    }

    fn text(&mut self, x: i32, y: i32, msg: &str, color: Rgb565, small: bool) {
        let font = if small {
            &FONT_7X13_BOLD
        } else {
            &FONT_9X15_BOLD
        };
        let Ok(_) = Text::with_baseline(
            msg,
            Point::new(x, y),
            MonoTextStyle::new(font, color),
            Baseline::Top,
        )
        .draw(self.frame);
    }

    fn heading(&mut self, title: &str, color: Rgb565) {
        let Ok(()) = self.frame.clear(INK);
        let Ok(()) = self
            .frame
            .fill_solid(&Rectangle::new(Point::zero(), Size::new(240, 27)), color);
        self.text(10, 6, title, INK, false);
    }

    fn finish(&mut self, hint: &str) {
        let Ok(()) = self.frame.fill_solid(
            &Rectangle::new(Point::new(10, 199), Size::new(220, 1)),
            BLUE,
        );
        self.text(10, 205, hint, WHITE, true);
        self.text(10, 222, "Hold PLAY 2s    M-Flasher", BLUE, true);
        if self
            .lcd
            .write_framebuffer_buffered(0, 0, self.frame)
            .and_then(|()| self.lcd.flush())
            .is_err()
        {
            // No more SPI writes through a failed controller.
            fm1::enter_download_mode();
        }
    }

    fn line(&mut self, y: i32, value: core::fmt::Arguments<'_>) {
        let mut line = String::<48>::new();
        let _ = line.write_fmt(value);
        self.text(10, y, &line, WHITE, true);
    }

    pub fn menu(&mut self, report: &Report, audio_failed: bool, device: bool) {
        self.heading("FM-1    /    USB CHECK", MINT);
        for (y, key, label) in [
            (37, "SEL", "MIDI + audio + log"),
            (61, "FX", "Serial console"),
            (85, "SAVE", "Export FM1 disk"),
            (
                109,
                "REC",
                if device {
                    "Reset for OTG host"
                } else {
                    "OTG stick  /  FINAL"
                },
            ),
        ] {
            self.text(10, y, key, GOLD, false);
            self.text(64, y, label, WHITE, false);
        }
        if audio_failed {
            self.text(10, 139, "Audio stopped. Restart board.", GOLD, true);
        } else if let Some(log) = report
            .host
            .as_ref()
            .filter(|log| log.starts_with("HOST interrupted "))
        {
            self.text(10, 139, log.trim_end(), GOLD, true);
            self.text(10, 155, "Remove OTG. Connect computer.", BLUE, true);
        } else if let Some(m) = &report.music {
            self.line(
                139,
                format_args!("MIDI TX {}  RX {}", m.sent.get(), m.received.get()),
            );
            self.line(
                155,
                format_args!("FIFO {}  LOG {}", m.frames.get(), m.logs.get()),
            );
        } else {
            self.text(10, 139, "Mac modes use a data cable.", BLUE, true);
            self.text(10, 155, "Only OTG needs extra power.", BLUE, true);
        }
        if report.host.is_some() {
            self.text(10, 173, "Host log: SAVE disk / SEL fm1 log", MINT, true);
        } else if let Some(c) = &report.serial {
            self.line(173, format_args!("CDC RX {}  LOST {}", c.bytes, c.lost));
        } else {
            self.line(173, format_args!("Disk ejects {}", report.ejected));
        }
        self.finish("Pick a lit button");
    }

    fn page(&mut self, title: &str, color: Rgb565, rows: &[&str], hint: &str) {
        self.heading(title, color);
        for (y, row) in (40..190).step_by(26).zip(rows) {
            self.text(10, y, row, WHITE, false);
        }
        self.finish(hint);
    }

    pub fn instrument(&mut self) {
        self.page(
            "01   MIDI + AUDIO",
            MINT,
            &[
                "FM-1 USB Instrument",
                "PLAY green = USB ready",
                "Ch 1   Notes 53 to 79",
                "Record 44.1 kHz stereo",
                "L 441 Hz    R 882 Hz",
                "MASTER = local only",
            ],
            "HOME menu    Mac: fm1 log",
        );
    }

    pub fn serial(&mut self) {
        self.page(
            "02   SERIAL",
            BLUE,
            &[
                "FM-1 Panel Log",
                "/dev/cu.usbmodem*",
                "Open at 115200 baud",
                "PLAY green = DTR",
                "Turn a knob or type.",
                "Check rx and lost.",
            ],
            "Close terminal, then HOME",
        );
    }

    pub fn disk(&mut self) {
        self.page(
            "03   DISK  /  READ ONLY",
            GOLD,
            &[
                "Open FM1 on the Mac.",
                "Copy LOGS.TXT for stats.",
                "PRESETS.BIN = 1024 B",
                "No flash data exposed.",
                "Eject FM1 on the Mac",
                "before leaving.",
            ],
            "HOME if already unmounted",
        );
    }

    pub fn confirm(&mut self) {
        self.page(
            "04   STICK  /  FAT32",
            GOLD,
            &[
                "Disconnect the Mac.",
                "Plug in a FAT32 stick",
                "using powered OTG.",
                "Direct stick, no hub.",
                "SEL reads the drive.",
                "Writes need approval.",
            ],
            "HOME restart",
        );
    }

    pub fn waiting(&mut self) {
        self.page(
            "04   USB HOST",
            BLUE,
            &[
                "Waiting for stick...",
                "Powered OTG required.",
                "Comparing 512 B / 4 KiB",
                "Reading FAT32 root",
            ],
            "HOME cancel and restart",
        );
    }

    pub fn arm(&mut self, action: &str) {
        self.page(
            "04   FAT32 ROOT OK",
            GOLD,
            &[
                "Scratch marker found",
                action,
                "Scratch drives only!",
                "Keep power connected.",
                "Hold SAVE 2s, release",
            ],
            "HOME skip and restart",
        );
    }

    pub fn busy(&mut self, phase: &str) {
        self.page(
            "04   USB STORAGE",
            GOLD,
            &[phase, "Keep drive connected."],
            "Please wait",
        );
    }

    pub fn recording(&mut self) {
        self.page(
            "04   RECORDING",
            MINT,
            &[
                "Storage check passed",
                "WAV preallocated",
                "FM1TAKE.WAV  ~12 s",
                "FX stops for recovery",
                "Keep drive connected.",
            ],
            "Please wait",
        );
    }

    pub fn preparing(&mut self) {
        self.page(
            "04   PREPARING WAV",
            GOLD,
            &[
                "Allocating 2 MiB",
                "before audio starts.",
                "May take a minute.",
                "Recording starts",
                "automatically.",
                "Keep drive connected.",
            ],
            "Please wait",
        );
    }

    pub fn result(
        &mut self,
        result: Result<super::stick::Outcome, &'static str>,
        peak: usize,
        stats: &super::stick::Stats,
    ) {
        use super::stick::{FIFO_BLOCKS, Outcome};
        self.heading("04   USB HOST", if result.is_ok() { MINT } else { GOLD });
        let (label, blocks) = super::stick::description(result);
        self.text(10, 44, label, WHITE, true);
        if stats.writes > 0 || peak > 0 {
            self.line(
                64,
                format_args!("{} PCM frames   {} ms", stats.sectors * 128, stats.ms),
            );
            self.line(
                82,
                format_args!("Peak FIFO {peak}/{FIFO_BLOCKS}  Max {} ms", stats.longest),
            );
            self.line(
                100,
                format_args!(
                    "WR {}  Multi {}  RD {}",
                    stats.writes, stats.grouped, stats.reads
                ),
            );
            if matches!(result, Ok(Outcome::Checkpoint(_)))
                || (result.is_err() && stats.sectors > 0)
            {
                self.line(122, format_args!("Restart to check WAV"));
            } else if result.is_err() {
                self.line(122, format_args!("Inspect on computer"));
            }
        } else if let Some(n) = blocks {
            if matches!(result, Ok(Outcome::Root(_))) {
                self.line(72, format_args!("{n} sectors"));
                self.line(96, format_args!("512 B / 4 KiB match"));
            } else {
                self.line(72, format_args!("{} PCM frames", n * 128));
            }
        } else {
            self.line(74, format_args!("Inspect on computer"));
        }
        self.text(10, 150, "Remove the OTG adapter.", WHITE, false);
        self.text(10, 172, "Connect Mac. Tap SAVE for logs.", MINT, true);
        self.finish("SAVE log disk    HOME menu");
    }
}

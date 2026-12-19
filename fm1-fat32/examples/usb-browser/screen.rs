//! Draw on the CPU while the panel scanner continues to collect actions.
use super::{Stop, analysis::Analysis, list::List, monitor::Report, stress::micros};
use crate::DIAGNOSTIC;
use core::fmt::Write;
use fm1::display::{
    Display,
    graphics::{
        Framebuffer,
        embedded_graphics::{
            mono_font::{
                MonoTextStyle,
                iso_8859_1::{FONT_7X13_BOLD, FONT_9X15_BOLD},
            },
            pixelcolor::Rgb565,
            prelude::*,
            primitives::Rectangle,
            text::{Baseline, Text},
        },
    },
};
use fm1::usb_host::Error as UsbError;
use fm1_fat32::Error;
use heapless::String;
use static_cell::ConstStaticCell;

const BG: Rgb565 = Rgb565::new(1, 4, 5);
const MINT: Rgb565 = Rgb565::new(9, 62, 22);
const MUTED: Rgb565 = Rgb565::new(17, 42, 23);
const AMBER: Rgb565 = Rgb565::new(31, 44, 5);
const WHITE: Rgb565 = Rgb565::WHITE;

type Frame = Framebuffer<240, 240>;

pub(super) struct Screen<'a> {
    panel: &'a mut Display,
    frame: &'static mut Frame,
}

impl<'a> Screen<'a> {
    pub fn new(panel: &'a mut Display) -> Self {
        static FRAME: ConstStaticCell<Frame> = ConstStaticCell::new(Frame::new());
        Self {
            panel,
            frame: FRAME.take(),
        }
    }

    fn rect(&mut self, x: i32, y: i32, w: u32, h: u32, fill: Rgb565) {
        let area = Rectangle::new(Point::new(x, y), Size::new(w, h));
        let Ok(()) = self.frame.fill_solid(&area, fill);
    }

    fn text(&mut self, x: i32, y: i32, text: &str, ink: Rgb565, small: bool) {
        let font = if small {
            &FONT_7X13_BOLD
        } else {
            &FONT_9X15_BOLD
        };
        let style = MonoTextStyle::new(font, ink);
        let Ok(_) =
            Text::with_baseline(text, Point::new(x, y), style, Baseline::Top).draw(self.frame);
    }

    fn header(&mut self, title: &str) {
        let Ok(()) = self.frame.clear(BG);
        self.rect(0, 0, 240, 25, MINT);
        self.text(10, 5, title, BG, false);
        self.text(161, 6, "READ ONLY", BG, true);
    }

    fn show(&mut self, hint: &str) {
        self.rect(10, 200, 220, 1, MUTED);
        self.text(12, 205, hint, WHITE, true);
        self.text(
            12,
            222,
            if DIAGNOSTIC {
                "PLAY restart   HOLD PLAY exit"
            } else {
                "PLAY rescan   HOLD PLAY exit"
            },
            MUTED,
            true,
        );
        self.panel
            .write_framebuffer_buffered(0, 0, self.frame)
            .expect("write LCD");
        self.panel.flush().expect("finish LCD transfer");
    }

    fn line(&mut self, y: i32, ink: Rgb565, args: core::fmt::Arguments<'_>) {
        let mut label = String::<48>::new();
        let _ = label.write_fmt(args);
        self.text(12, y, &label, ink, true);
    }

    pub fn waiting(&mut self) {
        self.header(if DIAGNOSTIC {
            "EMBASSY / USB"
        } else {
            "USB / FAT32"
        });
        self.text(12, 84, "Waiting for drive", WHITE, false);
        self.text(12, 109, "Powered OTG adapter, no hub", AMBER, true);
        self.show(if DIAGNOSTIC {
            "Read test starts on connect"
        } else {
            "Turn SELECT to browse"
        });
    }

    fn counters(&mut self, report: &Report) {
        let retries = report.transport.packet_retries;
        let resets = report.transport.recoveries;
        let late = report
            .transport
            .bulk_in_probe
            .map_or(0, |probe| probe.late_packets);
        let ink = if retries == 0 && resets == 0 && late == 0 {
            WHITE
        } else {
            AMBER
        };
        self.line(
            179,
            ink,
            format_args!("RETRY {retries}   BOT {resets}   LATE {late}"),
        );
    }

    pub fn dashboard(&mut self, report: &Report, paused: bool) {
        self.header(if paused {
            "EMBASSY / PAUSE"
        } else {
            "EMBASSY / RUN"
        });
        self.text(12, 32, "READ        KiB/s        MAX us", MUTED, true);
        for (y, label, stats) in [
            (50, "512 B", report.single),
            (70, "4 KiB", report.bulk),
            (90, "FAT32", report.browser),
        ] {
            let mut value = String::<32>::new();
            if stats.reads == 0 {
                let _ = write!(value, "{label}       -          -");
            } else {
                let _ = write!(
                    value,
                    "{label}  {:>6}  {:>9}",
                    stats.kib_per_second(),
                    micros(stats.worst)
                );
            }
            self.text(
                12,
                y,
                &value,
                if stats.reads == 0 { MUTED } else { WHITE },
                false,
            );
        }
        self.rect(10, 112, 220, 1, MUTED);
        self.line(
            120,
            MINT,
            format_args!("VERIFIED  {} x 4 KiB", report.verified),
        );
        self.line(140, WHITE, format_args!("LAST LBA  {}", report.lba));
        self.line(
            159,
            WHITE,
            format_args!("FAT32     {} reads", report.browser.reads),
        );
        self.counters(report);
        self.show(if paused {
            "SEL resume       HOME browse"
        } else {
            "SEL pause        HOME browse"
        });
    }

    pub fn stopped(&mut self, activity: &str, stop: Stop, report: &Report) {
        self.header(if DIAGNOSTIC {
            "EMBASSY / STOP"
        } else {
            "USB / STOPPED"
        });
        let mut detail = String::<40>::new();
        let mut phase = report.transport.phase;
        self.timing(report, &stop);
        let reason = match stop {
            Stop::Mismatch { lba, byte } => {
                let _ = write!(detail, "LBA {lba}   BYTE {byte}");
                phase = "VERIFY";
                "Read mismatch"
            }
            Stop::Read(Error::Device(err)) => match err {
                UsbError::RegisterTimeout { register, write } => {
                    let op = if write { "WRITE" } else { "READ" };
                    let _ = write!(detail, "SIE {op}  REG 0x{register:02X}");
                    "Register timeout"
                }
                UsbError::PacketTimeout { packet, status } => {
                    let _ = write!(detail, "{packet}  CSR 0x{status:02X}");
                    "Packet timeout"
                }
                UsbError::FrameTimeout => "Frame register timeout",
                UsbError::Disconnected => "Drive removed",
                UsbError::NoFrames => "No USB frames",
                UsbError::Stall => "Endpoint stalled",
                UsbError::Transfer => "USB transfer failed",
                UsbError::Protocol => "Invalid USB reply",
                UsbError::Unsupported => "Unsupported drive",
                UsbError::NotReady => "Drive not ready",
                UsbError::OutOfBounds => "LBA out of range",
                UsbError::CommandFailed => "SCSI command failed",
                _ => "USB error",
            },
            Stop::Read(err) => {
                let _ = write!(detail, "{err:?}");
                phase = "FAT32";
                "Filesystem error"
            }
        };
        self.text(12, 33, reason, AMBER, false);
        self.text(12, 54, &detail, WHITE, detail.len() > 24);
        self.rect(10, 76, 220, 1, MUTED);
        let trace = report.transport;
        if phase == "IDLE" {
            self.text(12, 83, activity, MINT, true);
        } else {
            self.line(83, MINT, format_args!("{activity}   {phase}"));
        }
        if report.sectors != 0 {
            self.line(
                102,
                WHITE,
                format_args!("LAST READ   LBA {} x{}", report.lba, report.sectors),
            );
            self.line(
                121,
                WHITE,
                format_args!(
                    "{}/{} B   {} us",
                    trace.data_bytes,
                    report.sectors << 9,
                    micros(report.elapsed)
                ),
            );
            self.line(
                159,
                WHITE,
                format_args!("VERIFIED  {} x 4 KiB", report.verified),
            );
            self.counters(report);
        }
        self.show(if DIAGNOSTIC {
            "Take a photo before restarting"
        } else {
            "Reconnecting..."
        });
    }

    fn timing(&mut self, report: &Report, stop: &Stop) {
        if let Stop::Read(Error::Device(UsbError::PacketTimeout {
            packet: "BULK IN",
            status: 0x20,
        })) = stop
            && let Some(probe) = report.transport.bulk_in_probe
        {
            let ms = probe.observation_ms;
            match probe.frames {
                Some(n) => self.line(140, AMBER, format_args!("USB FRAMES {n} IN {ms} ms")),
                None => self.line(140, AMBER, format_args!("USB FRAMES ? IN {ms} ms")),
            }
            return;
        }
        if report.sectors != 0 {
            self.line(
                140,
                MUTED,
                format_args!("GAP BEFORE READ   {} ms", report.gap_ms),
            );
        }
    }

    pub fn status(&mut self, title: &str, detail: &str, action: &str) {
        self.header("USB / FAT32");
        self.text(12, 85, title, WHITE, false);
        self.text(12, 110, detail, AMBER, true);
        self.show(action)
    }

    pub fn directory(&mut self, list: &List) {
        self.header("USB / FAT32");
        let name = list
            .path
            .rsplit('/')
            .next()
            .filter(|s| !s.is_empty())
            .unwrap_or("ROOT");
        self.text(12, 33, &compact(name), MINT, false);
        if list.rows.is_empty() {
            self.text(12, 97, "Empty folder", MUTED, false);
            self.show(if list.path.is_empty() {
                if DIAGNOSTIC {
                    "HOME test"
                } else {
                    "PLAY rescan"
                }
            } else {
                "HOME back"
            });
            return;
        }
        let mut y = 54;
        for (index, row) in list.rows.iter().enumerate() {
            let selected = index == list.selected();
            if selected {
                self.rect(6, y, 228, 22, MINT);
            }
            let ink = if selected {
                BG
            } else if row.folder {
                AMBER
            } else {
                WHITE
            };
            self.text(
                12,
                y.saturating_add(3),
                if row.folder { "/" } else { "-" },
                ink,
                false,
            );
            self.text(
                28,
                y.saturating_add(3),
                &compact(row.name.as_str()),
                ink,
                false,
            );
            y = y.saturating_add(24);
        }
        let mut hint = String::<48>::new();
        if list.path.is_empty() && !DIAGNOSTIC {
            let _ = write!(hint, "SELECT move  SEL open  #{}", list.number());
        } else {
            let home = if list.path.is_empty() { "test" } else { "back" };
            let _ = write!(hint, "SEL open  HOME {home}    #{}", list.number());
        }
        self.show(&hint)
    }

    fn file(&mut self, title: &str, name: &str, bytes: u64) {
        self.header(title);
        self.text(12, 32, &compact(name), WHITE, false);
        let mut size = String::<32>::new();
        let _ = write!(size, "{bytes} bytes");
        self.text(12, 51, &size, MUTED, true);
    }

    pub fn bytes(&mut self, name: &str, size: u64, data: &[u8]) {
        self.file("USB / FILE", name, size);
        self.text(
            12,
            76,
            if data.is_empty() {
                "EMPTY FILE"
            } else {
                "HEADER / HEX"
            },
            MINT,
            true,
        );
        let mut y = 96;
        for group in data.chunks(8) {
            let mut hex = String::<24>::new();
            for byte in group {
                let _ = write!(hex, "{byte:02X} ");
            }
            self.text(12, y, &hex, WHITE, false);
            y = y.saturating_add(21);
        }
        self.show("HOME back")
    }

    #[allow(
        clippy::arithmetic_side_effects,
        reason = "216 pixels from x=12. Height is a 5-bit value. Tempo has a fixed divisor."
    )]
    pub fn analysis(&mut self, name: &str, size: u64, data: &Analysis) {
        self.file("USB / ANLZ", name, size);
        let mut label = String::<42>::new();
        if let Some(t) = data.tempo {
            let _ = write!(label, "{}.{:02} BPM  ", t / 100, t % 100);
        }
        if data.beats == 0 {
            let _ = label.push_str("No beat grid");
        } else {
            let _ = write!(label, "{} beats", data.beats);
        }
        self.text(12, 69, &label, AMBER, false);
        let kind = if data.detail {
            "DETAIL 0-7.2s"
        } else if data.preview {
            "OVERVIEW"
        } else {
            "NO PWAV / PWV3"
        };
        self.text(12, 88, kind, MUTED, true);
        self.rect(12, 133, 216, 1, MUTED);
        for (x, (&height, &tick)) in (12..).zip(data.heights.iter().zip(&data.ticks)) {
            if height > 0 {
                self.rect(x, 133 - i32::from(height), 1, 2 * u32::from(height), MINT);
            }
            match tick {
                2 => self.rect(x, 166, 1, 12, AMBER),
                1 => self.rect(x, 171, 1, 7, WHITE),
                _ => {}
            }
        }
        if data.beats != 0 {
            self.text(12, 182, "GRID 0-7.2s", MUTED, true);
            self.text(137, 182, "1 = AMBER", AMBER, true);
        }
        self.show("HOME back")
    }
}

// Preserve extensions and full UTF-8 path components even if the LCD label is short.
fn compact(text: &str) -> String<88> {
    let mut label = String::new();
    let count = text.chars().count();
    if count <= 22 {
        let _ = label.push_str(text);
    } else {
        for character in text
            .chars()
            .take(14)
            .chain("...".chars())
            .chain(text.chars().skip(count.saturating_sub(5)))
        {
            let _ = label.push(character);
        }
    }
    label
}

//! The LCD is synchronous and only updated between commands. Keep the
//! first failure visible indefinitely, including the mode and block.
use super::{Result, Run, Stop, TRIALS};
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
use heapless::String;
use static_cell::ConstStaticCell;

const BG: Rgb565 = Rgb565::new(1, 4, 5);
const MINT: Rgb565 = Rgb565::new(9, 62, 22);
const DIM: Rgb565 = Rgb565::new(18, 43, 24);
const HOT: Rgb565 = Rgb565::new(31, 15, 7);
const GOLD: Rgb565 = Rgb565::new(31, 49, 6);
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
    fn row(&mut self, y: i32, ink: Rgb565, args: core::fmt::Arguments<'_>) {
        let mut buf = String::<72>::new();
        let _ = buf.write_fmt(args);
        let style = MonoTextStyle::new(&FONT_7X13_BOLD, ink);
        let Ok(_) =
            Text::with_baseline(&buf, Point::new(8, y), style, Baseline::Top).draw(self.frame);
    }
    #[cfg(not(feature = "usb-queue"))]
    pub fn details(&mut self, r: &Run) {
        let Ok(()) = self.frame.clear(BG);
        self.row(6, MINT, format_args!("USB66F  WITHDRAWAL LOG"));
        self.row(25, DIM, format_args!("Stable packet prefix   count"));
        for (y, n) in (43..).step_by(15).zip([0, 1, 32, 33, 34, 64, 65, 66]) {
            let v = r.coverage[n];
            self.row(
                y,
                if v == 0 { GOLD } else { WHITE },
                format_args!("         {n:>2}/66         {v:>4}"),
            );
        }
        self.row(
            166,
            MINT,
            format_args!(
                "At 1   avg {} us",
                r.early_us.checked_div(r.early_count).unwrap_or(0)
            ),
        );
        self.row(181, MINT, format_args!("At 1   max {} us", r.early_max));
        self.row(
            197,
            DIM,
            format_args!("Uncertain {}   EP0 {}", r.raced, r.ep0),
        );
        self.row(218, WHITE, format_args!("SEL result     PLAY 2s exit"));
        self.flush();
    }
    #[cfg(feature = "usb-queue")]
    pub fn details(&mut self, r: &Run) {
        let Ok(()) = self.frame.clear(BG);
        self.row(6, MINT, format_args!("USB66Q    QUEUE LOG"));
        self.row(
            25,
            WHITE,
            format_args!("Held {}   late {}", r.queue.held, r.queue.late),
        );
        self.row(
            42,
            WHITE,
            format_args!("Suppressed {}   raced {}", r.queue.skipped, r.raced),
        );
        self.row(
            59,
            DIM,
            format_args!("Prefix  1/67  {}/{}", r.coverage[1], r.coverage[67]),
        );
        self.row(
            76,
            DIM,
            format_args!("       65/66  {}/{}", r.coverage[65], r.coverage[66]),
        );
        self.row(
            93,
            DIM,
            format_args!("     131/132  {}/{}", r.coverage[131], r.coverage[132]),
        );
        self.row(114, WHITE, format_args!("Same drive   mean / max us"));
        self.row(
            133,
            MINT,
            format_args!(
                "C66   {} / {}",
                r.queue.control.mean(),
                r.queue.control.peak
            ),
        );
        self.row(
            151,
            MINT,
            format_args!("IRQ   {} / {}", r.queue.chain.mean(), r.queue.chain.peak),
        );
        self.row(
            170,
            WHITE,
            format_args!(
                "Drain {} / {} us",
                r.tail.checked_div(r.done).unwrap_or(0),
                r.peak
            ),
        );
        self.row(
            190,
            WHITE,
            format_args!(
                "Cut 1 {} / {} us",
                r.early_us.checked_div(r.early_count).unwrap_or(0),
                r.early_max
            ),
        );
        self.row(218, WHITE, format_args!("SEL result     PLAY 2s exit"));
        self.flush();
    }
    pub fn show(&mut self, r: &Run, result: Option<Result<()>>) {
        #[cfg(feature = "usb-queue")]
        let (title, accent) = match result {
            Some(Err(_)) => ("USB66Q  STOP", HOT),
            Some(Ok(())) if !r.clean() => ("USB66Q  CHECK", GOLD),
            Some(Ok(())) => ("USB66Q  PASS", MINT),
            None => ("USB66Q  READ ONLY", MINT),
        };
        #[cfg(not(feature = "usb-queue"))]
        let (title, accent) = match result {
            Some(Err(_)) => ("USB66F  STOP", HOT),
            Some(Ok(())) if !r.clean() => ("USB66F  CHECK", GOLD),
            Some(Ok(())) => ("USB66F  PASS", MINT),
            None => ("USB66F  READ ONLY", MINT),
        };
        let Ok(()) = self.frame.clear(BG);
        let Ok(()) = self
            .frame
            .fill_solid(&Rectangle::new(Point::zero(), Size::new(240, 25)), accent);
        let style = MonoTextStyle::new(&FONT_9X15_BOLD, BG);
        let Ok(_) =
            Text::with_baseline(title, Point::new(8, 5), style, Baseline::Top).draw(self.frame);
        if r.stage == "READY" {
            self.row(37, WHITE, format_args!("Finish and discard"));
            self.row(62, MINT, format_args!("Tap SEL to start"));
            self.row(
                83,
                WHITE,
                format_args!("{} pairs on one connection", TRIALS),
            );
            self.row(101, WHITE, format_args!("Withdraw and verify"));
            self.row(119, WHITE, format_args!("Check data and guards"));
            self.row(148, GOLD, format_args!("Powered stick with varied data"));
            self.row(166, DIM, format_args!("Keep the drive attached"));
            self.row(190, WHITE, format_args!("Photograph result and log"));
        } else {
            self.row(
                29,
                accent,
                format_args!("{}   {}/{}", r.mode.name(), r.trial, TRIALS),
            );
            if r.stage == "ENUMERATE" {
                self.row(46, WHITE, format_args!("ENUMERATE    {} ms", r.enum_ms));
            } else {
                self.row(46, WHITE, format_args!("{}  LBA {}", r.stage, r.lba));
            }
            self.row(
                63,
                WHITE,
                format_args!("Discard {:>3}    next OK {:>3}", r.done, r.verified),
            );
            let covered = r.coverage.iter().filter(|&&n| n != 0).count();
            self.row(
                80,
                WHITE,
                format_args!(
                    "At 1 {}   coverage {}/{}",
                    r.early_count,
                    covered,
                    r.coverage.len()
                ),
            );
            self.row(
                97,
                DIM,
                format_args!("WD {}    RET {}    EP0 {}", r.wd, r.ret, r.ep0),
            );
            if let (Some(a), Some(b)) = (r.before, r.after) {
                self.row(
                    114,
                    DIM,
                    format_args!("Aim {}   before {}   after {}", r.cut, a, b),
                );
            }
            if let Some(Err(e)) = result {
                match e {
                    Stop::Usb(e) => match e {
                        super::Error::RegisterTimeout { register, write } => {
                            let dir = if write { "write" } else { "read" };
                            self.row(133, HOT, format_args!("SIE {dir} timeout 0x{register:02X}"));
                        }
                        super::Error::PacketTimeout { packet, status } => {
                            self.row(
                                133,
                                HOT,
                                format_args!("{packet} timeout CSR 0x{status:02X}"),
                            );
                        }
                        _ => self.row(133, HOT, format_args!("USB {e:?}")),
                    },
                    Stop::Late(d) | Stop::Data(d) | Stop::Header(d) => {
                        let name = match e {
                            Stop::Late(_) => "REUSED",
                            Stop::Data(_) => "DATA",
                            _ => "EP0",
                        };
                        self.row(
                            133,
                            HOT,
                            format_args!(
                                "{name} +{} EXP {:02X} GOT {:02X}",
                                d.offset, d.expected, d.got
                            ),
                        );
                    }
                    Stop::DmaGuard(name, i) => {
                        self.row(133, HOT, format_args!("GUARD {name} +{i}"))
                    }
                    other => {
                        let what = match other {
                            Stop::Timeout => "Timed out",
                            Stop::InvalidHeader => "Invalid device descriptor",
                            Stop::ChangedSize => "Disk size changed",
                            Stop::NoSamples => "Need varied data on drive",
                            Stop::Recovery => "BOT reset recovery",
                            Stop::Timer => "Timer stopped during hold",
                            Stop::Guard => "Destination guard changed",
                            Stop::Counter => "Packet or clock mismatch",
                            Stop::Cancel => "Cancellation mismatch",
                            _ => "Wrong port mode",
                        };
                        self.row(133, HOT, format_args!("{what}"));
                    }
                }
                if let Some((addr, [ty, req, v0, v1, i0, i1, n0, n1])) = r.req {
                    self.row(
                        152,
                        WHITE,
                        format_args!("A{addr}  TYPE {ty:02X}  REQ {req:02X}"),
                    );
                    self.row(
                        168,
                        WHITE,
                        format_args!(
                            "VAL {v1:02X}{v0:02X} IDX {i1:02X}{i0:02X} N {}",
                            u16::from_le_bytes([n0, n1])
                        ),
                    );
                } else if let Some(n) = r.last_status {
                    self.row(171, DIM, format_args!("Last command prefix {n}/66"));
                }
            } else {
                self.row(
                    135,
                    MINT,
                    format_args!("Finish avg {} us", r.tail.checked_div(r.done).unwrap_or(0)),
                );
                self.row(152, MINT, format_args!("Finish max {} us", r.peak));
                if result.is_some() {
                    self.row(174, WHITE, format_args!("Guards and data OK"));
                    self.row(191, accent, format_args!("Final polling reread OK"));
                }
            }
        }
        if result.is_some() {
            self.row(218, MINT, format_args!("SEL log        PLAY 2s exit"));
        } else {
            self.row(218, DIM, format_args!("Hold PLAY 2s for M-Flasher"));
        }
        self.flush();
    }
    fn flush(&mut self) {
        self.panel
            .write_framebuffer_buffered(0, 0, self.frame)
            .expect("LCD");
        self.panel.flush().expect("flush LCD");
    }
}

//! Receive BLE MIDI from a DJControl Mix Ultra. USB stays unused.
//! Hold PLAY for two seconds to return to M-Flasher.
#![cfg_attr(target_os = "none", no_std)]
#![cfg_attr(target_os = "none", no_main)]

use core::fmt::Write;
use fm1::display::graphics::embedded_graphics::{
    mono_font::{MonoTextStyleBuilder, ascii::FONT_9X18_BOLD},
    pixelcolor::Rgb565,
    prelude::*,
    text::{Baseline, Text},
};
use fm1::{
    Board,
    display::{SpiClock, graphics::MipidsiDisplay},
    enter_download_mode, entry,
};
use fm1_bluetooth::{
    BluetoothExt, Failure, Link, MidiCentral, Pairing, PairingStage, ReceiveError, StartError,
};
use heapless::String;

entry!(run);

fn hercules(name: &[u8]) -> bool {
    let compact = name
        .iter()
        .filter(|b| b.is_ascii_alphanumeric())
        .map(u8::to_ascii_lowercase);
    compact.clone().eq(b"djcontrolmixultra".iter().copied())
        || compact.eq(b"herculesdjcontrolmixultra".iter().copied())
}

#[derive(Default)]
struct Monitor {
    since: u32,
    previous: Option<Link>,
    attempts: u32,
    reports: u32,
    messages: u32,
    overruns: u32,
    last: Option<[u8; 4]>,
    reason: &'static str,
    code: Option<u8>,
    paused: bool,
}

impl Monitor {
    fn poll(&mut self, central: &mut MidiCentral, now: u32) {
        let link = central.link();
        if self.previous != Some(link) {
            self.since = now;
            self.previous = Some(link);
            if link == Link::StopFailed {
                self.last = None;
                self.code = None;
                self.reason = "";
                self.paused = false;
            } else if link == Link::Scanning {
                self.last = None;
                let failure = central.failure();
                // Do not repeat pairing prompts without a deliberate retry.
                self.paused = matches!(
                    failure,
                    Some(
                        Failure::Pairing(_)
                            | Failure::PairingDisconnected(_)
                            | Failure::PairingRequired
                    )
                );
                self.code = match failure {
                    Some(
                        Failure::Pairing(code)
                        | Failure::PairingDisconnected(code)
                        | Failure::Disconnected(code)
                        | Failure::Discovery(code),
                    ) => Some(code),
                    _ => None,
                };
                self.reason = match failure {
                    Some(Failure::PairingRequired) => "PAIRING REQUIRED",
                    Some(Failure::Pairing(0xff)) => "PAIR TIMEOUT",
                    Some(Failure::Pairing(_)) => "PAIRING FAILED",
                    Some(Failure::PairingDisconnected(_)) => "PAIR LINK LOST",
                    Some(Failure::NoMidi) => "NO MIDI SERVICE",
                    Some(Failure::Disconnected(_)) => "LINK LOST",
                    Some(_) => "DISCOVERY FAILED",
                    None => self.reason,
                };
            }
        }
        let elapsed = now.wrapping_sub(self.since);
        match link {
            Link::Scanning => {
                // Consume even during the one-second retry delay. A fresh
                // report is required before each attempt.
                if let Some(report) = central.try_scan() {
                    self.reports = self.reports.wrapping_add(1);
                    if !self.paused
                        && (self.attempts == 0 || elapsed >= 100)
                        && hercules(&report.name)
                        && matches!(central.midi().aes_status(), Some((_, None)))
                        && central.connect(report.peer)
                    {
                        self.attempts = self.attempts.wrapping_add(1);
                        self.code = None;
                        self.reason = "";
                    }
                }
            }
            Link::Connecting if elapsed >= 300 => {
                self.reason = "CONNECT TIMEOUT";
                central.cancel();
            }
            Link::Ready => {
                self.reason = "";
                match central.midi().try_receive() {
                    Ok(Some(event)) => {
                        self.last = Some(event.packet);
                        self.messages = self.messages.wrapping_add(1);
                    }
                    Err(ReceiveError::Overrun) => self.overruns = self.overruns.wrapping_add(1),
                    _ => {}
                }
            }
            _ => {}
        }
    }

    fn draw(&self, lcd: &mut MipidsiDisplay, central: &mut MidiCentral) {
        let aes = central.midi().aes_status();
        if matches!(aes, Some((_, Some(_)))) {
            line(lcd, 66, "AES FAULT / RESET", Rgb565::RED);
            for y in [86, 118, 140, 162, 184] {
                line(lcd, y, "", Rgb565::WHITE);
            }
            return;
        }
        let encryption = central.midi().encryption();
        let status = match self.previous {
            Some(Link::StopFailed) => "WL82 BUSY / RESET",
            _ if self.paused => "TAP PLAY TO RETRY",
            Some(Link::Connecting) => "CONNECTING",
            Some(Link::Connected) => match encryption.stage {
                Some(PairingStage::Features) => "CHECKING FEATURES",
                Some(PairingStage::Response) => "PAIR / WAIT RESPONSE",
                Some(PairingStage::Confirm) => "PAIR / CONFIRM",
                Some(PairingStage::Random) => "PAIR / RANDOM",
                Some(PairingStage::Encryption) => "PAIR / ENCRYPT",
                Some(PairingStage::Keys) => "PAIR / KEYS",
                Some(PairingStage::Resume) => "RESUMING ENCRYPTION",
                None => "DISCOVERING MIDI",
            },
            Some(Link::Ready) if encryption.active => "READY  /  ENCRYPTED",
            Some(Link::Ready) => "READY  /  OPEN",
            _ => "SCANNING",
        };
        let color = match self.previous {
            Some(Link::StopFailed) => Rgb565::RED,
            Some(Link::Ready) => Rgb565::GREEN,
            _ => Rgb565::CYAN,
        };
        line(lcd, 66, status, color);
        let mut text = String::<48>::new();
        if let Some(key) = central.passkey() {
            let _ = write!(text, "PASSKEY {key:06}");
            line(lcd, 86, &text, Rgb565::YELLOW);
            text.clear();
        } else if matches!(self.previous, Some(Link::Connected | Link::Ready)) {
            let support = match encryption.supported {
                Some(true) => "ENC SUPPORT: YES",
                Some(false) => "ENC SUPPORT: NO",
                None => "ENC SUPPORT: UNKNOWN",
            };
            line(lcd, 86, support, Rgb565::WHITE);
        } else if let Some(code) = self.code {
            let _ = write!(text, "{} 0x{code:02X}", self.reason);
            line(lcd, 86, &text, Rgb565::YELLOW);
            text.clear();
        } else {
            line(lcd, 86, self.reason, Rgb565::YELLOW);
        }
        let _ = write!(text, "ADV {}  TRY {}", self.reports, self.attempts);
        line(lcd, 118, &text, Rgb565::WHITE);
        text.clear();
        let _ = write!(text, "RX {}  OVF {}", self.messages, self.overruns);
        line(lcd, 140, &text, Rgb565::WHITE);
        text.clear();
        if let Some([_, a, b, c]) = self.last {
            let _ = write!(text, "MIDI   {a:02X} {b:02X} {c:02X}");
        } else {
            let _ = text.write_str("MIDI   -- -- --");
        }
        line(lcd, 162, &text, Rgb565::GREEN);
        if let Some((count, _)) = aes {
            text.clear();
            let _ = write!(text, "AES HW {count}");
            line(lcd, 184, &text, Rgb565::WHITE);
        } else {
            line(lcd, 184, "NO AES", Rgb565::RED);
        }
    }
}

fn line(lcd: &mut MipidsiDisplay, y: i32, text: &str, color: Rgb565) {
    let style = MonoTextStyleBuilder::new()
        .font(&FONT_9X18_BOLD)
        .text_color(color)
        .background_color(Rgb565::BLACK)
        .build();
    let mut row = String::<48>::new();
    let _ = write!(row, "{text:<24.24}");
    let _ = Text::with_baseline(&row, Point::new(12, y), style, Baseline::Top).draw(lcd);
}

fn run(mut board: Board) -> ! {
    let mut lcd = board
        .display
        .init_mipidsi(SpiClock::Div1, &mut board.timers)
        .expect("LCD");
    lcd.clear(Rgb565::BLACK).expect("clear LCD");
    line(&mut lcd, 10, "FM-1  /  BLE MIDI", Rgb565::MAGENTA);
    line(&mut lcd, 30, "DJControl Mix Ultra", Rgb565::WHITE);
    line(&mut lcd, 66, "STARTING RADIO", Rgb565::CYAN);
    line(&mut lcd, 210, "HOLD PLAY 2s TO EXIT", Rgb565::CYAN);
    let pairing = if cfg!(feature = "proactive-pairing") {
        Pairing::Proactive
    } else if cfg!(feature = "pairing") {
        Pairing::OnRequest
    } else {
        Pairing::Disabled
    };
    let mut radio = board.radio.bluetooth().start_midi_central(pairing);
    if let Err(error) = &radio {
        let message = match error {
            StartError::SupplySetup(fm1::power::Error::Busy) => "P33 BUSY",
            StartError::SupplySetup(fm1::power::Error::Timeout) => "P33 TIMEOUT",
            StartError::Calibration => "CALIBRATION FAILED",
            StartError::InterruptInUse => "IRQ IN USE",
            StartError::Address => "ADDRESS ERROR",
            StartError::Cpu1Active => "CPU1 BUSY",
            StartError::StopFailed => "WL82 BUSY / RESET",
            _ => "RADIO UNAVAILABLE",
        };
        line(&mut lcd, 66, message, Rgb565::RED);
    }
    let mut monitor = Monitor::default();
    let mut pressed_since = None;
    let mut last_draw = 0;
    let mut last_tick = None;
    loop {
        let now = board.timers.ticks();
        if last_tick != Some(now) {
            last_tick = Some(now);
            if board.panel.button().is_pressed() {
                if now.wrapping_sub(*pressed_since.get_or_insert(now)) >= 200 {
                    enter_download_mode();
                }
            } else if let Some(start) = pressed_since.take()
                && now.wrapping_sub(start) >= 4
                && monitor.paused
            {
                monitor.paused = false;
                monitor.reason = "";
                monitor.code = None;
            }
        }
        if let Ok(central) = &mut radio {
            monitor.poll(central, now);
            if now.wrapping_sub(last_draw) >= 10 {
                last_draw = now;
                monitor.draw(&mut lcd, central);
            }
        }
    }
}

#[cfg(target_os = "none")]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    enter_download_mode()
}

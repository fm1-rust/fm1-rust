// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Scan through TrouBLE on the FM-1. Each round checks that the host can
//! stop an active scan, wait for the controller, and restart from idle.
#![cfg_attr(target_os = "none", no_std)]
#![cfg_attr(target_os = "none", no_main)]

mod reports;
#[cfg(target_os = "none")]
mod runtime;

use core::{
    cell::Cell,
    fmt::Write,
    pin::pin,
    task::{Context, Poll, Waker},
};
use embassy_time::{Duration, Timer};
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
    panel::Play,
    time::{Timers, ticks},
};
use fm1_bluetooth::{StartError, hci::Controller};
use heapless::String;
use reports::{Reports, Round};
use static_cell::StaticCell;
use trouble_host::prelude::{
    AddrKind, Address, DefaultPacketPool, HostResources, ScanConfig, Scanner,
};

entry!(run);

// Keep the host's connection and channel storage off the 8 KiB user stack.
type Resources = HostResources<DefaultPacketPool, 1, 1, 0, 0>;
static RESOURCES: StaticCell<Resources> = StaticCell::new();

fn run(mut board: Board) -> ! {
    let port = board.take_bluetooth();
    let mut lcd = board
        .display
        .init_mipidsi(SpiClock::Div1, &mut board.timers)
        .expect("LCD");
    lcd.clear(Rgb565::BLACK).expect("clear LCD");
    line(&mut lcd, 10, "FM-1  /  TrouBLE HOST", Rgb565::MAGENTA);
    line(&mut lcd, 30, "WL82  /  HCI SCAN", Rgb565::WHITE);
    line(&mut lcd, 62, "STARTING RADIO", Rgb565::CYAN);
    line(&mut lcd, 210, "HOLD PLAY 2s TO EXIT", Rgb565::CYAN);

    let mut exit = Exit::default();
    let controller = match port
        .ok_or(StartError::Unavailable)
        .and_then(Controller::start)
    {
        Ok(controller) => controller,
        Err(error) => {
            let message = match error {
                StartError::Calibration => "CALIBRATION FAILED",
                StartError::InterruptInUse => "IRQ IN USE",
                StartError::Address => "ADDRESS ERROR",
                StartError::Cpu1Active => "CPU1 BUSY",
                _ => "RADIO UNAVAILABLE",
            };
            exit.error(&mut board.panel, &mut lcd, message);
        }
    };

    let address = Address::random(controller.address());
    let stack = trouble_host::new(controller, RESOURCES.init_with(Resources::new))
        .set_random_address(address)
        .build();
    let mut runner = stack.runner();
    let mut central = stack.central();
    let mut scanner = Scanner::new(&mut central);
    let reports = Reports::default();
    let paused = Cell::new(false);
    let mut host = pin!(runner.run_with_handler(&reports));
    let mut scans = pin!(async {
        // The same 60 of every 64 radio slots used by the MIDI central.
        // One legacy LE scan slot lasts 625 microseconds.
        let config = ScanConfig {
            active: true,
            interval: Duration::from_millis(40),
            window: Duration::from_micros(37_500),
            ..ScanConfig::default()
        };
        loop {
            let Ok(session) = scanner.scan(&config).await else {
                return "SCAN FAILED";
            };
            reports.restart();
            paused.set(false);
            Timer::after_secs(3).await;
            session.stop().await;
            paused.set(true);
            let last = reports.0.borrow().counts();
            Timer::after_secs(1).await;
            if reports.0.borrow().counts() != last {
                return "REPORT WHILE PAUSED";
            }
        }
    });

    // Both futures are polled continuously on CPU0. Radio interrupts only
    // queue packets. No executor, task allocation, or wake interrupt is needed.
    let mut cx = Context::from_waker(Waker::noop());
    let mut drawn = None;
    loop {
        #[cfg(target_os = "none")]
        runtime::advance();
        if host.as_mut().poll(&mut cx).is_ready() {
            exit.error(&mut board.panel, &mut lcd, "HOST STOPPED");
        }
        if let Poll::Ready(message) = scans.as_mut().poll(&mut cx) {
            exit.error(&mut board.panel, &mut lcd, message);
        }
        let now = ticks();
        exit.poll(&mut board.panel, now);
        if drawn.is_none_or(|last| now.wrapping_sub(last) >= 10) {
            draw(&mut lcd, &reports.0.borrow(), paused.get());
            drawn = Some(now);
        }
    }
}

#[derive(Default)]
struct Exit {
    last_tick: Option<u32>,
    pressed_since: Option<u32>,
}

impl Exit {
    fn poll(&mut self, play: &mut Play, now: u32) {
        if self.last_tick == Some(now) {
            return;
        }
        self.last_tick = Some(now);
        if play.button().is_pressed() {
            if now.wrapping_sub(*self.pressed_since.get_or_insert(now)) >= 2 * Timers::TICK_HZ {
                enter_download_mode();
            }
        } else {
            self.pressed_since = None;
        }
    }

    fn error(&mut self, play: &mut Play, lcd: &mut MipidsiDisplay, message: &str) -> ! {
        line(lcd, 62, message, Rgb565::RED);
        loop {
            self.poll(play, ticks());
        }
    }
}

fn draw(lcd: &mut MipidsiDisplay, round: &Round, paused: bool) {
    let mut text = String::<48>::new();
    let (status, color) = if paused {
        ("PAUSED", Rgb565::YELLOW)
    } else if round.number == 0 {
        ("STARTING HOST", Rgb565::CYAN)
    } else {
        ("SCANNING", Rgb565::CYAN)
    };
    let _ = write!(text, "{status:<13} ROUND {}", round.number);
    line(lcd, 62, &text, color);
    text.clear();
    let _ = write!(
        text,
        "ADV {:<10}RSP {}",
        round.advertisements, round.responses
    );
    line(lcd, 84, &text, Rgb565::WHITE);
    if let Some(peer) = round.peer {
        let name = if peer.hercules {
            "DJControl Mix Ultra"
        } else {
            "BLE MIDI DEVICE"
        };
        line(lcd, 118, name, Rgb565::GREEN);
        let kind = if peer.address.kind == AddrKind::RANDOM {
            "RND"
        } else {
            "PUB"
        };
        text.clear();
        let _ = write!(text, "{}  {kind}", peer.address);
        line(lcd, 140, &text, Rgb565::WHITE);
        let service = if peer.midi {
            "MIDI UUID   YES"
        } else {
            "MIDI UUID   NOT SEEN"
        };
        line(lcd, 162, service, Rgb565::WHITE);
    } else {
        line(lcd, 118, "NO MIDI DEVICE SEEN", Rgb565::WHITE);
        line(lcd, 140, "", Rgb565::WHITE);
        line(lcd, 162, "", Rgb565::WHITE);
    }
}

fn line(lcd: &mut MipidsiDisplay, y: i32, text: &str, color: Rgb565) {
    let style = MonoTextStyleBuilder::new()
        .font(&FONT_9X18_BOLD)
        .text_color(color)
        .background_color(Rgb565::BLACK)
        .build();
    let mut row = String::<24>::new();
    let _ = write!(row, "{text:<24.24}");
    let _ = Text::with_baseline(&row, Point::new(12, y), style, Baseline::Top).draw(lcd);
}

#[cfg(target_os = "none")]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    enter_download_mode()
}

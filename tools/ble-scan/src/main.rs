// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Exercise TrouBLE's scanner, HCI data path, or BLE-MIDI input.
#![cfg_attr(target_os = "none", no_std)]
#![cfg_attr(target_os = "none", no_main)]

#[cfg(feature = "connect")]
mod connect;
#[cfg(feature = "encrypted")]
mod diagnostic;
#[cfg(feature = "midi")]
mod midi;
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
    time::{Timers, cycles, ticks},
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
type Host = trouble_host::Stack<'static, Controller<'static>, DefaultPacketPool>;
static RESOURCES: StaticCell<Resources> = StaticCell::new();
static STACK: StaticCell<Host> = StaticCell::new();

type Status = (&'static str, Rgb565);

// The same 60 of every 64 radio slots used by the MIDI central.
// One legacy LE scan slot lasts 625 microseconds.
fn scan_config(peers: &[Address]) -> ScanConfig<'_> {
    ScanConfig {
        active: true,
        interval: Duration::from_millis(40),
        window: Duration::from_micros(37_500),
        filter_accept_list: peers,
        ..ScanConfig::default()
    }
}

fn run(mut board: Board) -> ! {
    let mut lcd = board
        .display
        .init_mipidsi(SpiClock::Div1, &mut board.timers)
        .expect("LCD");
    lcd.clear(Rgb565::BLACK).expect("clear LCD");
    let title = if cfg!(feature = "encrypted") {
        "FM-1 / TrouBLE RETRY"
    } else {
        "FM-1 / TrouBLE HOST D3"
    };
    line(&mut lcd, 10, title, Rgb565::MAGENTA);
    let mode = if cfg!(feature = "encrypted") {
        "MIDI INPUT / PAIRING"
    } else if cfg!(feature = "midi") {
        "MIDI INPUT / OPEN LINK"
    } else if cfg!(feature = "connect") {
        "WL82  /  HCI CONNECT"
    } else {
        "WL82  /  HCI SCAN"
    };
    line(&mut lcd, 30, mode, Rgb565::WHITE);
    let hint = if cfg!(feature = "connect") {
        "PLAY RETRY  HOLD 2s EXIT"
    } else {
        "HOLD PLAY 2s TO EXIT"
    };
    line(&mut lcd, 210, hint, Rgb565::CYAN);

    // Holding PLAY at power-on provides an exit before any WL82 work.
    // Use the crystal counter here, independent of the tick interrupt.
    line(&mut lcd, 62, "01 CHECK PLAY", Rgb565::CYAN);
    let start = cycles();
    while board.panel.button().is_pressed() {
        if cycles().wrapping_sub(start) >= 2 * Timers::CRYSTAL_HZ {
            enter_download_mode();
        }
    }
    line(&mut lcd, 62, "02 START WL82", Rgb565::CYAN);
    let mut exit = Exit::default();
    let controller = match Controller::start(board.bluetooth) {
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

    #[cfg(feature = "encrypted")]
    static SETUP: StaticCell<Cell<Option<fm1_bluetooth::hci::SetupReport>>> = StaticCell::new();
    #[cfg(feature = "encrypted")]
    let setup = &*SETUP.init(Cell::new(None));
    #[cfg(feature = "encrypted")]
    let controller = {
        line(&mut lcd, 62, "03 PAIR POLICY", Rgb565::CYAN);
        // Match TrouBLE's own ATT request. Each packet pool buffer also
        // holds a four-byte L2CAP Basic header.
        const ATT_RX_MTU: u16 = 247;
        const _: () = assert!(
            <DefaultPacketPool as trouble_host::PacketPool>::MTU == ATT_RX_MTU as usize + 4
        );
        let Ok(controller) = controller.require_encryption_with_att_mtu(ATT_RX_MTU) else {
            exit.error(&mut board.panel, &mut lcd, "RADIO BUSY");
        };
        controller.with_setup_report(setup)
    };
    line(&mut lcd, 62, "04 BUILD HOST", Rgb565::CYAN);
    let address = Address::random(controller.address());
    let stack = STACK.init_with(|| {
        trouble_host::new(controller, RESOURCES.init_with(Resources::new))
            .set_random_address(address)
            .build()
    });
    let mut runner = stack.runner();
    let reports = Reports::default();
    let status = Cell::new(("STARTING HOST", Rgb565::CYAN));
    let mut host = pin!(runner.run_with_handler(&reports));
    #[cfg(feature = "connect")]
    let mut monitor = pin!(connect::monitor(
        stack,
        &reports,
        &status,
        #[cfg(feature = "encrypted")]
        setup,
    ));
    #[cfg(not(feature = "connect"))]
    let mut monitor = pin!(async {
        let mut central = stack.central();
        let mut scanner = Scanner::new(&mut central);
        let config = scan_config(&[]);
        loop {
            let Ok(session) = scanner.scan(&config).await else {
                return "SCAN FAILED";
            };
            reports.restart();
            status.set(("SCANNING", Rgb565::CYAN));
            Timer::after_secs(3).await;
            session.stop().await;
            status.set(("PAUSED", Rgb565::YELLOW));
            let last = reports.0.borrow().counts();
            Timer::after_secs(1).await;
            if reports.0.borrow().counts() != last {
                return "REPORT WHILE PAUSED";
            }
        }
    });

    // CPU0 polls both futures continuously. The controller handles link
    // procedures and optional pairing during radio interrupts.
    let mut cx = Context::from_waker(Waker::noop());
    let mut drawn = None;
    static ROWS: StaticCell<Rows> = StaticCell::new();
    let rows = ROWS.init_with(Rows::default);
    #[cfg(feature = "encrypted")]
    let mut encrypted = false;
    // Write the startup checkpoints directly. A queued row would still
    // say STARTING RADIO if the first host or scanner poll never returned.
    let mut first = true;
    let mut clock = (ticks(), cycles());
    loop {
        if first {
            line(&mut lcd, 62, "05 START CLOCK", Rgb565::CYAN);
        }
        #[cfg(target_os = "none")]
        runtime::advance();
        if first {
            line(&mut lcd, 62, "06 POLL HOST", Rgb565::CYAN);
        }
        if host.as_mut().poll(&mut cx).is_ready() {
            exit.error(&mut board.panel, &mut lcd, "HOST STOPPED");
        }
        if first {
            line(&mut lcd, 62, "07 START SCAN", Rgb565::CYAN);
        }
        if let Poll::Ready(message) = monitor.as_mut().poll(&mut cx) {
            exit.error(&mut board.panel, &mut lcd, message);
        }
        if first {
            line(&mut lcd, 62, "08 FIRST DRAW", Rgb565::CYAN);
            first = false;
        }
        let now = ticks();
        if now != clock.0 {
            clock = (now, cycles());
        } else if cycles().wrapping_sub(clock.1) >= Timers::CRYSTAL_HZ {
            exit.error(&mut board.panel, &mut lcd, "TIMER5 STALLED");
        }
        #[cfg(feature = "connect")]
        if exit.poll(&mut board.panel, now) {
            reports.0.borrow_mut().disconnect = true;
        }
        #[cfg(not(feature = "connect"))]
        exit.poll(&mut board.panel, now);
        // A full redraw can outlast the four HCI receive slots under
        // encrypted traffic. Snapshot once, then poll the host and MIDI
        // listener between rows without holding a borrow of the reports.
        if let Some((y, text, color)) = rows.0.pop_front() {
            line(&mut lcd, y, &text, color);
        } else if drawn.is_none_or(|last| now.wrapping_sub(last) >= 10) {
            #[cfg(feature = "encrypted")]
            {
                // The controller withholds Connection Complete until
                // encryption succeeds. Check the live connection rather
                // than the MTU, which stays visible after a disconnect.
                let connected = stack.connections().next().is_some();
                if encrypted != connected {
                    encrypted = connected;
                    let label = if encrypted {
                        "MIDI INPUT / ENCRYPTED"
                    } else {
                        mode
                    };
                    rows.push(30, label, Rgb565::WHITE);
                }
            }
            #[cfg(feature = "encrypted")]
            {
                let (label, color) = status.get();
                if let Some(report) = setup.get().filter(|r| {
                    color == Rgb565::RED
                        && (r.status != 0
                            || matches!(label, "MTU TIMEOUT" | "MTU FAILED" | "NO TX CREDIT"))
                }) {
                    diagnostic::draw(rows, report, label, &reports.0.borrow());
                    drawn = Some(now);
                    continue;
                }
            }
            draw(rows, &reports.0.borrow(), status.get());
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
    fn poll(&mut self, play: &mut Play, now: u32) -> bool {
        if self.last_tick == Some(now) {
            return false;
        }
        self.last_tick = Some(now);
        match self.sample(play.button().is_pressed(), now) {
            Press::Hold => enter_download_mode(),
            Press::Tap => true,
            Press::None => false,
        }
    }

    // Only emit a tap on release. Ignore contact bounce shorter than
    // four 100 Hz ticks, as in the BLE MIDI monitor.
    fn sample(&mut self, down: bool, now: u32) -> Press {
        if down {
            self.pressed_since.get_or_insert(now);
        }
        let Some(start) = self.pressed_since else {
            return Press::None;
        };
        let elapsed = now.wrapping_sub(start);
        if elapsed >= 2 * Timers::TICK_HZ {
            self.pressed_since = None;
            return Press::Hold;
        }
        if !down {
            self.pressed_since = None;
            if elapsed >= 4 {
                return Press::Tap;
            }
        }
        Press::None
    }

    fn error(&mut self, play: &mut Play, lcd: &mut MipidsiDisplay, message: &str) -> ! {
        #[cfg(feature = "encrypted")]
        line(lcd, 30, "MIDI INPUT / STOPPED", Rgb565::WHITE);
        line(lcd, 62, message, Rgb565::RED);
        // Even if TIMER5 stopped advancing, PLAY can still return to USB.
        let start = cycles();
        *self = Self::default();
        loop {
            self.poll(
                play,
                cycles().wrapping_sub(start) / (Timers::CRYSTAL_HZ / Timers::TICK_HZ),
            );
        }
    }
}

enum Press {
    None,
    Tap,
    Hold,
}

#[test]
fn play_retry_fires_only_on_release_of_a_short_press() {
    let mut button = Exit::default();
    assert!(matches!(button.sample(true, 10), Press::None));
    assert!(matches!(button.sample(false, 11), Press::None));
    assert!(matches!(button.sample(true, 20), Press::None));
    assert!(matches!(button.sample(false, 26), Press::Tap));
    assert!(matches!(button.sample(false, 27), Press::None));
    assert!(matches!(button.sample(true, u32::MAX), Press::None));
    assert!(matches!(button.sample(true, 198), Press::None));
    assert!(matches!(button.sample(true, 199), Press::Hold));
    assert!(matches!(button.sample(false, 200), Press::None));
}

// One optional link label, one status row, and five detail rows.
#[derive(Default)]
struct Rows(heapless::Deque<(i32, String<24>, Rgb565), 7>);

impl Rows {
    fn push(&mut self, y: i32, text: &str, color: Rgb565) {
        let mut row = String::new();
        let _ = write!(row, "{text:.24}");
        self.0.push_back((y, row, color)).expect("display rows");
    }
}

fn draw(rows: &mut Rows, round: &Round, (status, color): Status) {
    let mut text = String::<48>::new();
    let _ = write!(text, "{status:<13} ROUND {}", round.number);
    rows.push(62, &text, color);
    #[cfg(feature = "midi")]
    if round.mtu.is_some() {
        midi::draw(rows, round);
        return;
    }
    text.clear();
    let (adv, rsp) = round.counts();
    let _ = write!(text, "ADV {adv:<10}RSP {rsp}");
    rows.push(84, &text, Rgb565::WHITE);
    if let Some(peer) = round.peer {
        let name = if peer.hercules {
            "DJControl Mix Ultra"
        } else {
            "BLE MIDI DEVICE"
        };
        rows.push(118, name, Rgb565::GREEN);
        let kind = if peer.address.kind == AddrKind::RANDOM {
            "RND"
        } else {
            "PUB"
        };
        text.clear();
        let _ = write!(text, "{}  {kind}", peer.address);
        rows.push(140, &text, Rgb565::WHITE);
        let service = if peer.midi {
            "MIDI UUID   YES"
        } else {
            "MIDI UUID   NOT SEEN"
        };
        rows.push(162, service, Rgb565::WHITE);
    } else {
        let label = if cfg!(feature = "connect") && status == "SCANNING" {
            "WAITING FOR HERCULES"
        } else {
            "NO MIDI DEVICE SEEN"
        };
        rows.push(118, label, Rgb565::WHITE);
        rows.push(140, "", Rgb565::WHITE);
        rows.push(162, "", Rgb565::WHITE);
    }
    #[cfg(feature = "connect")]
    {
        text.clear();
        if let Some(mtu) = round.mtu {
            let _ = write!(text, "MTU {mtu:<5} TX DONE {}", round.completed);
        }
        rows.push(182, &text, Rgb565::WHITE);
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

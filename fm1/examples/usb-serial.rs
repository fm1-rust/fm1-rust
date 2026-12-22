//! Stream panel events to a USB serial terminal on a black FM-1.
//!
//! Connect a data cable directly to a computer. On macOS, use
//! `ls /dev/cu.usbmodem*` to find the port and `screen /dev/cu.usbmodem1234 115200`
//! with the actual path. PLAY turns green when the terminal asserts DTR.
//! Play a chord, turn an encoder, or type in the terminal. The one-second
//! report includes the raw MASTER reading, received bytes, and queue drops.
//! Hold PLAY for two seconds to return to download mode, even with no host.
#![cfg_attr(target_os = "none", no_std)]
#![cfg_attr(target_os = "none", no_main)]

use core::{
    cell::{Cell, RefCell},
    fmt::Write,
    pin::pin,
    task::{Context, Waker},
};
use embassy_futures::yield_now;
use embassy_usb::{
    Builder, Config, UsbVersion,
    class::cdc_acm::device::{self as cdc, CdcAcmClass},
};
use fm1::{
    Board, enter_download_mode, entry,
    panel::{Button, Controls, Event, Leds, PlayLedState, Scan, Switch},
    time::{Timers, cycles, ticks},
    usb_midi::embassy::Controller,
};
use heapless::{Deque, String};
// CDC control requests use embassy-sync's critical-section mutex. Link the
// CPU0 implementation that saves and restores the previous interrupt mask.
#[cfg(target_os = "none")]
use rticx_pi32v2 as _;

entry!(serial);

fn serial(board: Board) -> ! {
    if fm1::identity::chip_id() != Some(0x6f01) {
        enter_download_mode();
    }
    let port = board.take_usb().expect("USB0 available");
    // SAFETY: this bench image assumes the trusted black FM-1 loader and
    // the DMA bounds, ordering, and retirement required by into_embassy for
    // all traffic, including EP2 IN reads confined to its 68-byte area. The
    // chip ID alone cannot prove these properties. Only CPU0 runs. Its
    // foreground owns USB0 and the idle copy engine, with both IRQs masked.
    // The loader must quiesce both engines before reusing SRAM on reset.
    let mut controller = unsafe { port.into_embassy() };
    console(&mut controller, board.panel.into_controls());
    drop(controller);
    enter_download_mode();
}

#[derive(Default)]
struct Session {
    configured: Cell<bool>,
    suspended: Cell<bool>,
}

impl embassy_usb::Handler for &Session {
    fn enabled(&mut self, _: bool) {
        self.reset();
    }

    fn reset(&mut self) {
        self.configured.set(false);
        self.suspended.set(false);
    }

    fn configured(&mut self, configured: bool) {
        self.configured.set(configured);
    }

    fn suspended(&mut self, suspended: bool) {
        self.suspended.set(suspended);
    }
}

fn console(controller: &mut Controller, mut panel: Controls) {
    let mut config = Config::new(0x1209, 0x0001);
    config.manufacturer = Some("fm1-rust");
    config.product = Some("FM-1 Panel Log");
    config.bcd_usb = UsbVersion::Two;
    config.max_packet_size_0 = 64;
    let mut descriptors = [0; 128];
    let mut bos = [0; 32];
    let mut control_buf = [0; 64];
    let mut state = cdc::State::new();
    let session = Session::default();
    let mut handler = &session;
    let mut builder = Builder::new(
        controller.driver(),
        config,
        &mut descriptors,
        &mut bos,
        &mut [],
        &mut control_buf,
    );
    builder.handler(&mut handler);
    let class = CdcAcmClass::new(&mut builder, &mut state, cdc::Config::new());
    let (mut tx, mut rx, control, mut notify) = class.split_with_notifier();
    let mut usb = builder.build();
    let mut bus = pin!(usb.run());

    // A host can stop polling any one pipe indefinitely. Give the notification,
    // receive, and transmit pipes independent futures and a packet budget each.
    let mut lines = pin!(async {
        loop {
            notify.wait_connection().await;
            if notify.set_lines(true, true).await.is_ok() {
                control.control_changed().await;
            }
            yield_now().await;
        }
    });
    let received = Cell::new(0u32);
    let mut input = pin!(async {
        let mut bytes = [0; 64];
        loop {
            rx.wait_connection().await;
            if let Ok(count) = rx.read_packet(&mut bytes).await {
                received.set(
                    received
                        .get()
                        .saturating_add(u32::try_from(count).expect("one packet")),
                );
            }
            yield_now().await;
        }
    });
    let log = RefCell::new(Log::default());
    let mut output = pin!(async {
        loop {
            tx.wait_connection().await;
            let message = log.borrow_mut().queue.pop_front();
            if let Some(message) = message {
                let line = message.line();
                let _ = tx.write_packet(line.as_bytes()).await;
            }
            yield_now().await;
        }
    });

    let mut cx = Context::from_waker(Waker::noop());
    let mut leds = Leds::default();
    let mut last_column = cycles();
    let mut held_since = None;
    loop {
        let _ = bus.as_mut().poll(&mut cx);
        // Observe DTR changes before submitting another queued message.
        let open = session.configured.get() && !session.suspended.get() && control.dtr();
        log.borrow_mut().set_open(open);
        let _ = lines.as_mut().poll(&mut cx);
        let _ = input.as_mut().poll(&mut cx);
        let _ = output.as_mut().poll(&mut cx);

        // Never catch up by reading successive columns without settling time.
        let now = cycles();
        if now.wrapping_sub(last_column) < Timers::CRYSTAL_HZ / Controls::SCAN_HZ {
            continue;
        }
        last_column = now;
        let Some(scan) = panel.scan(&leds) else {
            continue;
        };
        if scan.is_down(Button::Play) {
            if now.wrapping_sub(*held_since.get_or_insert(now)) >= 2 * Timers::CRYSTAL_HZ {
                return;
            }
        } else {
            held_since = None;
        }
        log.borrow_mut()
            .update(&mut leds, scan, ticks(), received.get());
    }
}

#[derive(Default)]
struct Log {
    queue: Deque<Message, 32>,
    open: bool,
    last_report: u32,
    lost: u32,
}

impl Log {
    fn push(&mut self, message: Message) {
        if self.queue.push_back(message).is_err() {
            self.lost = self.lost.saturating_add(1);
        }
    }

    fn set_open(&mut self, open: bool) {
        if self.open != open {
            self.open = open;
            self.queue.clear();
            if open {
                self.push(Message::Welcome);
            }
        }
    }

    fn update(&mut self, leds: &mut Leds, scan: Scan, now: u32, received: u32) {
        for event in scan.events() {
            match event {
                Event::Pressed(key) => leds.set(key, true),
                Event::Released(key) => leds.set(key, false),
                Event::Turned { .. } => {}
                // Avoid filling the queue with ADC noise between detents.
                Event::MasterChanged(_) => continue,
            }
            if self.open {
                self.push(Message::Panel(event));
            }
        }
        leds.set_play(if self.open {
            PlayLedState::Green
        } else {
            PlayLedState::Red
        });
        if self.open && now.wrapping_sub(self.last_report) >= Timers::TICK_HZ {
            self.last_report = now;
            self.push(Message::Status {
                seconds: now / Timers::TICK_HZ,
                master: scan.master().map(|level| level.raw()),
                received,
                lost: self.lost,
            });
        }
    }
}

enum Message {
    Welcome,
    Panel(Event),
    Status {
        seconds: u32,
        master: Option<u16>,
        received: u32,
        lost: u32,
    },
}

impl Message {
    // Every line is a short bulk packet, so a terminal need never wait for
    // the next line or an extra zero-length packet to complete its read.
    fn line(self) -> String<63> {
        let mut line = String::new();
        match self {
            Self::Welcome => write!(line, "FM-1 Panel Log   Hold PLAY 2 s to exit\r\n"),
            Self::Panel(Event::Pressed(Switch::Piano(key))) => {
                write!(line, "Note {} on\r\n", key.midi_note())
            }
            Self::Panel(Event::Released(Switch::Piano(key))) => {
                write!(line, "Note {} off\r\n", key.midi_note())
            }
            Self::Panel(event) => write!(line, "{event:?}\r\n"),
            Self::Status {
                seconds,
                master,
                received,
                lost,
            } => write!(
                line,
                "{seconds}s master={master:?} rx={received} lost={lost}\r\n"
            ),
        }
        .expect("short CDC line");
        line
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stalled_terminal_cannot_fill_the_next_session() {
        let mut log = Log::default();
        let mut leds = Leds::default();
        log.set_open(true);
        for second in 0u32..=32 {
            let now = second.wrapping_mul(Timers::TICK_HZ);
            log.update(&mut leds, Scan::default(), now, 0);
        }
        assert_eq!(log.lost, 1);
        log.set_open(false);
        log.update(&mut leds, Scan::default(), 3201, 0);
        assert!(log.queue.is_empty());
        assert_eq!(leds.play(), PlayLedState::Red);
        log.set_open(true);
        log.update(&mut leds, Scan::default(), 3202, 0);
        assert_eq!(leds.play(), PlayLedState::Green);
        assert!(matches!(log.queue.pop_front(), Some(Message::Welcome)));
        assert!(log.queue.is_empty());
    }

    #[test]
    fn maximum_counters_fit_in_one_short_packet() {
        let line = Message::Status {
            seconds: u32::MAX / Timers::TICK_HZ,
            master: Some(1023),
            received: u32::MAX,
            lost: u32::MAX,
        }
        .line();
        assert!(line.ends_with("lost=4294967295\r\n"));
    }
}

#[cfg(target_os = "none")]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    loop {
        core::hint::spin_loop();
    }
}

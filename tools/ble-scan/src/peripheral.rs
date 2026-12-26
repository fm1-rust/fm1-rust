// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Standalone BLE-MIDI keyboard and input monitor.
#![cfg_attr(target_os = "none", no_std)]
#![cfg_attr(target_os = "none", no_main)]

#[cfg(target_os = "none")]
mod clock;
#[cfg(target_os = "none")]
mod runtime;
mod start_error;

use core::{
    cell::Cell,
    fmt::Write,
    future::poll_fn,
    pin::pin,
    task::{Context, Poll, Waker},
};
use embassy_futures::select::{Either, select};
use embassy_time::Timer;
use fm1::{
    Board,
    display::graphics::embedded_graphics::{
        mono_font::{MonoTextStyleBuilder, ascii::FONT_9X18_BOLD},
        pixelcolor::Rgb565,
        prelude::*,
        text::{Baseline, Text},
    },
    display::{SpiClock, graphics::MipidsiDisplay},
    enter_download_mode, entry,
    panel::{Button, Controls, Leds, PianoKey, PlayLedState},
    time::{Timers, cycles, ticks},
};
use fm1_bluetooth::{
    EventPacket,
    hci::Controller,
    midi::{
        Decoder, Encode, Encoder,
        peripheral::{ADV_DATA, MAX_VALUE, MidiIo, server},
    },
};
use heapless::String;
use static_cell::StaticCell;
use trouble_host::prelude::{
    Address, Advertisement, DefaultPacketPool, GattConnection, GattConnectionEvent, GattEvent,
    HostResources,
};

entry!(run);

type Resources = HostResources<DefaultPacketPool, 1, 1, 1, 0>;
type Host = trouble_host::Stack<'static, Controller<'static>, DefaultPacketPool>;
const NAME: &str = "FM-1 MIDI";
const SCAN_DATA: &[u8] = b"\x0a\x09FM-1 MIDI";

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Phase {
    #[default]
    Starting,
    Advertising,
    Connected,
    Ready,
    Failed(&'static str),
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct Report {
    phase: Phase,
    mtu: u16,
    tx: u32,
    rx: u32,
    bad: u32,
    last_tx: Option<EventPacket>,
    last_rx: Option<EventPacket>,
    lights: u32,
}

impl Report {
    fn received(&mut self, packet: EventPacket) {
        self.last_rx = Some(packet);
        self.rx = self.rx.saturating_add(1);
        let [_, status, note, velocity] = packet;
        match status >> 4 {
            8 | 9 => {
                if let Some(key) = PianoKey::from_midi_note(note) {
                    let bit = 1 << key.index();
                    if status >> 4 == 9 && velocity != 0 {
                        self.lights |= bit;
                    } else {
                        self.lights &= !bit;
                    }
                }
            }
            11 if matches!(note, 120 | 123) => self.lights = 0,
            _ => {}
        }
    }
}

#[derive(Default)]
struct Monitor {
    report: Cell<Report>,
    keys: Cell<u32>,
}

// A bit per physical key. Release notes before pressing new ones. Comparing
// the current and transmitted sets lets the next poll catch up after a busy
// link without losing a release to a full MIDI queue.
fn change(sent: u32, held: u32) -> Option<(u32, EventPacket)> {
    let release = sent & !held;
    let pressed = held & !sent;
    let (bits, cin, status, velocity) = if release != 0 {
        (release, 8, 0x80, 0)
    } else {
        (pressed, 9, 0x90, 100)
    };
    let index = u8::try_from(bits.trailing_zeros()).ok()?;
    let key = PianoKey::new(index)?;
    Some((
        sent ^ (1 << index),
        [cin, status, key.midi_note(), velocity],
    ))
}

async fn session(
    stack: &Host,
    conn: &GattConnection<'_, '_, DefaultPacketPool>,
    io: &MidiIo,
    meter: &Monitor,
) -> Result<(), &'static str> {
    let mut encoder = Encoder::new();
    let mut decoder = Decoder::new();
    let mut sent = 0;
    let mut state = Report::default();
    while conn.raw().is_connected() {
        let subscribed = io.should_notify(conn);
        state.phase = if subscribed {
            Phase::Ready
        } else {
            Phase::Connected
        };
        state.mtu = conn.raw().att_mtu();
        meter.report.set(state);
        if !subscribed {
            sent = 0;
        }

        // The foreground loop polls both futures on each pass. Leave the
        // button scanner live while waiting for a notification credit.
        let key = poll_fn(|_| {
            if subscribed && let Some(event) = change(sent, meter.keys.get()) {
                Poll::Ready(event)
            } else {
                Poll::Pending
            }
        });
        match select(conn.next(), key).await {
            Either::First(GattConnectionEvent::Disconnected { .. }) => break,
            Either::First(GattConnectionEvent::RequestConnectionParams(request)) => {
                let _ = request.reject(stack).await;
            }
            Either::First(GattConnectionEvent::Gatt { event }) => {
                let reply = match event {
                    GattEvent::Write(write) if write.handle() == io.handle => {
                        let valid = write.with_data(|offset, bytes| {
                            offset == 0
                                && decoder.decode(bytes, |event| state.received(event.packet))
                        });
                        if !valid {
                            state.bad = state.bad.saturating_add(1);
                        }
                        // Incoming MIDI is a stream. Leave the readable value
                        // empty and never echo input back to the host.
                        write.accept_unprocessed()
                    }
                    other => other.accept(),
                };
                reply.map_err(|_| "ATT ERROR")?.send().await;
            }
            Either::First(_) => {}
            Either::Second((next, message)) => {
                let mut value = [0; 8];
                let mut packet = encoder.begin(&mut value);
                if packet.add(message, ticks().wrapping_mul(10)) != Encode::Added {
                    return Err("ENCODE ERROR");
                }
                io.notify_raw(conn, packet.as_bytes(), false)
                    .await
                    .map_err(|_| "TX ERROR")?;
                sent = next;
                state.last_tx = Some(message);
                state.tx = state.tx.saturating_add(1);
            }
        }
    }
    Ok(())
}

async fn monitor(stack: &'static Host, meter: &Monitor) {
    let mut peripheral = stack.peripheral();
    loop {
        let result = async {
            let mut storage = [0; MAX_VALUE];
            let (server, io) = server::<DefaultPacketPool>(NAME, &mut storage)?;
            let advertisement = Advertisement::ConnectableScannableUndirected {
                adv_data: &ADV_DATA,
                scan_data: SCAN_DATA,
            };
            let advertiser = peripheral
                .advertise(&Default::default(), advertisement)
                .await
                .map_err(|_| "ADV ERROR")?;
            meter.report.set(Report {
                phase: Phase::Advertising,
                ..Report::default()
            });
            let connection = advertiser.accept().await.map_err(|_| "LINK ERROR")?;
            let conn = connection
                .with_attribute_server(&server)
                .map_err(|_| "GATT ERROR")?;
            session(stack, &conn, &io, meter).await
        }
        .await;
        if let Err(reason) = result {
            meter.report.set(Report {
                phase: Phase::Failed(reason),
                ..Report::default()
            });
            Timer::after_secs(1).await;
        }
    }
}

#[derive(Default)]
struct Keyboard {
    leds: Leds,
    pressed: Option<u32>,
    test_note: Option<u32>,
    column: u32,
}

impl Keyboard {
    // Start LCD transfers just after a column change, when we have the
    // largest time budget before the next scan.
    fn poll(&mut self, controls: &mut Controls, meter: &Monitor) -> bool {
        let now = cycles();
        if now.wrapping_sub(self.column) < Timers::CRYSTAL_HZ / Controls::SCAN_HZ {
            return false;
        }
        self.column = now;
        let Some(scan) = controls.scan(&self.leds) else {
            return true;
        };
        let time = ticks();
        if scan.is_down(Button::Play) {
            if time.wrapping_sub(*self.pressed.get_or_insert(time)) >= 2 * Timers::TICK_HZ {
                enter_download_mode();
            }
        } else if self.pressed.take().is_some() {
            self.test_note = Some(time);
        }
        let mut held = scan
            .held_keys()
            .fold(0u32, |keys, key| keys | 1 << key.index());
        if self
            .test_note
            .is_some_and(|start| time.wrapping_sub(start) < 18)
        {
            let c4 = PianoKey::from_midi_note(60).expect("middle C");
            held |= 1 << c4.index();
        } else {
            self.test_note = None;
        }
        meter.keys.set(held);
        let state = meter.report.get();
        self.leds.set_play(if state.phase == Phase::Ready {
            PlayLedState::Green
        } else {
            PlayLedState::Off
        });
        for key in PianoKey::all() {
            self.leds
                .set(key, (held | state.lights) & (1 << key.index()) != 0);
        }
        true
    }
}

fn run(mut board: Board) -> ! {
    static RESOURCES: StaticCell<Resources> = StaticCell::new();
    static STACK: StaticCell<Host> = StaticCell::new();
    let mut lcd = board
        .display
        .init_mipidsi(SpiClock::Div1, &mut board.timers)
        .expect("LCD");
    lcd.clear(Rgb565::BLACK).expect("clear");
    line(&mut lcd, 10, "FM-1 / BLE MIDI", Rgb565::MAGENTA);
    line(&mut lcd, 30, "PERIPHERAL / OPEN", Rgb565::YELLOW);
    line(&mut lcd, 62, "STARTING RADIO", Rgb565::CYAN);
    line(&mut lcd, 84, NAME, Rgb565::WHITE);
    line(&mut lcd, 210, "PLAY C4   HOLD 2s EXIT", Rgb565::WHITE);
    let start = cycles();
    while board.panel.button().is_pressed() {
        if cycles().wrapping_sub(start) >= 2 * Timers::CRYSTAL_HZ {
            enter_download_mode();
        }
    }
    let mut controls = board.panel.into_controls();
    let mut keyboard = Keyboard::default();
    let meter = Monitor::default();
    let controller = match Controller::start(board.radio.bluetooth()) {
        Ok(controller) => controller,
        Err(error) => {
            line(&mut lcd, 62, start_error::message(error), Rgb565::RED);
            loop {
                keyboard.poll(&mut controls, &meter);
            }
        }
    };
    let address = Address::random(controller.address());
    let stack = STACK.init_with(|| {
        trouble_host::new(controller, RESOURCES.init_with(Resources::new))
            .set_random_address(address)
            .build()
    });
    let mut runner = stack.runner();
    let mut host = pin!(runner.run());
    let mut app = pin!(monitor(stack, &meter));
    let mut cx = Context::from_waker(Waker::noop());
    let mut refresh = None;
    let mut snapshot = None;
    let mut rows = [Row::BLANK; 5];
    rows[0].set("STARTING RADIO", Rgb565::CYAN);
    loop {
        #[cfg(target_os = "none")]
        clock::advance();
        if keyboard.poll(&mut controls, &meter) {
            draw_one(&mut lcd, &mut rows);
        }
        if host.as_mut().poll(&mut cx).is_ready() || app.as_mut().poll(&mut cx).is_ready() {
            line(&mut lcd, 62, "HOST STOPPED", Rgb565::RED);
            loop {
                keyboard.poll(&mut controls, &meter);
            }
        }
        let now = ticks();
        if refresh.is_none_or(|last| now.wrapping_sub(last) >= 10) {
            refresh = Some(now);
            let state = meter.report.get();
            if snapshot != Some(state) {
                snapshot = Some(state);
                update(&mut rows, state);
            }
        }
    }
}

// The PLAY LED and piano LEDs share the eleven-column matrix. A blocking
// full-row LCD write would leave one arbitrary column lit for the transfer.
// Keep only the latest text and paint one changed cell per column scan.
#[derive(Clone, Copy)]
struct Row {
    chars: [u8; 24],
    color: Rgb565,
    dirty: u32,
}

impl Row {
    const BLANK: Self = Self {
        chars: [b' '; 24],
        color: Rgb565::WHITE,
        dirty: 0,
    };

    fn set(&mut self, text: &str, color: Rgb565) {
        let mut bytes = text.bytes();
        for (col, ch) in self.chars.iter_mut().enumerate() {
            let next = bytes.next().unwrap_or(b' ');
            if *ch != next || (self.color != color && next != b' ') {
                self.dirty |= 1 << col;
                *ch = next;
            }
        }
        self.color = color;
    }
}

fn draw_one(lcd: &mut MipidsiDisplay, rows: &mut [Row; 5]) {
    for (y, row) in [62, 118, 140, 162, 182].into_iter().zip(rows) {
        if row.dirty != 0 {
            let col = row.dirty.trailing_zeros();
            let ch = char::from(row.chars[col as usize]);
            let x = 12 + 9 * col as i32;
            paint(lcd, x, y, ch.encode_utf8(&mut [0; 4]), row.color);
            row.dirty &= row.dirty - 1;
            break;
        }
    }
}

fn update(rows: &mut [Row; 5], state: Report) {
    let (label, color) = match state.phase {
        Phase::Starting => ("STARTING RADIO", Rgb565::CYAN),
        Phase::Advertising => ("ADVERTISING", Rgb565::CYAN),
        Phase::Connected => ("CONNECTED", Rgb565::YELLOW),
        Phase::Ready => ("MIDI READY", Rgb565::GREEN),
        Phase::Failed(reason) => (reason, Rgb565::RED),
    };
    rows[0].set(label, color);
    let mut text = String::<32>::new();
    if state.mtu != 0 {
        let _ = write!(text, "MTU {:<5} BAD {}", state.mtu, state.bad);
    }
    rows[1].set(&text, Rgb565::WHITE);
    text.clear();
    let _ = write!(text, "TX {:<8} RX {}", state.tx, state.rx);
    rows[2].set(&text, Rgb565::WHITE);
    for (row, label, event, color) in [
        (3, "OUT", state.last_tx, Rgb565::GREEN),
        (4, "IN ", state.last_rx, Rgb565::CYAN),
    ] {
        text.clear();
        if let Some([_, status, a, b]) = event {
            let _ = write!(text, "{label}   {status:02X} {a:02X} {b:02X}");
        } else {
            let _ = write!(text, "{label}   -- -- --");
        }
        rows[row].set(&text, color);
    }
}

fn line(lcd: &mut MipidsiDisplay, y: i32, text: &str, color: Rgb565) {
    let mut row = String::<24>::new();
    let _ = write!(row, "{text:<24.24}");
    paint(lcd, 12, y, &row, color);
}

fn paint(lcd: &mut MipidsiDisplay, x: i32, y: i32, text: &str, color: Rgb565) {
    let style = MonoTextStyleBuilder::new()
        .font(&FONT_9X18_BOLD)
        .text_color(color)
        .background_color(Rgb565::BLACK)
        .build();
    let _ = Text::with_baseline(text, Point::new(x, y), style, Baseline::Top).draw(lcd);
}

#[cfg(target_os = "none")]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    enter_download_mode()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_midi_connection_sends_no_lcd_updates() {
        let mut rows = [Row::BLANK; 5];
        let ready = Report {
            phase: Phase::Ready,
            mtu: 185,
            ..Report::default()
        };
        update(&mut rows, ready);
        for row in &mut rows {
            row.dirty = 0;
        }
        update(&mut rows, ready);
        assert!(rows.iter().all(|row| row.dirty == 0));

        update(&mut rows, Report { tx: 1, ..ready });
        assert_eq!(rows.map(|row| row.dirty), [0, 0, 1 << 3, 0, 0]);
    }

    #[test]
    fn repaint_preserves_pending_changes_and_erases_old_text() {
        let mut row = Row::BLANK;
        row.set("RX0", Rgb565::CYAN);
        row.dirty = 0;
        row.set("RX1", Rgb565::CYAN);
        assert_eq!(row.dirty, 0b100);
        row.set("RX", Rgb565::GREEN);
        assert_eq!(row.dirty, 0b111);
        assert_eq!(&row.chars[..3], b"RX ");
        row.set("TX", Rgb565::GREEN);
        assert_eq!(row.dirty, 0b111);
    }

    #[test]
    fn scan_response_contains_the_complete_gap_name() {
        assert_eq!(usize::from(SCAN_DATA[0]), SCAN_DATA.len() - 1);
        assert_eq!(SCAN_DATA[1], 0x09);
        assert_eq!(&SCAN_DATA[2..], NAME.as_bytes());
    }

    #[test]
    fn release_notes_before_starting_a_new_chord() {
        let first = 1;
        let middle = 1 << 7;
        let last = 1 << 26;
        let held = middle | last;
        let (remaining, off) = change(first | middle, held).unwrap();
        assert_eq!(off, [8, 0x80, 53, 0]);
        let (sent, on) = change(remaining, held).unwrap();
        assert_eq!(on, [9, 0x90, 79, 100]);
        assert_eq!(change(sent, held), None);
        assert_eq!(change(sent, 0), Some((last, [8, 0x80, 60, 0])));
        assert_eq!(change(last, 0), Some((0, [8, 0x80, 79, 0])));
    }

    #[test]
    fn incoming_midi_drives_only_the_corresponding_key_lights() {
        let mut state = Report::default();
        state.received([9, 0x91, 60, 100]);
        state.received([9, 0x91, 79, 100]);
        state.received([9, 0x91, 80, 100]);
        assert_eq!(state.lights, (1 << 7) | (1 << 26));
        state.received([9, 0x91, 60, 0]);
        assert_eq!(state.lights, 1 << 26);
        state.received([8, 0x81, 79, 100]);
        assert_eq!(state.lights, 0);
        for cc in [120, 123] {
            state.received([9, 0x91, 53, 100]);
            state.received([11, 0xb1, cc, 0]);
            assert_eq!(state.lights, 0);
        }
        assert_eq!(state.rx, 9);
        assert_eq!(state.last_rx, Some([11, 0xb1, 123, 0]));
    }
}

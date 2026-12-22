//! Black FM-1 USB device check. Connect directly to a computer.
//!
//! PLAY turns green when configured. Record the stereo input at 44.1 kHz
//! and listen for a low tone on the left and its octave on the right.
//! Use a dedicated MIDI track. Each new session sends All Notes Off on
//! channel 1, then the keys send notes 53 through 79 at velocity 100.
//! The tones stay fixed so that a recording can reveal dropouts while you
//! play chords or run `fm1 log`. Press PLAY to return to download mode.
#![cfg_attr(target_os = "none", no_std)]
#![cfg_attr(target_os = "none", no_main)]

use core::{cell::Cell, fmt::Write, pin::pin};
use embassy_futures::{join::join, poll_once, select::select, yield_now};
use embassy_usb::{
    Builder, Config, Handler, UsbVersion,
    class::midi::device::{MidiClass, MidiClassConfig, Receiver, Sender},
    driver::Driver,
};
use fm1::{
    Board,
    audio::Block,
    enter_download_mode, entry,
    panel::{Button, Controls, Leds, PianoKey, PlayLedState},
    time::{Timers, cycles},
    usb_midi::{
        CaptureBuffer, EventPacket, MAX_EVENTS, PacketBuffer, UsbLog, embassy::Controller, stream,
    },
};
use heapless::{String, Vec};
use static_cell::ConstStaticCell;

entry!(instrument);

#[derive(Default)]
struct Session {
    configured: Cell<bool>,
    suspended: Cell<bool>,
    restart: Cell<bool>,
}

impl Session {
    fn active(&self) -> bool {
        self.configured.get() && !self.suspended.get()
    }
}

impl Handler for &Session {
    fn reset(&mut self) {
        self.configured(false);
    }

    fn enabled(&mut self, _: bool) {
        self.configured(false);
    }

    fn configured(&mut self, configured: bool) {
        self.configured.set(configured);
        self.suspended.set(false);
        self.restart.set(true);
    }

    fn suspended(&mut self, suspended: bool) {
        self.suspended.set(suspended);
        self.restart.set(true);
    }
}

fn bit(key: PianoKey) -> u32 {
    1 << key.index()
}

// Reconcile the latest full scan against notes the host has received.
// Release old notes first. If all 27 keys change together, the next
// transfer starts from exactly the subset that fit in this one.
fn changes(sent: u32, held: u32) -> (Vec<EventPacket, MAX_EVENTS>, u32) {
    let mut packet = Vec::new();
    let mut next = sent;
    for (mask, status, velocity) in [(sent & !held, 0x80, 0), (held & !sent, 0x90, 100)] {
        for key in PianoKey::all().filter(|&key| mask & bit(key) != 0) {
            let event = [status >> 4, status, key.midi_note(), velocity];
            if packet.push(event).is_err() {
                return (packet, next);
            }
            next ^= bit(key);
        }
    }
    (packet, next)
}

async fn keyboard<'d, D: Driver<'d>>(
    tx: &mut Sender<'d, D>,
    rx: &mut Receiver<'d, D>,
    held: &Cell<Option<u32>>,
) {
    let requested = Cell::new(false);
    let receive = async {
        let mut input = PacketBuffer::default();
        loop {
            if let Ok(n) = rx.read_packet(input.as_flattened_mut()).await
                && n.is_multiple_of(4)
                && UsbLog::requested(&input[..n / 4])
            {
                requested.set(true);
            }
            // Even sustained host traffic must leave time for audio and scans.
            yield_now().await;
        }
    };
    let send = async {
        let mut log = UsbLog::new();
        log.record("FM-1 stereo + MIDI ch 1").expect("short ASCII");

        // After a bus reset the final state of any in-flight chord is
        // unknown. Start with All Notes Off, then restore held keys.
        let mut sent = None;
        loop {
            let keys = held.get();
            let target = keys.unwrap_or_default();
            match sent {
                None => {
                    if tx.write_packet(&[0x0b, 0xb0, 123, 0]).await.is_ok() {
                        sent = Some(0);
                    }
                }
                Some(previous) if previous != target => {
                    let (events, next) = changes(previous, target);
                    sent = tx
                        .write_packet(events.as_flattened())
                        .await
                        .ok()
                        .map(|()| next);
                    if sent.is_some() {
                        let mut line = String::<8>::new();
                        write!(line, "Keys {}", next.count_ones()).expect("at most 27");
                        log.record(&line).expect("short ASCII");
                    }
                }
                Some(_) if keys.is_none() => return,
                Some(_) if requested.replace(false) => {
                    let _ = tx.write_packet(log.snapshot().as_flattened()).await;
                }
                Some(_) => {}
            }
            yield_now().await;
        }
    };
    // The sender finishes when PLAY requests silence and all keys are off.
    let _ = select(receive, send).await;
}

fn instrument(board: Board) -> ! {
    if fm1::identity::chip_id() != Some(0x6f01) {
        enter_download_mode();
    }
    let port = board.take_usb().expect("USB0 available");
    // SAFETY: this bench image assumes the trusted black FM-1 loader and
    // USB0 confinement to permanent guarded RX and EP1/EP2/EP4 TX areas.
    // CPU0 owns USB0 and the idle copy engine with both IRQs masked, and
    // assumes bounded, ordered copies retired at DONE. The loader must
    // quiesce both engines before reclaiming SRAM. The chip ID alone
    // cannot establish these guarantees.
    let mut controller = unsafe { port.into_embassy() };
    play(board, &mut controller);
    // Drop the USB tasks and endpoints before detaching the controller.
    drop(controller);
    enter_download_mode();
}

fn play(board: Board, controller: &mut Controller) {
    let mut config = Config::new(0x1209, 0x0001);
    config.bcd_usb = UsbVersion::Two;
    config.max_packet_size_0 = 64;
    config.manufacturer = Some("fm1-rust");
    config.product = Some("FM-1 USB Instrument");
    let session = Session::default();
    let mut handler = &session;
    let mut descriptors = [0; 256];
    let mut bos = [0; 32];
    let mut control = [0; 64];
    let mut builder = Builder::new(
        controller.driver(),
        config,
        &mut descriptors,
        &mut bos,
        &mut [],
        &mut control,
    );
    builder.handler(&mut handler);
    let midi = MidiClass::new(&mut builder, MidiClassConfig::default());
    let (tx, rx) = midi.split();
    let mut tx = tx.expect("MIDI IN jack");
    let mut rx = rx.expect("MIDI OUT jack");
    static FIFO: ConstStaticCell<CaptureBuffer> = ConstStaticCell::new(CaptureBuffer::new());
    let (mut capture, mut source) = stream::source(&mut builder, FIFO.take());
    let mut usb = builder.build();
    let mut services = pin!(join(usb.run(), source.run()));

    let mut audio = board
        .audio
        .into_stream_with_frames::<128>()
        .expect("DAC clock");
    let mut block: Block<128> = [[0; 2]; 128];
    let mut phase = 0u8;
    let mut controls = board.panel.into_controls();
    let mut leds = Leds::default();
    let mut last_scan = cycles();
    let held = Cell::new(Some(0));

    // Keep the USB and audio tasks alive across reconfiguration. Discard
    // pending MIDI transfers and log requests from the previous session.
    'session: loop {
        let mut midi = pin!(keyboard(&mut tx, &mut rx, &held));
        loop {
            let _ = audio.try_write_with(|| {
                // At 44,118 DAC frames/s, periods of 100 and 50 frames
                // give approximately 441 Hz left and 882 Hz right.
                for frame in &mut block {
                    let level = |high| if high { 262_144 } else { -262_144 };
                    *frame = [level(phase < 50), level(phase % 50 < 25)];
                    phase = phase.wrapping_add(1) % 100;
                }
                capture.write_q23(&block);
                &block
            });
            let _ = poll_once(services.as_mut());
            let now = cycles();
            if now.wrapping_sub(last_scan) >= Timers::CRYSTAL_HZ / Controls::SCAN_HZ {
                last_scan = now;
                if let Some(scan) = controls.scan(&leds) {
                    leds.set_play(if session.active() {
                        PlayLedState::Green
                    } else {
                        PlayLedState::Red
                    });
                    if scan.pressed(Button::Play) {
                        break;
                    }
                    let mut keys = 0;
                    for key in PianoKey::all() {
                        let down = scan.is_down(key);
                        leds.set(key, down);
                        if down {
                            keys |= bit(key);
                        }
                    }
                    held.set(Some(keys));
                }
            }
            if session.restart.replace(false) {
                continue 'session;
            }
            if session.active() {
                let _ = poll_once(midi.as_mut());
            }
        }
        // Best effort on exit. Allow 50 ms for note-offs. A stalled
        // host or timer cannot hold the board out of download mode.
        held.set(None);
        let start = cycles();
        for _ in 0..100_000 {
            if !session.active()
                || session.restart.get()
                || cycles().wrapping_sub(start) >= Timers::CRYSTAL_HZ / 20
                || poll_once(midi.as_mut()).is_ready()
            {
                break;
            }
            let _ = poll_once(services.as_mut());
        }
        return;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_keyboard_releases_precede_new_notes_across_packets() {
        let all = PianoKey::all().fold(0, |mask, key| mask | bit(key));
        let (on, first) = changes(0, all);
        assert_eq!(on.len(), MAX_EVENTS);
        assert_eq!(on[0], [0x09, 0x90, 53, 100]);
        let (rest, sent) = changes(first, all);
        assert_eq!(rest.last(), Some(&[0x09, 0x90, 79, 100]));
        assert_eq!(sent, all);

        // The host was busy while all the low keys were released and
        // the remaining keys pressed. Send only the current state.
        let high = all ^ first;
        let (off, released) = changes(first, high);
        assert_eq!(off.len(), MAX_EVENTS);
        assert!(off.iter().all(|event| event[1] == 0x80));
        assert_eq!(released, 0);
        assert_eq!(changes(released, high), (rest, high));
        assert!(changes(high, high).0.is_empty());
    }
}

#[cfg(target_os = "none")]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    loop {
        core::hint::spin_loop();
    }
}

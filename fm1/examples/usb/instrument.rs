//! Shared USB keyboard and stereo capture workload.

#![forbid(unsafe_code)]

use core::{cell::Cell, fmt::Write, pin::pin};
use embassy_futures::{join::join, poll_once, select::select, yield_now};
use embassy_usb::{
    Builder, Config, Handler, UsbVersion,
    class::midi::device::{MidiClass, MidiClassConfig, Receiver, Sender},
    driver::Driver,
};
use fm1::{
    audio::{Block, Refill, Stream},
    panel::{Button, Controls, Leds, MasterLevel, PianoKey, PlayLedState, Scan},
    time::{Timers, cycles},
    usb_midi::{
        CaptureBuffer, EventPacket, MAX_EVENTS, PacketBuffer, UsbLog, embassy::Controller, stream,
    },
};
use heapless::{String, Vec};

/// Totals for this visit, including any cable reconnects.
#[derive(Debug, Default)]
pub struct Stats {
    pub configured: Cell<u32>,
    pub sent: Cell<u32>,
    pub received: Cell<u32>,
    pub logs: Cell<u32>,
    pub frames: Cell<u32>,
    pub late: Cell<u32>,
}

fn count(total: &Cell<u32>) {
    total.set(total.get().saturating_add(1));
}

#[derive(Default)]
struct Session {
    connections: Cell<u32>,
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
        if configured {
            count(&self.connections);
        }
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

// Reflect incoming channel 1 notes on the panel without echoing them
// to the host. Ignore other cables, malformed data, and unrelated CCs.
fn incoming(keys: u32, event: EventPacket) -> u32 {
    match event {
        [0x0b, 0xb0, 120 | 123, 0..=127] => 0,
        [0x08, 0x80, note, 0..=127] | [0x09, 0x90, note, 0] => {
            PianoKey::from_midi_note(note).map_or(keys, |key| keys & !bit(key))
        }
        [0x09, 0x90, note, 1..=127] => {
            PianoKey::from_midi_note(note).map_or(keys, |key| keys | bit(key))
        }
        _ => keys,
    }
}

async fn keyboard<'d, D: Driver<'d>>(
    tx: &mut Sender<'d, D>,
    rx: &mut Receiver<'d, D>,
    held: &Cell<Option<u32>>,
    remote: &Cell<u32>,
    stats: &Stats,
    summary: Option<&str>,
) {
    let requested = Cell::new(false);
    let receive = async {
        let mut input = PacketBuffer::default();
        loop {
            if let Ok(n) = rx.read_packet(input.as_flattened_mut()).await
                && n.is_multiple_of(4)
            {
                let events = &input[..n / 4];
                if UsbLog::requested(events) {
                    requested.set(true);
                }
                for &event in events {
                    count(&stats.received);
                    remote.set(incoming(remote.get(), event));
                }
            }
            // Even sustained host traffic must leave time for audio and scans.
            yield_now().await;
        }
    };
    let send = async {
        let mut log = UsbLog::new();
        log.record(summary.unwrap_or("FM-1 stereo + MIDI ch 1"))
            .expect("short ASCII");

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
                        for _ in &events {
                            count(&stats.sent);
                        }
                        let mut line = String::<8>::new();
                        write!(line, "Keys {}", next.count_ones()).expect("at most 27");
                        log.record(&line).expect("short ASCII");
                    }
                }
                Some(_) if keys.is_none() => return,
                Some(_) if requested.replace(false) => {
                    if tx.write_packet(log.snapshot().as_flattened()).await.is_ok() {
                        count(&stats.logs);
                    }
                }
                Some(_) => {}
            }
            yield_now().await;
        }
    };
    // The sender finishes once the caller requests silence and all keys are off.
    let _ = select(receive, send).await;
}

/// The recording is a fixed reference. Only the local monitor follows MASTER.
/// Start every visit muted until the panel supplies a valid ADC sample.
#[derive(Default)]
pub(crate) struct Tones {
    phase: u8,
    peak: i32,
}

impl Tones {
    /// Render once, let USB copy the reference, then adjust the same block
    /// for the DAC. Even a stopped or full USB stream leaves MASTER working.
    #[allow(
        clippy::arithmetic_side_effects,
        reason = "The monitor peak stays between 0 and 2^18 inclusive."
    )]
    pub(crate) fn render(
        &mut self,
        block: &mut Block<128>,
        master: Option<MasterLevel>,
        capture: impl FnOnce(&Block<128>) -> usize,
    ) -> usize {
        // At 44,118 DAC frames/s, periods of 100 and 50 frames give
        // approximately 441 Hz left and 882 Hz right at 1/32 full scale.
        const PEAK: i32 = 1 << 18;
        for frame in &mut *block {
            let level = |high| if high { PEAK } else { -PEAK };
            *frame = [level(self.phase < 50), level(self.phase % 50 < 25)];
            self.phase = self.phase.wrapping_add(1) % 100;
        }
        let written = capture(block);

        // Reserve the bottom eight ADC codes for silence near the stop.
        // As in fm1-audio, round 0..=1023 to Q10 with exact unity at MAX.
        let raw = i32::from(master.unwrap_or(MasterLevel::MIN).raw());
        let gain = if raw < 8 { 0 } else { raw + (raw >> 9) };
        let target = gain * (PEAK >> 10);

        // Ramp across one 128-frame refill. Peaks are multiples of 256,
        // so the step is exact in either direction. Both square waves
        // have the same magnitude and retain their independent signs.
        let step = (target - self.peak) >> 7;
        for frame in block {
            self.peak += step;
            for sample in frame {
                *sample = if *sample < 0 { -self.peak } else { self.peak };
            }
        }
        written
    }
}

pub fn run(
    controller: &mut Controller,
    controls: &mut Controls,
    audio: &mut Stream<128>,
    fifo: &mut CaptureBuffer,
    summary: Option<&str>,
    mut stop: impl FnMut(Scan) -> bool,
) -> Stats {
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
    let (mut capture, mut source) = stream::source(&mut builder, fifo);
    let mut usb = builder.build();
    let mut services = pin!(join(usb.run(), source.run()));

    let stats = Stats::default();
    let mut block: Block<128> = [[0; 2]; 128];
    let mut tones = Tones::default();
    let mut master = None;

    let mut leds = Leds::default();
    let mut last_scan = cycles();
    let held = Cell::new(Some(0));

    // Keep the USB and audio tasks alive across reconfiguration. Discard
    // pending MIDI transfers and log requests from the previous session.
    'session: loop {
        let remote = Cell::new(0);
        let mut midi = pin!(keyboard(&mut tx, &mut rx, &held, &remote, &stats, summary));
        loop {
            let refill = audio.try_write_with(|| {
                let n = tones.render(&mut block, master, |frames| capture.write_q23(frames));
                stats.frames.set(
                    stats
                        .frames
                        .get()
                        .saturating_add(u32::try_from(n).expect("one block")),
                );
                leds.set(Button::Rec, n != 0);
                &block
            });
            if refill == Refill::Late {
                count(&stats.late);
            }
            let _ = poll_once(services.as_mut());
            let now = cycles();
            if now.wrapping_sub(last_scan) >= Timers::CRYSTAL_HZ / Controls::SCAN_HZ {
                last_scan = now;
                if let Some(scan) = controls.scan(&leds) {
                    master = scan.master();
                    leds.set_play(if session.active() {
                        PlayLedState::Green
                    } else {
                        PlayLedState::Red
                    });
                    if stop(scan) {
                        break;
                    }
                    let mut keys = 0;
                    for key in PianoKey::all() {
                        let down = scan.is_down(key);
                        leds.set(key, down || remote.get() & bit(key) != 0);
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
        break 'session;
    }
    stats.configured.set(session.connections.get());
    stats
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn master_changes_only_local_audio_even_when_usb_is_closed() {
        let mut tones = Tones::default();
        let mut block = [[0; 2]; 128];
        let mut phase = 0u8;
        for (master, start, end, accepted) in [
            (None, 0, 0, 128),
            (Some(MasterLevel::MAX), 2048, 262_144, 0),
            (Some(MasterLevel::MAX), 262_144, 262_144, 19),
            (Some(MasterLevel::MIN), 260_096, 0, 128),
            (Some(MasterLevel::MAX), 2048, 262_144, 128),
            (None, 260_096, 0, 0),
        ] {
            let mut recorded = [[0; 2]; 128];
            let n = tones.render(&mut block, master, |frames| {
                recorded.copy_from_slice(frames);
                accepted
            });
            assert_eq!(n, accepted);
            for [left, right] in recorded {
                assert_eq!(left, if phase < 50 { 262_144 } else { -262_144 });
                assert_eq!(right, if phase % 50 < 25 { 262_144 } else { -262_144 });
                phase = phase.wrapping_add(1) % 100;
            }
            assert_eq!(block[0].map(i32::abs), [start; 2]);
            assert_eq!(block[127].map(i32::abs), [end; 2]);
        }
    }

    #[test]
    fn channel_one_notes_drive_lamps_without_echo() {
        let low = incoming(0, [9, 0x90, 53, 100]);
        assert_eq!(low, 1);
        for event in [
            [9, 0x91, 53, 0],
            [0x19, 0x90, 53, 0],
            [9, 0x90, 80, 100],
            [9, 0x90, 54, 128],
        ] {
            assert_eq!(incoming(low, event), low);
        }
        assert_eq!(incoming(low, [8, 0x80, 53, 50]), 0);
        assert_eq!(incoming(low, [9, 0x90, 53, 0]), 0);
        assert_eq!(incoming(low, [11, 0xb0, 123, 0]), 0);
    }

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

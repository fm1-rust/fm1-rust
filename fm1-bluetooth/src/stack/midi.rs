// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! BLE-MIDI packet framing, running status, timestamps, and SysEx.

// Both roles expose the same BLE-MIDI service and characteristic.
// The UUID octets appear least significant first on the wire.
pub(super) static MIDI_SERVICE: [u8; 16] = [
    0x00, 0xc7, 0xc4, 0x4e, 0xe3, 0x6c, 0x51, 0xa7, 0x33, 0x4b, 0xe8, 0xed, 0x5a, 0x0e, 0xb8, 0x03,
];
pub(super) static MIDI_IO: [u8; 16] = [
    0xf3, 0x6b, 0x10, 0x9d, 0x66, 0xf2, 0xa9, 0xa1, 0x12, 0x41, 0x68, 0x38, 0xdb, 0xe5, 0x72, 0x77,
];

/// Only an unfinished System Exclusive message spans outgoing packets.
#[derive(Clone, Copy)]
pub(super) struct Encoder {
    sysex: bool,
}

impl Encoder {
    pub(super) const fn new() -> Self {
        Self { sysex: false }
    }

    /// Each packet starts with a fresh timestamp and running status.
    /// Borrow its buffer only while assembling the packet.
    pub(super) fn begin<'a>(&'a mut self, buf: &'a mut [u8]) -> Packet<'a> {
        Packet {
            buf,
            len: 0,
            hi: 0,
            lo: None,
            running: 0,
            sysex: &mut self.sysex,
        }
    }
}

pub(super) struct Packet<'a> {
    buf: &'a mut [u8],
    len: usize,
    hi: u8,
    lo: Option<u8>,
    running: u8,
    sysex: &'a mut bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Encode {
    Added,
    Deferred,
    Invalid,
}

#[derive(PartialEq, Eq)]
enum Kind {
    Channel,
    Common,
    RealTime,
    SysEx,
}

// MIDI 1.0 channel messages have two data bytes except for Program Change
// and Channel Pressure. System Common has its own set of payload sizes.
fn data_len(status: u8) -> u8 {
    match status {
        0xc0..=0xdf | 0xf1 | 0xf3 => 1,
        0x80..=0xbf | 0xe0..=0xef | 0xf2 => 2,
        _ => 0,
    }
}

/// Check the USB-MIDI 1.0 Code Index Number against the unpadded bytes.
/// The input uses one to three bytes per event (USB-MIDI 1.0, table 4-1).
fn kind(cin: u8, bytes: &[u8], open: bool) -> Option<Kind> {
    let (&first, rest) = bytes.split_first()?;
    match cin {
        0xf if first >= 0xf8 => Some(Kind::RealTime),
        0xf if first == 0xf6 => Some(Kind::Common),
        8..=14 if first >> 4 == cin && rest.iter().all(|&b| b < 0x80) => Some(Kind::Channel),
        2 | 3 | 5 if first != 0xf7 => (matches!(first, 0xf1..=0xf3 | 0xf6)
            && usize::from(data_len(first)) == rest.len()
            && rest.iter().all(|&b| b < 0x80))
        .then_some(Kind::Common),
        4..=7 if first == 0xf0 || open => {
            // F0 may start a fragment and F7 may terminate the final one.
            // Every other byte of a SysEx fragment must be data.
            for (i, &b) in bytes.iter().enumerate() {
                match b {
                    0xf0 if i == 0 => (),
                    0xf7 if cin != 4 && bytes[i..].len() == 1 => (),
                    0x80.. => return None,
                    _ => (),
                }
            }
            Some(Kind::SysEx)
        }
        _ => None,
    }
}

impl Packet<'_> {
    pub(super) fn len(&self) -> usize {
        self.len
    }

    /// Append one USB-MIDI event with its sender time in milliseconds.
    /// A deferred event stays in the queue for the next BLE packet.
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "at most three timestamp and data pairs, committed only after the buffer size check"
    )]
    pub(super) fn add(&mut self, event: [u8; 4], time_ms: u32) -> Encode {
        const LENGTHS: [usize; 16] = [0, 0, 2, 3, 3, 1, 2, 3, 3, 3, 3, 3, 2, 2, 3, 1];
        let cin = event[0] & 15;
        let bytes = &event[1..][..LENGTHS[usize::from(cin)]];
        let Some(kind) = kind(cin, bytes, *self.sysex) else {
            return Encode::Invalid;
        };

        // BLE-MIDI 1.0 sections 7-9 split a 13-bit time into six header
        // bits and seven bits before each status. Running status suppresses
        // the repeated channel status byte but keeps its timestamp.
        let hi = ((time_ms >> 7) & 0x3f) as u8;
        let lo = (time_ms & 0x7f) as u8;
        let running = kind == Kind::Channel && self.running == bytes[0];
        let mut encoded = [0; 6]; // At most one timestamp per MIDI byte.
        let mut n = 0;
        let mut timed = false;
        for (i, &b) in bytes.iter().enumerate() {
            if b >= 0x80 {
                encoded[n] = 0x80 | lo;
                n += 1;
                timed = true;
            }
            if !(running && i == 0) {
                encoded[n] = b;
                n += 1;
            }
        }

        // The decoder infers one wrap when the low part decreases. A
        // larger jump, or a backward time, needs a fresh packet header.
        let fresh = self.len == 0;
        if timed && !fresh {
            let wrap = self.lo.is_some_and(|previous| lo < previous);
            if hi != (self.hi + u8::from(wrap)) & 0x3f {
                return Encode::Deferred;
            }
        }

        // Reserve the entire event before committing either bytes or state.
        let needed = usize::from(fresh) + n;
        let Some(out) = self.buf[self.len..].get_mut(..needed) else {
            return Encode::Deferred;
        };
        if fresh {
            out[0] = 0x80 | hi;
            self.hi = hi;
        }
        out[usize::from(fresh)..].copy_from_slice(&encoded[..n]);
        self.len += needed;
        if timed {
            self.hi = hi;
            self.lo = Some(lo);
        }

        match kind {
            Kind::RealTime => (),
            Kind::SysEx => {
                *self.sysex = bytes.last() != Some(&0xf7);
                self.running = 0;
            }
            Kind::Channel | Kind::Common => {
                *self.sysex = false;
                self.running = if kind == Kind::Channel { bytes[0] } else { 0 };
            }
        }
        Encode::Added
    }
}

/// Visit MIDI bytes with their reconstructed times in milliseconds. A
/// high bit announces a timestamp unless the previous byte was itself a
/// timestamp, in which case this byte is a MIDI status (BLE-MIDI 1.0).
fn visit(packet: &[u8], mut byte: impl FnMut(u8, u16)) -> Option<u16> {
    let (&header, bytes) = packet.split_first()?;
    if header & 0xc0 != 0x80 {
        return None;
    }
    let mut time = u16::from(header & 0x3f) << 7;
    let mut after_timestamp = false;
    for &b in bytes {
        if b >= 0x80 && !after_timestamp {
            // The low seven bits wrap every 128 ms. The complete clock
            // wraps every 8192 ms, so discard any carry out of bit 12.
            let lo = u16::from(b & 0x7f);
            if lo < time & 0x7f {
                time = time.wrapping_add(128);
            }
            time = (time & 0x1f80) | lo;
            after_timestamp = true;
        } else {
            byte(b, time);
            after_timestamp = false;
        }
    }
    Some(time)
}

pub(super) fn last_timestamp(packet: &[u8]) -> u16 {
    visit(packet, |_, _| {}).unwrap_or(0)
}

/// Assemble USB-MIDI events from BLE-MIDI data. System Real-Time can
/// interrupt any message, including a SysEx split across packets.
#[derive(Clone, Copy)]
pub(super) struct Decoder {
    running: u8,
    current: u8,
    data: [u8; 2],
    count: u8,
    sysex: bool,
    fragment: [u8; 3],
    used: u8,
}

impl Decoder {
    pub(super) const fn new() -> Self {
        Self {
            running: 0,
            current: 0,
            data: [0; 2],
            count: 0,
            sysex: false,
            fragment: [0; 3],
            used: 0,
        }
    }

    pub(super) fn decode(&mut self, packet: &[u8], mut sink: impl FnMut([u8; 4], u16)) -> bool {
        let result = visit(packet, |byte, time| {
            if let Some(event) = self.push(byte) {
                sink(event, time);
            }
        });
        if result.is_some() && !self.sysex {
            self.current = 0;
            self.count = 0;
        }
        result.is_some()
    }

    #[expect(
        clippy::arithmetic_side_effects,
        reason = "short messages finish after at most two data bytes"
    )]
    fn push(&mut self, byte: u8) -> Option<[u8; 4]> {
        if byte >= 0xf8 {
            return Some([15, byte, 0, 0]);
        }
        if self.sysex && (byte < 0x80 || byte == 0xf7) {
            return self.push_sysex(byte);
        }

        if byte >= 0x80 {
            // A new status discards any incomplete message. Only a
            // channel status can be reused by subsequent data bytes.
            self.sysex = false;
            self.used = 0;
            self.data = [0; 2];
            self.count = 0;
            self.running = if byte < 0xf0 { byte } else { 0 };
            self.current = self.running;
            match byte {
                0xf0 => {
                    self.sysex = true;
                    return self.push_sysex(byte);
                }
                0xf4 | 0xf5 | 0xf7 => return None,
                _ => self.current = byte,
            }
        } else {
            if self.current == 0 {
                if self.running == 0 {
                    return None;
                }
                self.current = self.running;
            }
            self.data[usize::from(self.count)] = byte;
            self.count += 1;
        }

        let status = self.current;
        if self.count != data_len(status) {
            return None;
        }
        let cin = match status {
            0x80..=0xef => status >> 4,
            0xf6 => 5,
            _ => 1 + self.count,
        };
        let event = [cin, status, self.data[0], self.data[1]];
        self.current = self.running;
        self.count = 0;
        self.data = [0; 2];
        Some(event)
    }

    #[expect(
        clippy::arithmetic_side_effects,
        reason = "a USB-MIDI SysEx fragment contains at most three bytes"
    )]
    fn push_sysex(&mut self, byte: u8) -> Option<[u8; 4]> {
        // USB-MIDI uses CIN 4 for full continuation groups. The final
        // group includes F7 and encodes its size in the low two bits.
        self.fragment[usize::from(self.used)] = byte;
        self.used += 1;
        let cin = if byte == 0xf7 {
            self.sysex = false;
            4 + self.used
        } else if self.used == 3 {
            4
        } else {
            return None;
        };
        let [a, b, c] = self.fragment;
        self.used = 0;
        self.fragment = [0; 3];
        Some([cin, a, b, c])
    }
}

#[cfg(test)]
mod tests {
    //! Selected BLE-MIDI vectors from [fm1-base], including packet boundaries.
    //!
    //! [fm1-base]: https://github.com/charlesvestal/fm1-base/blob/a62027dd80f663e1bec8e22662c8343872d76cb8/tests/bt/ble_midi_test.c

    mod zmidi;

    use super::*;

    type Event = ([u8; 4], u16);

    fn decode(packets: &[&[u8]], accepted: bool, expected: &[Event]) {
        let mut decoder = Decoder::new();
        let mut remaining = expected.iter();
        for packet in packets {
            let result = decoder.decode(packet, |event, time| {
                assert_eq!(remaining.next(), Some(&(event, time)));
            });
            assert_eq!(result, accepted, "{packet:02x?}");
        }
        assert_eq!(remaining.len(), 0);
    }

    fn encode<const N: usize>(
        enc: &mut Encoder,
        cap: usize,
        events: [Event; N],
        results: [Encode; N],
        expected: &[u8],
    ) {
        let mut bytes = [0xa5; 64];
        let mut packet = enc.begin(&mut bytes[..cap]);
        assert_eq!(packet.len(), 0);
        for ((event, time), result) in events.into_iter().zip(results) {
            assert_eq!(packet.add(event, time.into()), result);
        }
        assert_eq!(packet.len(), expected.len());
        assert_eq!(&bytes[..expected.len()], expected);
        assert!(bytes[expected.len()..].iter().all(|&b| b == 0xa5));
    }

    use Encode::{Added, Deferred, Invalid};

    #[test]
    fn real_time_preserves_running_status_within_a_packet() {
        let mut enc = Encoder::new();
        let wire = [
            0x87, 0xe8, 0x90, 60, 100, 0xe9, 62, 100, 0xe9, 0xf8, 0xea, 64, 100, 0xea, 0x80, 60, 0,
        ];
        let events = [
            ([9, 0x90, 60, 100], 1000),
            ([9, 0x90, 62, 100], 1001),
            ([15, 0xf8, 0, 0], 1001),
            ([9, 0x90, 64, 100], 1002),
            ([8, 0x80, 60, 0], 1002),
        ];
        encode(&mut enc, 20, events, [Added; 5], &wire);
        decode(&[&wire], true, &events);

        // A new packet needs its own status even when the channel is unchanged.
        let next = [0x87, 0xea, 0x80, 60, 0];
        encode(&mut enc, 20, [events[4]], [Added], &next);
    }

    #[test]
    fn running_status_reuses_time_until_the_next_timestamp() {
        let wire = [0x81, 0x85, 0x90, 60, 100, 62, 100, 0x87, 64, 0];
        let events = [
            ([9, 0x90, 60, 100], 133),
            ([9, 0x90, 62, 100], 133),
            ([9, 0x90, 64, 0], 135),
        ];
        decode(&[&wire], true, &events);
    }

    #[test]
    fn timestamp_wrap_advances_the_high_six_bits_modulo_64() {
        let wire = [
            0x85, 0xff, 0xb0, 7, 16, 0x81, 0xb0, 7, 17, 0x83, 0xf8, 0x82, 0xfa,
        ];
        // A decrease in the low seven bits advances the high part by one.
        let events = [
            ([11, 0xb0, 7, 16], 5 << 7 | 127),
            ([11, 0xb0, 7, 17], 6 << 7 | 1),
            ([15, 0xf8, 0, 0], 6 << 7 | 3),
            ([15, 0xfa, 0, 0], 7 << 7 | 2),
        ];
        decode(&[&wire], true, &events);
        assert_eq!(last_timestamp(&wire), 7 << 7 | 2);
        decode(
            &[&[0xbf, 0xff, 0x80, 1, 2, 0x81, 127, 0]],
            true,
            &[([8, 0x80, 1, 2], 8191), ([8, 0x80, 127, 0], 1)],
        );
    }

    #[test]
    fn encoder_defers_ambiguous_time_jumps_without_appending_bytes() {
        let events = [
            ([9, 0x90, 1, 1], 127),
            ([9, 0x90, 2, 1], 129),
            ([9, 0x90, 3, 1], 329),
            ([9, 0x90, 3, 1], 120),
        ];
        let wire = [0x80, 0xff, 0x90, 1, 1, 0x81, 2, 1];
        encode(
            &mut Encoder::new(),
            64,
            events,
            [Added, Added, Deferred, Deferred],
            &wire,
        );
    }

    #[test]
    fn sysex_retries_the_end_in_a_continuation_packet() {
        let mut enc = Encoder::new();
        let start = [0x80, 0x8a, 0xf0, 1, 2, 3, 4, 5];
        let end = [0x80, 6, 0x8b, 0xf7];
        let events = [
            ([4, 0xf0, 1, 2], 10),
            ([4, 3, 4, 5], 10),
            ([6, 6, 0xf7, 0], 11),
        ];
        encode(&mut enc, 8, events, [Added, Added, Deferred], &start);
        encode(&mut enc, 8, [events[2]], [Added], &end);
        assert!(!enc.sysex);
        decode(&[&start, &end], true, &events);
    }

    #[test]
    fn real_time_inside_fragmented_sysex_preserves_pending_bytes() {
        // The second packet starts with data, so its first group inherits
        // only the high timestamp bits from that packet's header.
        decode(
            &[
                &[0x80, 0x81, 0xf0, 1],
                &[0x80, 2, 3, 0x81, 0xf8, 4],
                &[0x80, 5, 0x82, 0xf7],
            ],
            true,
            &[
                ([4, 0xf0, 1, 2], 0),
                ([15, 0xf8, 0, 0], 1),
                ([4, 3, 4, 5], 0),
                ([5, 0xf7, 0, 0], 2),
            ],
        );
    }

    #[test]
    fn decoder_rejects_bad_headers_and_discards_incomplete_messages() {
        decode(&[&[], &[0x40, 0x80, 0xf8], &[0xc0, 0x80, 0xf8]], false, &[]);
        decode(
            &[
                &[0x80],
                &[0x80, 0x81, 0x90, 60],
                &[0x80, 0x81, 100],
                &[0x80, 0x81, 0xf7, 0x81, 0xf4, 5],
            ],
            true,
            &[],
        );
        let interrupted = [0x80, 0x81, 0xf0, 1, 0x82, 0x90, 60, 100];
        decode(&[&interrupted], true, &[([9, 0x90, 60, 100], 2)]);
    }

    #[test]
    fn encoder_drops_invalid_events_without_starting_a_packet() {
        let invalid = [
            [0, 0x90, 1, 1],
            [1, 0x90, 1, 1],
            [9, 0x80, 1, 1],
            [9, 0x90, 0x81, 1],
            [4, 1, 2, 3],
            [15, 0x40, 0, 0],
        ];
        encode(
            &mut Encoder::new(),
            64,
            invalid.map(|p| (p, 0)),
            [Invalid; 6],
            &[],
        );
    }
}

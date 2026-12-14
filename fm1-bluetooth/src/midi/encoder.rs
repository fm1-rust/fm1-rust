// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Append USB-MIDI events to a fixed-size characteristic value.

use super::EventPacket;

/// One outgoing stream. Only an unfinished System Exclusive message
/// spans packets. Start a fresh encoder on each connection.
#[derive(Clone, Copy, Debug, Default)]
pub struct Encoder {
    sysex: bool,
}

impl Encoder {
    /// Start with no open System Exclusive message.
    #[must_use]
    pub const fn new() -> Self {
        Self { sysex: false }
    }

    /// Borrow a transmit buffer for one packet. Each packet starts with
    /// fresh timestamp and running status state. Allow at least six bytes
    /// to fit any single event, including a complete short SysEx.
    pub fn begin<'a>(&'a mut self, buf: &'a mut [u8]) -> Packet<'a> {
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

/// A packet under construction. Only the bytes returned by
/// [`Packet::as_bytes`] belong to the characteristic value.
#[derive(Debug)]
pub struct Packet<'a> {
    buf: &'a mut [u8],
    len: usize,
    hi: u8,
    lo: Option<u8>,
    running: u8,
    sysex: &'a mut bool,
}

/// Result of attempting to append one event. Only [`Self::Added`]
/// changes the buffer or the stream state.
#[must_use]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encode {
    /// The entire event was appended.
    Added,
    /// Retry in a fresh packet. The time jump was unrepresentable or
    /// the buffer had insufficient space.
    Deferred,
    /// Invalid cable, CIN, message bytes, or SysEx continuation.
    Invalid,
}

// The foreground queue and the encoder must agree about valid events.
// Check the CIN against the unpadded bytes (USB-MIDI 1.0, table 4-1).
// The second result is the SysEx state *if* this event is committed.
fn validate(event: &EventPacket, open: bool) -> Option<(&[u8], bool)> {
    let [cin, a, b, c] = *event;
    let start = a == 0xf0 || (open && a < 0x80);
    let (len, next) = match cin {
        2 if matches!(a, 0xf1 | 0xf3) && b < 0x80 => (2, false),
        3 if a == 0xf2 && (b | c) < 0x80 => (3, false),
        4 if start && (b | c) < 0x80 => (3, true),
        5 if a == 0xf6 || (open && a == 0xf7) => (1, false),
        6 if start && b == 0xf7 => (2, false),
        7 if start && b < 0x80 && c == 0xf7 => (3, false),
        8..=14 if a >> 4 == cin && b < 0x80 => match cin {
            12 | 13 => (2, false),
            _ if c < 0x80 => (3, false),
            _ => return None,
        },
        15 if a >= 0xf8 => (1, open),
        _ => return None,
    };
    Some((&event[1..][..len], next))
}

#[cfg(feature = "fm1")]
pub(crate) fn sysex_after(event: EventPacket, open: bool) -> Option<bool> {
    validate(&event, open).map(|(_, next)| next)
}

impl Packet<'_> {
    /// Encoded prefix of the supplied buffer, empty until the first event.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        &self.buf[..self.len]
    }

    /// Append a single USB-MIDI event. The sender clock counts milliseconds
    /// and wraps modulo 8192. Retain a deferred event until the next packet.
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "at most three timestamp and data pairs, committed only after the buffer size check"
    )]
    pub fn add(&mut self, event: EventPacket, time_ms: u32) -> Encode {
        let Some((bytes, next)) = validate(&event, *self.sysex) else {
            return Encode::Invalid;
        };
        let channel = matches!(event[0], 8..=14);

        // BLE-MIDI 1.0 sections 7-9 split a 13-bit time into six header
        // bits and seven bits before each status. Running status suppresses
        // the repeated channel status byte but keeps its timestamp.
        let hi = ((time_ms >> 7) & 0x3f) as u8;
        let lo = (time_ms & 0x7f) as u8;
        let running = channel && self.running == bytes[0];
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

        // Always send a timestamp on a running-status event, including
        // when a System Common or Real-Time message intervened.
        *self.sysex = next;
        if channel {
            self.running = bytes[0];
        } else if matches!(event[0], 4..=7) && bytes[0] != 0xf6 {
            self.running = 0;
        }
        Encode::Added
    }
}

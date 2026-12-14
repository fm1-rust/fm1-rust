// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Reassemble MIDI messages from a stream of BLE characteristic values.

use super::{EventPacket, Received, data_len, visit};

/// One incoming stream. Only System Exclusive can cross a packet boundary.
#[derive(Clone, Copy, Debug, Default)]
pub struct Decoder {
    sysex: SysEx,
}

// Pending USB-MIDI fragment. A full three-byte group is emitted immediately.
// Open means the previous group was full and F7 has not arrived yet.
#[derive(Clone, Copy, Debug, Default)]
enum SysEx {
    #[default]
    Closed,
    Open,
    One(u8),
    Two(u8, u8),
}

impl SysEx {
    fn push(&mut self, byte: u8) -> Option<EventPacket> {
        // USB-MIDI 1.0 table 4-1. CIN 4 continues SysEx. CIN 5, 6, and 7
        // end it with one, two, or three bytes respectively, including F7.
        let (next, packet) = match (*self, byte) {
            (Self::Closed, _) => return None,
            (Self::Open, 0xf7) => (Self::Closed, Some([5, byte, 0, 0])),
            (Self::One(a), 0xf7) => (Self::Closed, Some([6, a, byte, 0])),
            (Self::Two(a, b), 0xf7) => (Self::Closed, Some([7, a, b, byte])),
            (Self::Open, _) => (Self::One(byte), None),
            (Self::One(a), _) => (Self::Two(a, byte), None),
            (Self::Two(a, b), _) => (Self::Open, Some([4, a, b, byte])),
        };
        *self = next;
        packet
    }
}

// A channel status can be reused within this packet. A System Common
// message needs its own status while leaving that channel status intact
// (BLE-MIDI 1.0, section 7, running status rules 3 and 4).
#[derive(Default)]
struct Short {
    running: Option<u8>,
    current: Option<u8>,
    first: Option<u8>,
}

impl Short {
    fn push(&mut self, byte: u8) -> Option<EventPacket> {
        if byte >= 0x80 {
            self.first = None;
            self.current = None;
            match byte {
                0x80..=0xef => self.running = Some(byte),
                0xf1..=0xf3 => self.current = Some(byte),
                0xf6 => return Some([5, byte, 0, 0]),
                _ => self.running = None,
            }
            return None;
        }

        let status = self.current.or(self.running)?;
        let (first, second) = match (data_len(status), self.first.take()) {
            (1, _) => (byte, 0),
            (2, Some(first)) => (first, byte),
            (2, None) => {
                self.first = Some(byte);
                return None;
            }
            _ => return None,
        };
        self.current = None;
        let cin = match status {
            0xf1 | 0xf3 => 2,
            0xf2 => 3,
            _ => status >> 4,
        };
        Some([cin, status, first, second])
    }
}

impl Decoder {
    /// Start a fresh stream. Create a new decoder on each connection.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            sysex: SysEx::Closed,
        }
    }

    /// Deliver complete USB-MIDI events in order. Returns false for a
    /// missing or invalid BLE header, leaving any open SysEx unchanged.
    /// Incomplete short messages and stray data bytes are discarded.
    pub fn decode(&mut self, value: &[u8], mut sink: impl FnMut(Received)) -> bool {
        // Read the final timestamp first so the caller can schedule the
        // first event relative to the last without buffering the packet.
        let Some(last_timestamp_ms) = visit(value, |_, _| {}) else {
            return false;
        };
        let mut short = Short::default();
        visit(value, |byte, timestamp_ms| {
            // Real-Time may interrupt a SysEx at any position (section 8).
            // A new non-real-time status abandons any unfinished message.
            let packet = match byte {
                0xf8.. => Some([15, byte, 0, 0]),
                0xf0 => {
                    short = Short::default();
                    self.sysex = SysEx::One(byte);
                    None
                }
                0xf7 => {
                    short = Short::default();
                    self.sysex.push(byte)
                }
                0x80.. => {
                    self.sysex = SysEx::Closed;
                    short.push(byte)
                }
                _ if matches!(self.sysex, SysEx::Closed) => short.push(byte),
                _ => self.sysex.push(byte),
            };
            if let Some(packet) = packet {
                sink(Received {
                    packet,
                    timestamp_ms,
                    last_timestamp_ms,
                });
            }
        });
        true
    }
}

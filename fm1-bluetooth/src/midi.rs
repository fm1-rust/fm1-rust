// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! BLE-MIDI packet framing, running status, timestamps, and SysEx.
//!
//! Encode and decode the value of the BLE-MIDI I/O characteristic.
//! Use one [`Encoder`] and [`Decoder`] per link. Both operate on borrowed
//! slices without a radio, an allocator, or a particular GATT implementation.
//!
//! ```
//! use fm1_bluetooth::midi::{Decoder, Encode, Encoder};
//!
//! let mut encoder = Encoder::new();
//! let mut value = [0; 20];
//! let mut packet = encoder.begin(&mut value);
//! let note = [9, 0x90, 60, 100];
//! assert_eq!(packet.add(note, 8191), Encode::Added);
//! assert_eq!(packet.add([9, 0x90, 64, 90], 8192), Encode::Added);
//!
//! let mut decoder = Decoder::new();
//! let mut count = 0;
//! assert!(decoder.decode(packet.as_bytes(), |event| {
//!     assert_eq!(event.last_timestamp_ms, 0);
//!     count += 1;
//! }));
//! assert_eq!(count, 2);
//! ```

mod decoder;
mod encoder;
#[cfg(feature = "trouble-peripheral")]
pub mod peripheral;
#[cfg(feature = "fm1")]
pub(crate) use encoder::sysex_after;
#[cfg(test)]
mod tests;
#[cfg(feature = "trouble")]
pub mod trouble;

pub use decoder::Decoder;
pub use encoder::{Encode, Encoder, Packet};

/// BLE-MIDI service UUID in wire order, least significant octet first.
pub const MIDI_SERVICE: [u8; 16] = 0x03b80e5a_ede8_4b33_a751_6ce34ec4c700_u128.to_le_bytes();

/// BLE-MIDI I/O characteristic UUID in wire order.
pub const MIDI_IO: [u8; 16] = 0x7772e5db_3868_4112_a1a9_f2669d106bf3_u128.to_le_bytes();

/// A four-byte USB-MIDI 1.0 event on cable zero. The first byte is the
/// Code Index Number (CIN), followed by up to three MIDI bytes and padding.
pub type EventPacket = [u8; 4];

/// An incoming MIDI message with the sender's 13-bit millisecond timestamps.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Received {
    /// A USB-MIDI event packet on cable zero.
    pub packet: EventPacket,
    /// Sender time of this event, modulo 8192 ms.
    pub timestamp_ms: u16,
    /// Sender time of the final timestamp in this BLE packet, modulo 8192 ms.
    pub last_timestamp_ms: u16,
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

#[cfg(test)]
fn last_timestamp(packet: &[u8]) -> u16 {
    visit(packet, |_, _| {}).unwrap_or(0)
}

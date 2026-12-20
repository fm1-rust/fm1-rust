// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Leo Kuroshita (@kurogedelic), Hügelton Instruments

//! M-UPGRADE carries an eight-bit message in seven-bit MIDI data bytes.
//! The header is 00 59, a command, and a little-endian 24-bit body length.
//! The body and its final checksum sum to 0xff modulo 256.

#![forbid(unsafe_code)]

use super::ID;

// The header and checksum add seven bytes. Each input byte crosses one
// seven-bit group boundary. Group zero starts just after F0. The low
// seven bits of the shifted byte join this group, the rest start the next.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "The largest message, including the reply fixture, is 527 bytes."
)]
const fn encode<const N: usize, const LEN: usize>(command: u8, body: &[u8; LEN]) -> [u8; N] {
    const {
        assert!(LEN <= 520);
        assert!(N == 2 + ((7 + LEN) * 8).div_ceil(7));
    }
    let len = body.len().to_le_bytes();
    let header = [0, 0x59, command, len[0], len[1], 0];
    let mut checksum = 0xffu8;
    let mut wire = [0; N];
    wire[0] = 0xf0;
    wire[N - 1] = 0xf7;

    let mut i = 0;
    while i < body.len() + 7 {
        let byte = if i < 6 {
            header[i]
        } else if i == body.len() + 6 {
            checksum
        } else {
            let data = body[i - 6];
            checksum = checksum.wrapping_sub(data);
            data
        };
        let bit = i * 8;
        let value = (byte as u16) << (bit % 7);
        wire[1 + bit / 7] |= value.to_le_bytes()[0] & 0x7f;
        wire[2 + bit / 7] = (value >> 7).to_le_bytes()[0];
        i += 1;
    }
    wire
}

// The Hub expects the full identity for either query. Leave the three
// JEDEC ID bytes zero because the probe has not necessarily run yet.
pub(super) const IDENTITY: [u8; 41] = {
    let mut body = [0; 27];
    body.split_at_mut(ID.len()).0.copy_from_slice(ID.as_bytes());
    encode(0x11, &body)
};

// Reverse the packing without buffering another complete frame. Each
// output consumes eight low bits, so at most 7 + 7 bits are live.
#[cfg(any(fm1, test))]
#[expect(clippy::arithmetic_side_effects, reason = "count stays within 0..=14")]
fn unpack(input: &[u8]) -> impl Iterator<Item = u8> {
    let mut groups = input.iter();
    let (mut bits, mut count) = (0u16, 0u8);
    core::iter::from_fn(move || {
        while count < 8 {
            bits |= u16::from(*groups.next()?) << count;
            count += 7;
        }
        let byte = bits.to_le_bytes()[0];
        bits >>= 8;
        count -= 8;
        Some(byte)
    })
}

#[cfg(any(fm1, test))]
pub(super) fn request(address: u32, length: u16) -> [u8; 20] {
    let [a, b, c, d] = address.to_le_bytes();
    let [lo, hi] = length.to_le_bytes();
    encode(0x30, &[0, a, b, c, d, lo, hi, 0])
}

#[cfg(any(fm1, test))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Reply {
    Identity,
    Data,
}

/// Consume the seven-bit payload from the SysEx assembler, excluding F0 and F7.
/// Only a matched, checksummed data reply makes the scratch bytes valid.
#[cfg(any(fm1, test))]
pub(super) fn decode(payload: &[u8], address: u32, dst: &mut [u8]) -> Option<Reply> {
    let mut bytes = unpack(payload);
    let mut header = [0; 6];
    for byte in &mut header {
        *byte = bytes.next()?;
    }
    let [0, 0x59, command, lo, hi, 0] = header else {
        return None;
    };
    let len = usize::from(u16::from_le_bytes([lo, hi]));
    if payload.len() != len.checked_add(7)?.checked_mul(8)?.div_ceil(7) {
        return None;
    }

    let mut sum = 0u8;
    let reply = match (command, len) {
        (0x11, 0) => Reply::Identity,
        (0x11, 1) if bytes.next()? == 1 => {
            sum = 1;
            Reply::Identity
        }
        (0x30, n) if n == dst.len().checked_add(8)? => {
            // The leading byte is opaque. The next seven echo the address
            // and size, so a late reply to an earlier read can be ignored.
            sum = bytes.next()?;
            let size = dst.len().to_le_bytes();
            for expected in address
                .to_le_bytes()
                .into_iter()
                .chain([size[0], size[1], 0])
            {
                if bytes.next()? != expected {
                    return None;
                }
                sum = sum.wrapping_add(expected);
            }
            for byte in dst {
                *byte = bytes.next()?;
                sum = sum.wrapping_add(*byte);
            }
            Reply::Data
        }
        _ => return None,
    };
    (bytes.next()? == !sum).then_some(reply)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ADDRESS: u32 = 0x1234_5678;

    #[test]
    fn both_identity_queries_can_interrupt_a_read() {
        for query in [super::super::QUERY, super::super::FULL] {
            let [0xf0, payload @ .., 0xf7] = query else {
                unreachable!()
            };
            assert_eq!(decode(payload, ADDRESS, &mut [0; 8]), Some(Reply::Identity));
        }
    }

    #[test]
    fn read_vectors_and_rejections() {
        assert_eq!(
            request(ADDRESS, 512),
            [
                0xf0, 0, 0x32, 0x41, 0x41, 0, 0, 0, 0, 0x78, 0x2c, 0x51, 0x11, 1, 0x40, 0, 0, 0x69,
                1, 0xf7,
            ]
        );
        let mut payload = [
            0, 0x32, 0x41, 0x59, 0, 0, 0, 0, 0x78, 0x2c, 0x51, 0x11, 0x31, 0, 0, 0, 0x12, 0, 0x7e,
            0x3f, 5,
        ];
        let mut data = [0; 3];
        assert_eq!(decode(&payload, ADDRESS, &mut data), Some(Reply::Data));
        assert_eq!(data, [0x12, 0x80, 0xff]);
        assert_eq!(decode(&payload, 0, &mut data), None);
        assert_eq!(decode(&payload, ADDRESS, &mut [0; 4]), None);
        for n in 0..payload.len() {
            assert_eq!(decode(&payload[..n], ADDRESS, &mut data), None);
        }
        for index in [0, 2, 3, 12, 16, 20] {
            payload[index] ^= 1;
            assert_eq!(decode(&payload, ADDRESS, &mut data), None);
            payload[index] ^= 1;
        }
    }

    #[test]
    fn full_size_read() {
        let mut body = [0; 520];
        body[..8].copy_from_slice(&[0, 0x78, 0x56, 0x34, 0x12, 0, 2, 0]);
        for (byte, value) in body[8..].iter_mut().zip((0..=255).cycle()) {
            *byte = value;
        }
        let frame = encode::<605, _>(0x30, &body);
        let mut dst = [0; 512];
        assert_eq!(decode(&frame[1..604], ADDRESS, &mut dst), Some(Reply::Data));
        assert_eq!(dst, body[8..]);
    }
}

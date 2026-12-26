// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Connection establishment and timing on the wire. The central encodes
//! CONNECT_IND and LL_CONNECTION_UPDATE_IND, and the peripheral decodes
//! them. Both roles can receive connection parameter requests.

use super::prim::{ble_aa_valid, valid_channel_map};
use crate::{Connection, ConnectionUpdate};

pub(crate) fn valid_timing(interval: u16, latency: u16, timeout: u16) -> bool {
    // The supervision timeout (10 ms units) must exceed two full gaps
    // between attended events. Each gap spans latency + 1 intervals of
    // 1.25 ms units, giving timeout * 10 > 2 * (latency + 1) * interval * 1.25.
    // Divide by 2.5 to compare in integer units (Core, Vol 6, Part B, 4.5.2).
    // The largest permitted product, 500 x 3200, fits in 32 bits.
    (6..=3200).contains(&interval)
        && (10..=3200).contains(&timeout)
        && latency <= 499
        && u32::from(timeout) * 4 > (u32::from(latency) + 1).saturating_mul(u32::from(interval))
}

// CONNECT_IND and LL_CONNECTION_UPDATE_IND use units of 1.25 ms. The
// offset may equal the interval, but the window must leave at least
// one unit and cannot exceed 10 ms (Core, Vol 6, Part B, 4.5.3, 5.1.1).
pub(super) fn valid_window(size: u8, offset: u16, interval: u16) -> bool {
    (1..=8).contains(&size) && u16::from(size) < interval && offset <= interval
}

// L2CAP Connection Parameter Update and LL_CONNECTION_PARAM_REQ start
// with the same four little-endian words (Core, Vol 3, Part A, 4.20
// and Vol 6, Part B, 2.4.2.16). The radio attends every event, so we
// only need the requested latency for validating the longest gap.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Parameters {
    pub(super) min: u16,
    pub(super) max: u16,
    pub(super) timeout: u16,
}

impl Parameters {
    pub(super) fn decode(payload: &[u8]) -> Option<Self> {
        let [min, max, latency, timeout] = words(payload.first_chunk()?);
        ((6..=max).contains(&min) && valid_timing(max, latency, timeout)).then_some(Self {
            min,
            max,
            timeout,
        })
    }
}

// The four timing words can start at an odd address in a radio packet.
fn words(bytes: &[u8; 8]) -> [u16; 4] {
    let [a, b, c, d, e, f, g, h] = *bytes;
    [[a, b], [c, d], [e, f], [g, h]].map(u16::from_le_bytes)
}

fn write_words(fields: [u16; 4]) -> [u8; 8] {
    let [[a, b], [c, d], [e, f], [g, h]] = fields.map(u16::to_le_bytes);
    [a, b, c, d, e, f, g, h]
}

/// A connection and the other device's identity, as seen by the local
/// role. Keep these fields while awaiting the radio's connection event.
pub(super) struct Initiation {
    pub(super) connection: Connection,
    pub(super) peer: [u8; 6],
    pub(super) peer_type: u8,
}

impl Initiation {
    // CONNECT_IND carries InitA, AdvA, and 22 octets of link parameters
    // (Core, Vol 6, Part B, 2.3.3.1). CRCInit occupies only three bytes.
    pub(super) fn encode(&self, own: &[u8; 6], random: u8) -> [u8; 36] {
        let c = &self.connection;
        let mut p = [0; 36];
        p[0] = 0x05 | (random << 6) | (self.peer_type << 7);
        p[1] = 34;
        p[2..8].copy_from_slice(own);
        p[8..14].copy_from_slice(&self.peer);
        p[14..18].copy_from_slice(&c.aa.to_le_bytes());
        p[18..21].copy_from_slice(&c.crc_init.to_le_bytes()[..3]);
        p[21] = c.win_size;
        p[22..30].copy_from_slice(&write_words([
            c.win_offset,
            c.interval,
            c.latency,
            c.timeout,
        ]));
        p[30..35].copy_from_slice(&c.chm);
        p[35] = c.hop | (c.sca << 5);
        p
    }

    pub(super) fn decode(pdu: &[u8], addr: &[u8; 6], random: u8) -> Option<Self> {
        let p = pdu.first_chunk::<36>()?;
        if p[0] & 0x0f != 5 || p[1] != 34 || p[0] >> 7 != random || p[8..14] != *addr {
            return None;
        }
        let [win_offset, interval, latency, timeout] = words(p[22..].first_chunk()?);
        let mut chm = *p[30..].first_chunk::<5>()?;
        chm[4] &= 0x1f;
        let connection = Connection {
            aa: u32::from_le_bytes(*p[14..].first_chunk()?),
            crc_init: u32::from_le_bytes([p[18], p[19], p[20], 0]),
            win_size: p[21],
            win_offset,
            interval,
            latency,
            timeout,
            chm,
            hop: p[35] & 0x1f,
            sca: p[35] >> 5,
        };
        if !valid_timing(interval, latency, timeout)
            || !valid_window(connection.win_size, win_offset, interval)
            || !(5..=16).contains(&connection.hop)
            || !valid_channel_map(&chm)
            || !ble_aa_valid(connection.aa)
        {
            return None;
        }
        Some(Self {
            connection,
            peer: *p[2..].first_chunk()?,
            peer_type: (p[0] >> 6) & 1,
        })
    }
}

// LL_CONNECTION_UPDATE_IND uses the same window and timing fields,
// followed by the event counter when they take effect (Core, Vol 6,
// Part B, 2.4.2.1). The caller checks the instant before the timing.
pub(super) fn encode_update(update: &ConnectionUpdate) -> [u8; 11] {
    let mut bytes = [0; 11];
    bytes[0] = update.win_size;
    bytes[1..9].copy_from_slice(&write_words([
        update.win_offset,
        update.interval,
        update.latency,
        update.timeout,
    ]));
    bytes[9..].copy_from_slice(&update.instant.to_le_bytes());
    bytes
}

pub(super) fn decode_update(bytes: &[u8; 11]) -> ConnectionUpdate {
    let &[win_size, ref timing @ .., lo, hi] = bytes;
    let [win_offset, interval, latency, timeout] = words(timing);
    ConnectionUpdate {
        win_size,
        win_offset,
        interval,
        latency,
        timeout,
        instant: u16::from_le_bytes([lo, hi]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_preserves_requested_latency_and_wrapping_instant() {
        let packet = [2, 0x05, 0x01, 0x34, 0x02, 3, 0, 0x80, 0x0c, 0xfe, 0xff];
        let update = decode_update(&packet);
        assert_eq!(update.win_size, 2);
        assert_eq!(update.win_offset, 0x105);
        assert_eq!(update.interval, 0x234);
        assert_eq!(update.latency, 3);
        assert_eq!(update.timeout, 3200);
        assert_eq!(update.instant, 0xfffe);
        assert_eq!(encode_update(&update), packet);
    }

    #[test]
    fn connect_indication_preserves_wire_order_and_address_types() {
        let conn = Connection {
            aa: 0x5065_4a6b,
            crc_init: 0x00cd_abef,
            win_size: 2,
            win_offset: 5,
            interval: 9,
            latency: 0,
            timeout: 200,
            chm: [0xff, 0xff, 0xff, 0xff, 0x1f],
            hop: 13,
            sca: 3,
        };
        let own = [1, 2, 3, 4, 5, 6];
        let peer = [7, 8, 9, 10, 11, 12];
        let mut attempt = Initiation {
            connection: conn,
            peer,
            peer_type: 0,
        };
        let pdu = attempt.encode(&own, 1);
        assert_eq!(
            pdu,
            [
                0x45, 34, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 0x6b, 0x4a, 0x65, 0x50, 0xef,
                0xab, 0xcd, 2, 5, 0, 9, 0, 0, 0, 200, 0, 0xff, 0xff, 0xff, 0xff, 0x1f, 0x6d,
            ]
        );
        let accepted = Initiation::decode(&pdu, &peer, 0).expect("addressed to this advertiser");
        assert_eq!((accepted.peer, accepted.peer_type), (own, 1));
        assert!(Initiation::decode(&pdu, &own, 0).is_none());
        assert!(Initiation::decode(&pdu, &peer, 1).is_none());
        attempt.peer_type = 1;
        assert_eq!(attempt.encode(&own, 0)[0], 0x85);
    }

    #[test]
    fn connection_fields_can_start_at_odd_offsets() {
        let mut bytes = [0; 37];
        let p = &mut bytes[1..];
        p[..8].copy_from_slice(&[0xc5, 34, 1, 2, 3, 4, 5, 6]);
        p[14..].copy_from_slice(&[
            0x6b, 0x4a, 0x65, 0x50, 0x12, 0x34, 0x56, 2, 1, 0, 24, 0, 0, 0, 100, 0, 3, 0, 0, 0,
            0xe0, 0x45,
        ]);
        for n in 0..36 {
            assert!(Initiation::decode(&p[..n], &[0; 6], 1).is_none());
        }
        let Initiation {
            connection: conn,
            peer,
            peer_type: kind,
        } = Initiation::decode(p, &[0; 6], 1).expect("valid CONNECT_IND");
        assert_eq!(peer, [1, 2, 3, 4, 5, 6]);
        assert_eq!(kind, 1);
        assert_eq!(conn.aa, 0x5065_4a6b);
        assert_eq!(conn.crc_init, 0x56_3412);
        assert_eq!(conn.interval, 24);
        assert_eq!(conn.chm, [3, 0, 0, 0, 0]);
        assert_eq!((conn.hop, conn.sca), (5, 2));
        p[30] = 1;
        assert!(Initiation::decode(p, &[0; 6], 1).is_none());
        p[30] = 3;
        p[14..18].copy_from_slice(&0x8e89_bed7u32.to_le_bytes());
        assert!(Initiation::decode(p, &[0; 6], 1).is_none());
    }

    #[test]
    fn transmit_window_limits_apply_to_both_procedures() {
        assert!(valid_window(5, 6, 6));
        assert!(valid_window(8, 0, 9));
        assert!(!valid_window(0, 1, 6));
        assert!(!valid_window(6, 0, 6));
        assert!(!valid_window(9, 0, 24));
        assert!(!valid_window(1, 7, 6));
    }

    #[test]
    fn supervision_timeout_must_exceed_twice_the_longest_gap() {
        // At 25 ms per interval, skipping one event gives a 50 ms gap.
        // A 100 ms timeout is exactly twice the gap. The next tick passes.
        let mut request = [6, 0, 20, 0, 1, 0, 10, 0];
        assert_eq!(Parameters::decode(&request), None);
        request[6] = 11;
        assert_eq!(
            Parameters::decode(&request),
            Some(Parameters {
                min: 6,
                max: 20,
                timeout: 11
            })
        );
        for len in 0..request.len() {
            assert_eq!(Parameters::decode(&request[..len]), None);
        }
    }

    #[test]
    fn interval_and_latency_limits_use_both_octets() {
        let request = [6, 0, 0x80, 0x0c, 0, 0, 0x80, 0x0c];
        assert_eq!(
            Parameters::decode(&request),
            Some(Parameters {
                min: 6,
                max: 3200,
                timeout: 3200
            })
        );
        assert_eq!(
            Parameters::decode(&[6, 0, 0x81, 0x0c, 0, 0, 0x80, 0x0c]),
            None
        );
        assert_eq!(Parameters::decode(&[6, 0, 6, 0, 0xf4, 1, 0x80, 0x0c]), None);
    }
}

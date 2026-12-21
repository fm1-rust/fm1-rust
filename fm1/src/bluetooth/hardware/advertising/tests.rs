// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0

use super::{Header, Request, decode};

const LOCAL: [u8; 6] = [1, 2, 3, 4, 5, 6];
const PEER: [u8; 6] = [0, 0, 0, 0, 0, 1];

fn advertisement() -> [u8; 39] {
    let mut adv = [0; 39];
    adv[2..8].copy_from_slice(&LOCAL);
    adv
}

fn payload() -> [u8; 36] {
    let mut bytes = [0; 36];
    bytes[..6].copy_from_slice(&PEER);
    bytes[6..12].copy_from_slice(&LOCAL);
    bytes
}

#[test]
fn local_header_and_address_are_required_for_a_match() {
    let adv = advertisement();
    assert_eq!(decode(&payload(), &adv[..7], 3, 12), None);
    assert_eq!(
        decode(&payload(), &adv[..8], 3, 12),
        Some((Request::Scan, Header::Register))
    );
}

#[test]
fn separate_header_takes_precedence_over_length_and_payload() {
    let adv = advertisement();
    let bytes = payload();
    for header in 0..=u8::MAX {
        for len in [0, 12, 34, 255] {
            let expected = match header & 0xf {
                3 => (Request::Scan, Header::Register),
                5 => (Request::Connect, Header::Register),
                _ if len == 34 => (Request::Connect, Header::Reconstructed(0x45)),
                _ => (Request::Scan, Header::Reconstructed(0x43)),
            };
            assert_eq!(decode(&bytes, &adv, header, len), Some(expected));
        }
    }
}

#[test]
fn fallback_uses_only_the_connection_fields_after_both_addresses() {
    let mut adv = advertisement();
    adv[0] = 0x40;
    for i in 12..36 {
        let mut bytes = payload();
        bytes[i] = 1;
        let scan = (Request::Scan, Header::Reconstructed(0xc3));
        let connect = (Request::Connect, Header::Reconstructed(0xc5));
        assert_eq!(decode(&bytes, &adv, 0, 12), Some(scan));
        assert_eq!(decode(&bytes, &adv, 0, 34), Some(connect));
        assert_eq!(
            decode(&bytes, &adv, 0, 0),
            Some(if i < 34 { connect } else { scan })
        );
    }
}

#[test]
fn inline_header_requires_matching_type_and_length() {
    let mut bytes = [0; 36];
    bytes[2..14].copy_from_slice(&payload()[..12]);
    for (header, len, kind) in [(0xc3, 12, Request::Scan), (0x45, 34, Request::Connect)] {
        bytes[..2].copy_from_slice(&[header, len]);
        assert_eq!(
            decode(&bytes, &advertisement(), 0, 0),
            Some((kind, Header::Inline))
        );
        bytes[1] = len + 1;
        assert_eq!(decode(&bytes, &advertisement(), 0, 0), None);
    }
}

#[test]
fn separate_header_wins_when_both_layouts_match() {
    let mut adv = advertisement();
    adv[2..8].fill(1);
    let mut bytes = [1; 36];
    bytes[..2].copy_from_slice(&[3, 12]);
    assert_eq!(
        decode(&bytes, &adv, 5, 34),
        Some((Request::Connect, Header::Register))
    );
}

#[test]
fn both_layouts_reject_zero_senders_and_wrong_destinations() {
    for offset in [0, 2] {
        let mut bytes = [0; 36];
        bytes[..2].copy_from_slice(&[5, 34]);
        bytes[offset..offset + 12].copy_from_slice(&payload()[..12]);
        bytes[offset + 11] ^= 1;
        assert_eq!(decode(&bytes, &advertisement(), 5, 34), None);
        bytes[offset + 11] ^= 1;
        bytes[offset..offset + 6].fill(0);
        assert_eq!(decode(&bytes, &advertisement(), 5, 34), None);
    }
}

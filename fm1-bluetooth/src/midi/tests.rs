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
        let result = decoder.decode(packet, |received| {
            let (event, time) = (received.packet, received.timestamp_ms);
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
    assert_eq!(packet.as_bytes().len(), 0);
    for ((event, time), result) in events.into_iter().zip(results) {
        assert_eq!(packet.add(event, time.into()), result);
    }
    assert_eq!(packet.as_bytes().len(), expected.len());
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
    encode(&mut enc, 8, [events[2]], [Invalid], &[]);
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

#[test]
fn system_common_keeps_the_channel_status_until_the_packet_ends() {
    // BLE-MIDI 1.0 section 7, rules 3 and 4. After a system message,
    // the first running-status event needs a new timestamp. The next
    // packet must supply its own channel status, even at the same time.
    let mut enc = Encoder::new();
    let events = [
        ([9, 0x92, 60, 100], 0),
        ([2, 0xf1, 7, 0], 1),
        ([9, 0x92, 64, 80], 2),
        ([5, 0xf6, 0, 0], 2),
        ([9, 0x92, 67, 1], 3),
    ];
    let wire = [
        0x80, 0x80, 0x92, 60, 100, 0x81, 0xf1, 7, 0x82, 64, 80, 0x82, 0xf6, 0x83, 67, 1,
    ];
    encode(&mut enc, 20, events, [Added; 5], &wire);
    decode(&[&wire, &[0x80, 0x83, 69, 90]], true, &events);
}

#[test]
fn timestamps_belong_to_the_packet_even_when_the_clock_wraps() {
    let mut decoder = Decoder::new();
    let mut events = alloc::vec::Vec::new();
    let wire = [0xbf, 0xff, 0xc1, 4, 0x80, 5, 0x81, 0xf8];
    assert!(decoder.decode(&wire, |event| events.push(event)));
    assert_eq!(events.len(), 3);
    assert_eq!(events[0].packet, [12, 0xc1, 4, 0]);
    assert_eq!(events[1].packet, [12, 0xc1, 5, 0]);
    assert_eq!(events[2].packet, [15, 0xf8, 0, 0]);
    assert!(events.iter().map(|e| e.timestamp_ms).eq([8191, 0, 1]));
    assert!(events.iter().all(|e| e.last_timestamp_ms == 1));
}

#[test]
fn all_channel_statuses_round_trip_with_realtime_and_running_status() {
    for status in 0x80..=0xef {
        let cin = status >> 4;
        let second = if matches!(cin, 12 | 13) { 0 } else { 127 };
        let events = [
            ([cin, status, 0, second], 127),
            ([15, 0xf8, 0, 0], 128),
            ([cin, status, 1, second], 129),
        ];
        let mut encoder = Encoder::new();
        let mut buf = [0; 16];
        let mut packet = encoder.begin(&mut buf);
        for (event, time) in events {
            assert_eq!(packet.add(event, time.into()), Added);
        }
        decode(&[packet.as_bytes()], true, &events);
    }
}

#[test]
fn invalid_sysex_does_not_advance_the_stream() {
    let mut encoder = Encoder::new();
    let start = ([4, 0xf0, 1, 2], 10);
    let end = ([5, 0xf7, 0, 0], 11);
    encode(&mut encoder, 5, [start], [Added], &[0x80, 0x8a, 0xf0, 1, 2]);
    let invalid = [
        [0x19, 0x90, 60, 80],
        [6, 3, 4, 0],
        [7, 3, 4, 5],
        [4, 3, 4, 0xf7],
    ];
    encode(
        &mut encoder,
        20,
        invalid.map(|e| (e, 11)),
        [Invalid; 4],
        &[],
    );
    encode(&mut encoder, 3, [end], [Added], &[0x80, 0x8b, 0xf7]);
}

#[test]
fn a_short_buffer_never_partially_commits_a_complete_sysex() {
    let mut encoder = Encoder::new();
    let event = ([7, 0xf0, 0x7d, 0xf7], 0);
    for capacity in 0..6 {
        encode(&mut encoder, capacity, [event], [Deferred], &[]);
    }
    encode(
        &mut encoder,
        6,
        [event],
        [Added],
        &[0x80, 0x80, 0xf0, 0x7d, 0x80, 0xf7],
    );
}

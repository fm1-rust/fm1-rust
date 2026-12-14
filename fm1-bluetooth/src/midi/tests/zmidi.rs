//! Pass each encoder's output through the other decoder. Legal encodings
//! differ in running status, repeated timestamps, and packet boundaries,
//! so compare the reconstructed messages and their 13-bit sender times.

use super::{Decoder, Encode, Encoder, last_timestamp};
use zmidi_ble::{PacketReader, PacketWriter, TimedUmp};

// USB-MIDI event on cable zero, MIDI 1.0 UMP on group zero, and absolute
// sender time in milliseconds. The clock tick interrupts running status
// just before both the 7-bit timestamp and the 13-bit clock roll over.
const EVENTS: [([u8; 4], u32, u16); 9] = [
    ([9, 0x92, 60, 100], 0x2092_3c64, 8190),
    ([9, 0x92, 64, 90], 0x2092_405a, 8190),
    ([15, 0xf8, 0, 0], 0x10f8_0000, 8191),
    ([9, 0x92, 67, 80], 0x2092_4350, 8192),
    ([12, 0xc2, 33, 0], 0x20c2_2100, 8193),
    ([11, 0xbf, 7, 127], 0x20bf_077f, 8194),
    ([14, 0xe0, 0, 64], 0x20e0_0040, 8195),
    ([3, 0xf2, 42, 1], 0x10f2_2a01, 8196),
    ([8, 0x82, 60, 48], 0x2082_3c30, 8500),
];

#[test]
fn zmidi_reads_fm1_packets() {
    let mut encoder = Encoder::new();
    let mut reader = PacketReader::default();
    let mut pending = EVENTS.iter().peekable();
    let mut expected = EVENTS.iter();
    let mut bytes = [0; 20];
    while pending.peek().is_some() {
        let mut packet = encoder.begin(&mut bytes);
        while let Some(&&(event, _, time)) = pending.peek() {
            let result = packet.add(event, time.into());
            if result == Encode::Deferred {
                break;
            }
            assert_eq!(result, Encode::Added);
            pending.next();
        }
        let len = packet.as_bytes().len();
        assert_ne!(len, 0);
        reader.read_words(&bytes[..len], |result| {
            let msg = result.expect("valid FM-1 packet");
            let &(_, word, time) = expected.next().expect("unexpected UMP");
            assert_eq!(msg.words, [word]);
            assert_eq!(msg.timestamp.millis(), time & 0x1fff);
        });
    }
    assert!(expected.next().is_none());
}

#[test]
fn fm1_reads_zmidi_packets() {
    let mut writer = PacketWriter::default();
    let mut decoder = Decoder::new();
    let mut pending = EVENTS
        .iter()
        .map(|(_, word, time)| TimedUmp {
            millis: u64::from(*time),
            words: core::slice::from_ref(word),
        })
        .peekable();
    let mut expected = EVENTS.iter();
    let mut bytes = [0; 20];
    while pending.peek().is_some() || writer.has_held() {
        let len = writer
            .write_packet(&mut pending, &mut bytes)
            .expect("encode UMP");
        assert_ne!(len, 0);
        let mut last = None;
        assert!(decoder.decode(&bytes[..len], |message| {
            let (event, timestamp) = (message.packet, message.timestamp_ms);
            let &(usb, _, time) = expected.next().expect("unexpected USB event");
            assert_eq!((event, timestamp), (usb, time & 0x1fff));
            last = Some(timestamp);
        }));
        assert_eq!(Some(last_timestamp(&bytes[..len])), last);
    }
    assert!(expected.next().is_none());
}

#[test]
fn zmidi_reassembles_one_sysex_from_two_fm1_packets() {
    // The first packet holds F0 and five payload bytes. F7 needs its own
    // timestamp, so it has to move to the next packet. The complete SysEx7
    // UMP contains the five data bytes without either delimiter.
    let mut encoder = Encoder::new();
    let mut reader = PacketReader::default();
    let mut bytes = [0; 8];
    let mut packet = encoder.begin(&mut bytes);
    assert_eq!(packet.add([4, 0xf0, 1, 2], 10), Encode::Added);
    assert_eq!(packet.add([4, 3, 4, 5], 10), Encode::Added);
    let end = [5, 0xf7, 0, 0];
    assert_eq!(packet.add(end, 11), Encode::Deferred);
    let len = packet.as_bytes().len();
    let mut messages = alloc::vec::Vec::new();
    let mut collect = |msg: Result<zmidi_ble::ReceivedWords<'_>, _>| {
        let msg = msg.expect("valid SysEx");
        messages.push((msg.words.to_vec(), msg.timestamp.millis()));
    };
    reader.read_words(&bytes[..len], &mut collect);
    assert!(reader.in_sysex());
    let mut packet = encoder.begin(&mut bytes);
    assert_eq!(packet.add(end, 11), Encode::Added);
    let len = packet.as_bytes().len();
    reader.read_words(&bytes[..len], collect);
    assert!(!reader.in_sysex());
    assert_eq!(messages, [(alloc::vec![0x3005_0102, 0x0304_0500], 11)]);
}

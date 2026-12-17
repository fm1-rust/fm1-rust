// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Drive the TrouBLE MIDI peripheral from a scripted central at the radio
//! boundary. Discover every attribute handle from the advertised service.

use super::super::{ready, tx};
use super::*;
use crate::midi::{
    Decoder, Encode, Encoder, MIDI_IO,
    peripheral::{ADV_DATA, MAX_VALUE, server},
};
use alloc::{vec, vec::Vec};
use trouble_host::prelude::{Advertisement, GattConnection, GattConnectionEvent, GattEvent, Role};

const NAME: &[u8] = b"\x0a\x09FM-1 MIDI";

// Random InitA and AdvA, a 15 ms connection interval, and a 2 s timeout.
const CONNECT: [u8; 36] = [
    0xc5, 34, 6, 5, 4, 3, 2, 0xca, 1, 2, 3, 4, 5, 0xc6, 0x6b, 0x4a, 0x65, 0x50, 0x56, 0x34, 0x12,
    2, 0, 0, 12, 0, 0, 0, 200, 0, 255, 255, 255, 255, 31, 7,
];

fn check_advertising(radio: &SimulatedRadio) {
    assert!(radio.advertising());
    let adv = radio.advertising_data().expect("ADV_IND");
    assert_eq!(&adv[..2], &[0x40, 27]);
    assert_eq!(&adv[2..8], &CONNECT[8..14]);
    assert_eq!(&adv[8..13], &[2, 1, 6, 17, 7]);
    assert_eq!(&adv[13..29], &MIDI_SERVICE);
    let scan = radio.scan_response_data().expect("SCAN_RSP");
    assert_eq!(&scan[..2], &[0x44, 17]);
    assert_eq!(&scan[2..8], &CONNECT[8..14]);
    assert_eq!(&scan[8..19], NAME);
}

fn subscribe(
    radio: &SimulatedRadio,
    conn: &GattConnection<'_, '_, DefaultPacketPool>,
    drive: &mut impl FnMut(),
) -> (u16, u16) {
    let mut request = |body: &[u8]| {
        radio.receive(&att(body));
        drive();
        let GattConnectionEvent::Gatt { event } = ready(conn.next()) else {
            unreachable!("expected GATT request");
        };
        ready(event.accept().expect("server processing").send());
        drive();
        let packet = tx(radio);
        let reply = packet.get(6..).expect("missing ATT reply");
        assert_eq!(packet, att(reply));
        reply.to_vec()
    };
    // Find By Type Value for the primary service, Read By Type for the
    // characteristic declaration, then Find Information for its CCCD.
    let mut find = vec![6, 1, 0, 255, 255, 0, 0x28];
    find.extend_from_slice(&MIDI_SERVICE);
    let [7, first, high, last, end] = request(&find)[..] else {
        unreachable!("MIDI service missing");
    };
    let declaration = request(&[8, first, high, last, end, 3, 0x28]);
    let [9, 21, _, _, props, lo, hi, ref uuid @ ..] = declaration[..] else {
        unreachable!("MIDI I/O declaration missing");
    };
    assert_eq!(uuid, &MIDI_IO);
    assert_eq!(props & 0x1e, 0x1e); // Read, Write Command, Write Request, Notify.
    let value = u16::from_le_bytes([lo, hi]);
    let [start, page] = value.checked_add(1).expect("descriptor").to_le_bytes();
    let [5, 1, a, b, 2, 0x29] = request(&[4, start, page, last, end])[..] else {
        unreachable!("MIDI I/O CCCD missing");
    };
    // A fresh MIDI value is empty, even with nonzero backing storage.
    // Its Read Response contains just the opcode.
    assert_eq!(request(&[0x0a, lo, hi]), [0x0b]);
    assert_eq!(request(&[0x12, a, b, 1, 0]), [0x13]);
    (value, u16::from_le_bytes([a, b]))
}

#[test]
fn advertise_discover_exchange_midi_and_resubscribe() {
    let radio = SimulatedRadio::new();
    let controller = Controller::simulated(&radio).expect("idle radio");
    let address = Address::random(controller.address());
    let mut resources = HostResources::<DefaultPacketPool, 1, 1, 1, 0>::new();
    let stack = trouble_host::new(controller, &mut resources)
        .set_random_address(address)
        .build();
    let mut peripheral = stack.peripheral();
    let mut runner = stack.runner();
    let wake = Arc::new(Notification::default());
    let run = pin!(runner.run());
    let mut drive = driver(run, &wake);
    let mut cx = Context::from_waker(Waker::noop());
    drive();

    let mut value = [0xaa; MAX_VALUE];
    for (mtu, op) in [(247, 0x52), (23, 0x12)] {
        let adv = Advertisement::ConnectableScannableUndirected {
            adv_data: &ADV_DATA,
            scan_data: NAME,
        };
        let advertiser = ready(peripheral.advertise(&Default::default(), adv)).expect("advertise");
        check_advertising(&radio);
        let mut accept = pin!(advertiser.accept());
        assert!(accept.as_mut().poll(&mut cx).is_pending());
        assert!(radio.accept_connection(&CONNECT));
        assert!(!radio.advertising());
        // The first packet may already contain an MTU request. On the
        // next link the peer skips negotiation and keeps the default MTU.
        if mtu == 247 {
            radio.receive(&att(&[2, mtu, 0]));
        } else {
            radio.receive(&[1, 0]);
        }
        radio.event_end(0, true, 15_000);
        assert!(wake.0.load(Ordering::Relaxed));
        drive();
        let Poll::Ready(Ok(link)) = accept.poll(&mut cx) else {
            unreachable!("missing peripheral connection");
        };
        assert_eq!(link.role(), Role::Peripheral);
        assert_eq!(link.peer_address(), Address::random([6, 5, 4, 3, 2, 0xca]));
        assert_eq!(link.params().conn_interval, Duration::from_millis(15));
        if mtu == 247 {
            drive(); // Flush the MTU response queued by the receive task.
            assert_eq!(tx(&radio), att(&[3, mtu, 0]));
        }
        assert_eq!(link.att_mtu(), u16::from(mtu));

        let (server, io) =
            server::<DefaultPacketPool>("FM-1 MIDI", &mut value).expect("MIDI table");
        let conn = link.with_attribute_server(&server).expect("GATT");
        assert!(
            !io.should_notify(&conn),
            "old subscription survived reconnect"
        );
        let (handle, cccd) = subscribe(&radio, &conn, &mut drive);
        assert_eq!(io.handle, handle);
        assert_eq!(io.cccd_handle, Some(cccd));
        assert!(io.should_notify(&conn));

        // An inbound CC can arrive as a command or a request. Only the
        // request gets a write response. Check the actual decoder output.
        let [lo, hi] = handle.to_le_bytes();
        radio.receive(&att(&[op, lo, hi, 0x80, 0x81, 0xb0, 7, 64]));
        assert!(wake.0.load(Ordering::Relaxed));
        drive();
        let GattConnectionEvent::Gatt {
            event: GattEvent::Write(write),
        } = ready(conn.next())
        else {
            unreachable!("expected MIDI write");
        };
        assert_eq!(write.handle(), handle);
        let mut events = Vec::new();
        write.with_data(|offset, bytes| {
            assert_eq!(offset, 0);
            assert!(Decoder::new().decode(bytes, |e| events.push((e.packet, e.timestamp_ms))));
        });
        assert_eq!(events, [([11, 0xb0, 7, 64], 1)]);
        ready(write.accept_unprocessed().expect("MIDI write").send());
        drive();
        if op == 0x12 {
            assert_eq!(tx(&radio), att(&[0x13]));
        }
        assert!(!radio.tx_pending());

        let mut encoder = Encoder::new();
        let mut buf = [0; 20];
        let mut packet = encoder.begin(&mut buf);
        assert_eq!(packet.add([9, 0x90, 60, 100], 8191), Encode::Added);
        ready(io.notify_raw(&conn, packet.as_bytes(), false)).expect("notify");
        drive();
        assert_eq!(tx(&radio), att(&[0x1b, lo, hi, 0xbf, 0xff, 0x90, 60, 100]));
        assert!(io.get(&server).expect("read MIDI value").is_empty());

        radio.receive(&[3, 2, 2, 0x13]);
        radio.event_end(1, true, 15_000);
        assert!(wake.0.load(Ordering::Relaxed));
        drive();
        assert!(matches!(
            ready(conn.next()),
            GattConnectionEvent::Disconnected { .. }
        ));
    }
}

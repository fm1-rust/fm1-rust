// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! A BLE-MIDI server scripted at the radio boundary, including the first
//! notification sent in the same connection event as the CCCD response.

use super::*;
use crate::midi::trouble::{SubscribeError, subscribe};
use alloc::{vec, vec::Vec};
use trouble_host::prelude::AttErrorCode;

// All our ATT PDUs fit in a single 27-byte LL payload. Include the LL
// header, L2CAP length, and ATT channel ID in both directions.
fn att(body: &[u8]) -> Vec<u8> {
    let len = u8::try_from(body.len()).expect("short ATT packet");
    let mut packet = vec![2, len.checked_add(4).expect("LL length"), len, 0, 4, 0];
    packet.extend_from_slice(body);
    packet
}

fn expect_request(radio: &SimulatedRadio, request: &[u8]) {
    let mut packet = [0; 257];
    let len = usize::from(radio.transmit(&mut packet));
    assert_eq!(&packet[..len], att(request));
    radio.tx_acked();
}

#[test]
fn discover_midi_and_receive_the_first_notification() {
    let radio = SimulatedRadio::new();
    let controller = Controller::simulated(&radio).expect("idle simulated radio");
    let address = Address::random(controller.address());
    let mut resources = HostResources::<DefaultPacketPool, 1, 1, 0, 0>::new();
    let stack = trouble_host::new(controller, &mut resources)
        .set_random_address(address)
        .build();
    let mut central = stack.central();
    let peer = Address::random(ADV[2..8].try_into().expect("advertiser address"));
    let config = connect_config(&peer);
    let mut runner = stack.runner();
    let wake = Arc::new(Notification::default());
    let run = pin!(runner.run());
    let mut drive = driver(run, &wake);
    let mut cx = Context::from_waker(Waker::noop());
    drive();

    // Vary the high byte of every handle on reconnect. No cached value
    // or descriptor handle should survive a previous attempt.
    for (hi, requires_auth) in [(1, true), (2, false), (3, false)] {
        let mut attempt = pin!(central.connect(&config));
        assert!(attempt.as_mut().poll(&mut cx).is_pending());
        radio.central_connected();
        radio.receive(&[1, 0]);
        radio.event_end(0, true, 11_250);
        drive();
        let Poll::Ready(Ok(conn)) = attempt.poll(&mut cx) else {
            unreachable!("direct connection failed");
        };

        let mut new = pin!(GattClient::<_, _, 2>::new(&stack, &conn));
        assert!(new.as_mut().poll(&mut cx).is_pending());
        drive();
        let mut version = [0; 257];
        assert_eq!(radio.transmit(&mut version), 8);
        assert_eq!(version[2], 0x0c);
        radio.tx_acked();
        expect_request(&radio, &[2, 247, 0]);
        radio.receive(&att(&[3, 247, 0]));
        drive();
        let Poll::Ready(Ok(client)) = new.poll(&mut cx) else {
            unreachable!("MTU exchange failed");
        };
        let mut task = pin!(client.task());
        let mut setup = pin!(subscribe(&client));
        let mut request = |body: &[u8], response: &[u8]| {
            assert!(setup.as_mut().poll(&mut cx).is_pending());
            drive();
            expect_request(&radio, body);
            radio.receive(&att(response));
            drive();
            assert!(task.as_mut().poll(&mut cx).is_pending());
        };

        // Find By Type Value uses the service UUID from the advertisement.
        // End discovery with Attribute Not Found on the following page.
        let service = |start, page| {
            let mut body = vec![6, start, page, 0xff, 0xff, 0, 0x28];
            body.extend_from_slice(&ADV[10..]);
            body
        };
        if hi == 3 {
            // Reject UUID lookup, then expose GAP and MIDI on pages of
            // different widths. Only the second service carries MIDI.
            request(&service(1, 0), &[1, 6, 1, 0, 6]);
            let groups = |lo, high| [0x10, lo, high, 0xff, 0xff, 0, 0x28];
            request(&groups(1, 0), &[0x11, 6, 1, 0, 0x2f, hi, 0, 0x18]);
            let mut page = vec![0x11, 20, 0x30, hi, 0x38, hi];
            page.extend_from_slice(&ADV[10..]);
            request(&groups(0x30, hi), &page);
            request(&groups(0x39, hi), &[1, 0x10, 0x39, hi, 0x0a]);
        } else {
            request(&service(1, 0), &[7, 0x30, hi, 0x38, hi]);
            request(&service(0x39, hi), &[1, 6, 0x39, hi, 0x0a]);
        }

        // Read By Type returns the 128-bit MIDI I/O characteristic. Insert
        // a User Description before its CCCD to catch handle + 1 shortcuts.
        let mut declaration = vec![9, 21, 0x32, hi, 0x16, 0x33, hi];
        declaration.extend_from_slice(&[
            0xf3, 0x6b, 0x10, 0x9d, 0x66, 0xf2, 0xa9, 0xa1, 0x12, 0x41, 0x68, 0x38, 0xdb, 0xe5,
            0x72, 0x77,
        ]);
        request(&[8, 0x30, hi, 0x38, hi, 3, 0x28], &declaration);
        request(&[8, 0x33, hi, 0x38, hi, 3, 0x28], &[1, 8, 0x33, hi, 0x0a]);
        request(
            &[4, 0x34, hi, 0x38, hi],
            &[5, 1, 0x34, hi, 1, 0x29, 0x35, hi, 2, 0x29],
        );

        assert!(setup.as_mut().poll(&mut cx).is_pending());
        drive();
        expect_request(&radio, &[0x12, 0x35, hi, 1, 0]);
        if requires_auth {
            radio.receive(&att(&[1, 0x12, 0x35, hi, 5]));
        } else {
            // Queue a pair of CC messages using running status. Poll the
            // client task before resuming the subscription future.
            radio.receive(&att(&[0x13]));
            radio.receive(&att(&[
                0x1b, 0x33, hi, 0x80, 0x81, 0xb0, 7, 60, 0x82, 7, 64,
            ]));
        }
        drive();
        assert!(task.as_mut().poll(&mut cx).is_pending());
        let Poll::Ready(result) = setup.poll(&mut cx) else {
            unreachable!("subscription stalled");
        };
        if requires_auth {
            assert!(matches!(
                result,
                Err(SubscribeError::Notifications(BleHostError::BleHost(
                    Error::Att(AttErrorCode::INSUFFICIENT_AUTHENTICATION)
                )))
            ));
        } else {
            let mut stream = result.expect("subscribed");
            assert_eq!(stream.handle(), u16::from_le_bytes([0x33, hi]));
            let mut events = Vec::new();
            let next = stream.next(|event| events.push((event.packet, event.timestamp_ms)));
            assert_eq!(pin!(next).poll(&mut cx), Poll::Ready(true));
            assert_eq!(events, [([11, 0xb0, 7, 60], 1), ([11, 0xb0, 7, 64], 2)]);
        }

        radio.receive(&[3, 2, 2, 0x13]);
        radio.event_end(1, true, 11_250);
        drive();
        assert!(matches!(
            task.poll(&mut cx),
            Poll::Ready(Err(BleHostError::BleHost(Error::Disconnected)))
        ));
    }
}

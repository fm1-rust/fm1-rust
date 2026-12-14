//! Cross-check the FM-1 central against TrouBLE's ATT codec and zmidi's
//! service definitions. The existing byte fixtures remain independent.

use super::{Event, Peer, ble_att_event, connect};
use alloc::vec::Vec;
use trouble_host::att::{Att, AttClient, AttCmd, AttErrorCode, AttReq, AttRsp, AttServer, AttUns};
use zmidi_ble::gatt::{CHARACTERISTIC_PROPERTIES, CHARACTERISTIC_UUID_LE, SERVICE_UUID_LE};

// The simulated link carries one complete ATT PDU per frame in this test.
// The link length counts the four L2CAP header bytes and the payload.
// The L2CAP length counts only the payload, and channel 4 carries ATT.
fn frame(payload: &[u8]) -> Vec<u8> {
    let n = u8::try_from(payload.len()).expect("short ATT PDU");
    let mut packet = Vec::from([2, n.checked_add(4).expect("short frame"), n, 0, 4, 0]);
    packet.extend_from_slice(payload);
    packet
}

fn decode(packet: &[u8]) -> Att<'_> {
    let payload = &packet[6..];
    assert_eq!(packet, frame(payload));
    Att::decode(payload).expect("decode FM-1 ATT")
}

fn encode(pdu: Att<'_>) -> Vec<u8> {
    let mut bytes = alloc::vec![0; pdu.size()];
    pdu.encode(&mut bytes).expect("encode ATT");
    frame(&bytes)
}

fn reply(peer: &mut Peer, response: AttRsp<'_>) {
    peer.rx(&encode(Att::Server(AttServer::Response(response))));
}

fn expect_request(peer: &mut Peer, request: AttReq<'_>) {
    assert_eq!(peer.tx(), encode(Att::Client(AttClient::Request(request))));
}

#[test]
fn discover_by_group_and_subscribe_across_a_handle_carry() {
    let mut peer = connect();
    reply(&mut peer, AttRsp::ExchangeMtu { mtu: 23 });
    expect_request(
        &mut peer,
        AttReq::FindByTypeValue {
            start_handle: 1,
            end_handle: 0xffff,
            att_type: 0x2800,
            att_value: &SERVICE_UUID_LE,
        },
    );

    // A server without Find By Type Value forces discovery by primary
    // service group. The service crosses the 0xff/0x100 handle boundary.
    reply(
        &mut peer,
        AttRsp::Error {
            request: 6,
            handle: 1,
            code: AttErrorCode::REQUEST_NOT_SUPPORTED,
        },
    );
    assert!(matches!(
        decode(&peer.tx()),
        Att::Client(AttClient::Request(AttReq::ReadByGroupType {
            start: 1,
            end: 0xffff,
            group_type,
        })) if group_type.as_raw() == [0, 0x28]
    ));

    // Supply variable-length server replies in wire order, with the
    // UUIDs and characteristic properties supplied by zmidi-ble.
    let mut service = Vec::from([0x11, 20, 0xfd, 0, 1, 1]);
    service.extend_from_slice(&SERVICE_UUID_LE);
    peer.rx(&frame(&service));
    expect_request(
        &mut peer,
        AttReq::ReadByType {
            start: 0xfd,
            end: 0x101,
            attribute_type: 0x2803u16.into(),
        },
    );
    let mut declaration = Vec::from([9, 21, 0xfe, 0, CHARACTERISTIC_PROPERTIES, 0xff, 0]);
    declaration.extend_from_slice(&CHARACTERISTIC_UUID_LE);
    peer.rx(&frame(&declaration));
    expect_request(
        &mut peer,
        AttReq::ReadByType {
            start: 0xff,
            end: 0x101,
            attribute_type: 0x2803u16.into(),
        },
    );
    reply(
        &mut peer,
        AttRsp::Error {
            request: 8,
            handle: 0xff,
            code: AttErrorCode::ATTRIBUTE_NOT_FOUND,
        },
    );
    assert!(matches!(
        decode(&peer.tx()),
        Att::Client(AttClient::Request(AttReq::FindInformation {
            start_handle: 0x100,
            end_handle: 0x101,
        }))
    ));

    // Skip a user description at 0x100 and enable notifications on the
    // client configuration at 0x101. The characteristic value stays at 0xff.
    peer.rx(&frame(&[5, 1, 0, 1, 1, 0x29, 1, 1, 2, 0x29]));
    expect_request(
        &mut peer,
        AttReq::Write {
            handle: 0x101,
            data: &[1, 0],
        },
    );
    assert!(peer.events().is_empty());
    reply(&mut peer, AttRsp::Write);
    assert_eq!(peer.events(), [Event::Link(1, 1, 0)]);

    let note = [0x80, 0x81, 0x90, 60, 100];
    peer.rx(&encode(Att::Server(AttServer::Unsolicited(
        AttUns::Notify {
            handle: 0xff,
            data: &note,
        },
    ))));
    assert_eq!(peer.events(), [Event::Midi([9, 0x90, 60, 100], 1, 1)]);

    // In the reverse direction the central must write without response.
    peer.send([9, 0x90, 60, 100], 1);
    // SAFETY: The peer holds the stack lock for this synchronous event.
    unsafe { ble_att_event() };
    assert!(matches!(
        decode(&peer.tx()),
        Att::Client(AttClient::Command(AttCmd::Write { handle: 0xff, data })) if data == note
    ));
}

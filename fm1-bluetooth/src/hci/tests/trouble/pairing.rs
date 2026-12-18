// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Regression for an MTU timeout after the peripheral initiated both ATT
//! and LE signalling procedures before encryption. Only the early requests
//! are scripted. Two link layers run pairing, encryption, and the host MTU
//! exchange. TrouBLE owns the central's GATT client.

use super::super::tx;
use super::*;
use crate::stack::simulation::Peer;

fn early_requests(radio: &SimulatedRadio, id: u8, reverse: bool) {
    let mtu = [2, 7, 3, 0, 4, 0, 2, 247, 0];
    let params = [
        2, 16, 12, 0, 5, 0, 0x12, id, 8, 0, 9, 0, 12, 0, 0, 0, 200, 0,
    ];
    let mtu_reply = [2, 7, 3, 0, 4, 0, 3, 247, 0];
    let rejection = [2, 10, 6, 0, 5, 0, 0x13, id, 2, 0, 1, 0];
    let mut requests = [(&mtu[..], &mtu_reply[..]), (&params[..], &rejection[..])];
    if reverse {
        requests.reverse();
    }
    for (packet, _) in requests {
        radio.receive(packet);
    }
    // Withhold further progress until both exact replies are on the air.
    // The link sets More Data while the second response is queued.
    for (_, expected) in requests {
        let mut sent = tx(radio);
        assert!(!sent.is_empty(), "unanswered early request");
        sent[0] &= !0x10;
        assert_eq!(sent, expected);
    }
    assert!(!radio.tx_pending());
}

#[cfg(feature = "trouble")]
fn receive_note(
    client: &GattClient<'_, Controller<'_>, DefaultPacketPool, 4>,
    radio: &SimulatedRadio,
    peer: &mut Peer,
    drive: &mut impl FnMut(),
) {
    let mut cx = Context::from_waker(Waker::noop());
    let mut task = pin!(client.task());
    let mut setup = pin!(crate::midi::trouble::subscribe(client));
    // Pump both directions, including any continuation fragments. Bound
    // the run so a missing reply fails the test even with a frozen clock.
    let mut stream = (0..32)
        .find_map(|_| {
            if let Poll::Ready(result) = setup.as_mut().poll(&mut cx) {
                return Some(result.expect("MIDI subscription"));
            }
            drive();
            peer.rx(&tx(radio));
            radio.receive(&peer.tx());
            drive();
            assert!(task.as_mut().poll(&mut cx).is_pending());
            None
        })
        .expect("discovery and subscription should complete in 32 exchanges");

    let note = [9, 0x90, 60, 100];
    peer.send(note, 123);
    peer.stack().event_end(64, true);
    radio.receive(&peer.tx());
    drive();
    assert!(task.as_mut().poll(&mut cx).is_pending());
    let mut events = alloc::vec::Vec::new();
    let next = stream.next(|e| events.push((e.packet, e.timestamp_ms)));
    assert_eq!(pin!(next).poll(&mut cx), Poll::Ready(true));
    assert_eq!(events, [(note, 123)]);
}

#[test]
fn peer_initiated_setup_then_encrypted_gatt_on_pairing_and_resume() {
    let radio = SimulatedRadio::new();
    let report = Cell::new(None);
    let controller = Controller::simulated(&radio)
        .expect("idle")
        .require_encryption_with_att_mtu(247)
        .expect("policy")
        .with_setup_report(&report);
    let address = Address::random(controller.address());
    let mut resources = HostResources::<DefaultPacketPool, 1, 1, 0, 0>::new();
    let stack = trouble_host::new(controller, &mut resources)
        .set_random_address(address)
        .build();
    let mut central = stack.central();
    let peer_address = ADV[2..8].try_into().expect("address");
    let remote = Address::random(peer_address);
    let config = connect_config(&remote);
    let mut peer = Peer::new();
    peer.set_pairing(crate::Pairing::OnRequest);
    peer.stack().start(&peer_address, crate::Role::Peripheral);
    let completed = Completions::default();
    let mut runner = stack.runner();
    let wake = Arc::new(Notification::default());
    let run = pin!(runner.run_with_handler(&completed));
    let mut drive = driver(run, &wake);
    let mut cx = Context::from_waker(Waker::noop());
    drive();

    for (id, resume) in [(0x73, false), (0xad, true)] {
        if resume {
            // Simulate a peripheral that misses CONNECT_IND. Keep
            // the host and its bond alive through a failed establishment.
            let mut missed = pin!(central.connect(&config));
            assert!(missed.as_mut().poll(&mut cx).is_pending());
            assert!(radio.connection_request().is_some());
            radio.central_connected();
            radio.event_end(7, false, 110_000);
            drive();
            assert!(matches!(missed.poll(&mut cx), Poll::Ready(Err(_))));
            // TrouBLE queues cancellation when connect returns an error.
            // The monitor keeps polling the runner throughout the delay.
            drive();
            assert!(stack.connections().next().is_none());
            let failure = report.take().expect("failed connection");
            assert_eq!(failure.status, 0x3e);
            assert_eq!(failure.stage, None);
            assert_eq!(
                failure.error,
                Some(crate::hci::SetupError::EstablishmentTimeout)
            );
        }
        let mut attempt = pin!(central.connect(&config));
        assert!(attempt.as_mut().poll(&mut cx).is_pending());
        assert!(
            peer.stack()
                .connection_request(&radio.connection_request().expect("CONNECT_IND"))
        );
        radio.central_connected();
        early_requests(&radio, id, resume);
        drive();
        assert!(attempt.as_mut().poll(&mut cx).is_pending());
        assert!(stack.connections().next().is_none());
        assert_eq!(completed.0.get(), 0);

        for counter in 0..64 {
            radio.event_end(counter, true, 11_250);
            peer.stack().event_end(counter, true);
            peer.rx(&tx(&radio));
            radio.receive(&peer.tx());
        }
        drive();
        let Poll::Ready(Ok(conn)) = attempt.poll(&mut cx) else {
            unreachable!("encrypted link was not handed to TrouBLE");
        };
        assert_eq!(conn.att_mtu(), 23, "no plaintext request replayed");
        assert_eq!(completed.0.get(), 0, "local responses used host credits");
        let mut client = pin!(GattClient::<_, _, 4>::new(&stack, &conn));
        assert!(client.as_mut().poll(&mut cx).is_pending());
        drive();
        let request = tx(&radio);
        assert_eq!(request.len(), 13); // seven data bytes plus LL header and MIC
        peer.rx(&request);
        drive();
        assert_eq!(completed.0.take(), 1);
        assert!(
            client.as_mut().poll(&mut cx).is_pending(),
            "ACK alone completed MTU"
        );
        radio.receive(&peer.tx());
        drive();
        let Poll::Ready(Ok(_client)) = client.poll(&mut cx) else {
            unreachable!("no encrypted MTU response");
        };
        assert_eq!(conn.att_mtu(), 247);

        #[cfg(feature = "trouble")]
        {
            receive_note(&_client, &radio, &mut peer, &mut drive);
            assert!(completed.0.take() > 0);
        }
        conn.disconnect();
        drive();
        peer.rx(&tx(&radio));
        peer.stack().event_end(65, true);
        drive();
        assert!(!conn.is_connected());
        let trace = report.take().expect("closed link");
        assert_eq!(trace.error, None);
        assert_eq!(trace.response.is_none(), resume);
        assert_eq!(trace.early_att, Some(2));
        assert_eq!(trace.early_signal, Some(0x12));
        assert!(trace.rejected_update);
        assert_eq!(trace.answered_mtu, Some(247));
        assert!(!trace.deferred_mtu);
        assert_eq!(trace.tx_att, Some(2));
        assert!(trace.acknowledged);
        assert_eq!(trace.rx_att, Some(3));
    }
}

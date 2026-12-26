// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0

mod advertising;
mod trouble;

use super::{Controller, Error, SimulatedRadio};
use bt_hci::{
    ControllerToHostPacket,
    cmd::{
        self, SyncCmd,
        controller_baseband::{Reset, SetEventMask},
        info::ReadBdAddr,
        le::{
            LeCreateConnCancel, LeReadBufferSize, LeSetEventMask, LeSetRandomAddr, LeSetScanEnable,
            LeSetScanParams,
        },
    },
    controller::Controller as _,
    data::{AclBroadcastFlag, AclPacket, AclPacketBoundary},
    event::EventKind,
    param::{
        AddrKind, BdAddr, ConnHandle, Duration, Error as Status, EventMask, LeEventMask,
        LeScanKind, ScanningFilterPolicy,
    },
};
use core::pin::pin;
use core::task::{Context, Poll, Waker};

const ADV: &[u8] = &[0x40, 6, 1, 2, 3, 4, 5, 6];

#[cfg(any(
    feature = "hci-pairing",
    feature = "trouble",
    feature = "trouble-peripheral"
))]
fn tx(radio: &SimulatedRadio) -> alloc::vec::Vec<u8> {
    let mut pdu = [0; 257];
    let Some(packet) = radio.transmit(&mut pdu) else {
        return alloc::vec::Vec::new();
    };
    radio.tx_acked();
    packet.to_vec()
}

fn ready<F: Future>(f: F) -> F::Output {
    let Poll::Ready(output) = pin!(f).poll(&mut Context::from_waker(Waker::noop())) else {
        unreachable!("expected immediate completion")
    };
    output
}

fn params(kind: LeScanKind, interval: u16, window: u16) -> LeSetScanParams {
    LeSetScanParams::new(
        kind,
        Duration::from_u16(interval),
        Duration::from_u16(window),
        AddrKind::RANDOM,
        ScanningFilterPolicy::BasicUnfiltered,
    )
}

fn enable(c: &Controller<'_>, on: bool) {
    ready(LeSetScanEnable::new(on, false).exec(c)).expect("enable or disable scanning");
}

fn scanning(radio: &SimulatedRadio, kind: LeScanKind) -> Controller<'_> {
    let c = Controller::simulated(radio).expect("available scanner");
    ready(LeSetRandomAddr::new(BdAddr::new(c.address())).exec(&c)).expect("set random address");
    ready(SetEventMask::new(EventMask::new().enable_le_meta(true)).exec(&c)).expect("LE events");
    ready(params(kind, 64, 60).exec(&c)).expect("set scan parameters");
    enable(&c, true);
    c
}

fn next(c: &Controller<'_>, check: impl FnOnce(&[u8])) {
    let mut buf = c.alloc_buf().expect("HCI buffer");
    let ControllerToHostPacket::Event(event) = ready(c.read(&mut buf)).expect("read report") else {
        unreachable!("expected event")
    };
    assert_eq!(event.kind, EventKind::Le);
    check(event.data);
}

fn empty(c: &Controller<'_>) {
    let mut buf = c.alloc_buf().expect("HCI buffer");
    assert!(
        pin!(c.read(&mut buf))
            .poll(&mut Context::from_waker(Waker::noop()))
            .is_pending()
    );
}

#[test]
fn only_one_host_and_one_reader_can_claim_the_radio() {
    let radio = SimulatedRadio::new();
    let c = scanning(&radio, LeScanKind::Active);
    assert!(Controller::simulated(&radio).is_none());
    let mut buf = c.alloc_buf().expect("buffer");
    let mut other = buf;
    {
        let mut read = pin!(c.read(&mut buf));
        assert!(
            read.as_mut()
                .poll(&mut Context::from_waker(Waker::noop()))
                .is_pending()
        );
        assert!(matches!(ready(c.read(&mut other)), Err(Error::Busy)));
    }
    // Cancelling the pending read releases the slot without consuming data.
    radio.advertisement(ADV, 0);
    next(&c, |data| assert_eq!(&data[4..10], &ADV[2..]));
    radio.advertisement(ADV, 0);
    drop(c);
    assert!(!radio.scanning());
    let new_host = scanning(&radio, LeScanKind::Passive);
    empty(&new_host);
}

#[test]
fn legacy_reports_map_pdu_types_and_preserve_address_order() {
    let radio = SimulatedRadio::new();
    let c = scanning(&radio, LeScanKind::Active);
    for (header, kind) in [(0x40, 0), (0x02, 3), (0x46, 2), (0x04, 4)] {
        radio.advertisement(&[header, 6, 1, 2, 3, 4, 5, 6], 0x0c08);
        next(&c, |data| {
            assert_eq!(data, &[2, 1, kind, header >> 6, 1, 2, 3, 4, 5, 6, 0, 127]);
        });
    }
    let mut full = [0xaa; 39];
    full[..2].copy_from_slice(&[0x40, 37]);
    radio.advertisement(&full, 0);
    next(&c, |data| {
        assert_eq!(data.len(), 43);
        assert_eq!(data[10], 31);
        assert_eq!(&data[11..42], &[0xaa; 31]);
        assert_eq!(data[42], 127);
    });
}

#[test]
fn malformed_directed_and_passive_scan_responses_are_ignored() {
    let radio = SimulatedRadio::new();
    let c = scanning(&radio, LeScanKind::Passive);
    for pdu in [
        &[][..],
        &[0],
        &[0, 5, 1, 2, 3, 4, 5],
        &[0, 7, 1, 2, 3, 4, 5, 6],
    ] {
        radio.advertisement(pdu, 0);
    }
    for kind in [1, 3, 4, 5, 7, 15] {
        radio.advertisement(&[kind, 6, 1, 2, 3, 4, 5, 6], 0);
    }
    let mut oversized = [0; 40];
    oversized[1] = 38;
    radio.advertisement(&oversized, 0);
    empty(&c);
    radio.advertisement(ADV, 0);
    next(&c, |data| assert_eq!(data[2], 0));
}

#[test]
fn both_event_masks_gate_queued_and_future_reports() {
    let radio = SimulatedRadio::new();
    let c = scanning(&radio, LeScanKind::Active);
    radio.advertisement(ADV, 0);
    ready(LeSetEventMask::new(LeEventMask::new()).exec(&c)).expect("mask reports");
    radio.advertisement(ADV, 0);
    empty(&c);
    ready(SetEventMask::new(EventMask::new()).exec(&c)).expect("mask LE");
    ready(LeSetEventMask::new(LeEventMask::new().enable_le_adv_report(true)).exec(&c))
        .expect("enable reports");
    radio.advertisement(ADV, 0);
    empty(&c);
    ready(SetEventMask::new(EventMask::new().enable_le_meta(true)).exec(&c)).expect("enable LE");
    radio.advertisement(ADV, 0);
    next(&c, |_| {});
}

#[test]
fn failed_scan_stop_overrides_command_success_and_survives_hci_reset() {
    use alloc::sync::Arc;
    use core::sync::atomic::Ordering;

    let radio = SimulatedRadio::new();
    let c = scanning(&radio, LeScanKind::Active);
    let mut buf = c.alloc_buf().expect("buffer");
    let mut read = pin!(c.read(&mut buf));
    let notification = Arc::new(trouble::Notification::default());
    let waker = Waker::from(Arc::clone(&notification));
    assert!(
        read.as_mut()
            .poll(&mut Context::from_waker(&waker))
            .is_pending()
    );
    assert!(!notification.0.load(Ordering::Relaxed));

    radio.fail_scan_stop.set(true);
    assert!(matches!(
        ready(LeSetScanEnable::new(false, false).exec(&c)),
        Err(cmd::Error::Hci(Status::HARDWARE_FAILURE))
    ));
    assert!(notification.0.load(Ordering::Relaxed));
    assert!(matches!(ready(read), Err(Error::StopFailed)));
    assert!(matches!(
        ready(Reset::new().exec(&c)),
        Err(cmd::Error::Hci(Status::HARDWARE_FAILURE))
    ));
    assert!(matches!(
        ready(LeSetScanEnable::new(true, false).exec(&c)),
        Err(cmd::Error::Hci(Status::HARDWARE_FAILURE))
    ));
    let packet = AclPacket::new(
        ConnHandle::new(1),
        AclPacketBoundary::FirstNonFlushable,
        AclBroadcastFlag::PointToPoint,
        &[0, 0, 4, 0],
    );
    assert_eq!(ready(c.write_acl_data(&packet)), Err(Error::StopFailed));
    let mut next = c.alloc_buf().expect("buffer");
    assert!(matches!(ready(c.read(&mut next)), Err(Error::StopFailed)));
}

#[test]
fn stopped_and_reset_scanners_discard_old_reports_and_ignore_late_irqs() {
    let radio = SimulatedRadio::new();
    let c = scanning(&radio, LeScanKind::Active);
    radio.advertisement(ADV, 0);
    enable(&c, false);
    radio.advertisement(ADV, 0);
    enable(&c, true);
    empty(&c);
    radio.advertisement(ADV, 0);
    ready(Reset::new().exec(&c)).expect("HCI reset");
    assert!(!radio.scanning());
    empty(&c);
    assert!(matches!(
        ready(LeSetScanEnable::new(true, false).exec(&c)),
        Err(cmd::Error::Hci(Status::CMD_DISALLOWED))
    ));
    ready(params(LeScanKind::Active, 64, 60).exec(&c)).expect("configure after reset");
    assert!(matches!(
        ready(LeSetScanEnable::new(true, false).exec(&c)),
        Err(cmd::Error::Hci(Status::INVALID_HCI_PARAMETERS))
    ));
}

#[test]
fn invalid_parameters_do_not_replace_a_valid_configuration() {
    let radio = SimulatedRadio::new();
    let c = scanning(&radio, LeScanKind::Active);
    let original = c.params.get();
    assert!(matches!(
        ready(params(LeScanKind::Passive, 64, 60).exec(&c)),
        Err(cmd::Error::Hci(Status::CMD_DISALLOWED))
    ));
    assert!(matches!(
        ready(LeSetRandomAddr::new(BdAddr::new(c.address())).exec(&c)),
        Err(cmd::Error::Hci(Status::CMD_DISALLOWED))
    ));
    enable(&c, false);
    for (interval, window) in [(3, 3), (64, 3), (64, 65), (0x4001, 30)] {
        assert!(matches!(
            ready(params(LeScanKind::Active, interval, window).exec(&c)),
            Err(cmd::Error::Hci(Status::INVALID_HCI_PARAMETERS))
        ));
    }
    for (interval, window) in [(64, 64), (64, 61), (63, 60), (100, 70)] {
        assert!(matches!(
            ready(params(LeScanKind::Active, interval, window).exec(&c)),
            Err(cmd::Error::Hci(Status::UNSUPPORTED))
        ));
    }
    for address in [[0xff; 6], [0, 0, 0, 0, 0, 0xc0], [1; 6]] {
        assert!(ready(LeSetRandomAddr::new(BdAddr::new(address)).exec(&c)).is_err());
    }
    assert!(matches!(
        ready(LeSetScanEnable::new(true, true).exec(&c)),
        Err(cmd::Error::Hci(Status::UNSUPPORTED))
    ));
    enable(&c, true);
    assert_eq!(c.params.get(), original);
    assert_eq!(c.random.get(), Some(c.address()));
    radio.advertisement(&[4, 6, 1, 2, 3, 4, 5, 6], 0);
    next(&c, |data| assert_eq!(data[2], 4));
}

#[test]
fn a_full_queue_keeps_the_oldest_reports_and_accepts_new_data_once_drained() {
    let radio = SimulatedRadio::new();
    let c = scanning(&radio, LeScanKind::Active);
    for n in 0..20 {
        radio.advertisement(&[0, 6, n, 2, 3, 4, 5, 6], 0);
    }
    for n in 0..16 {
        next(&c, |data| assert_eq!(data[4], n));
    }
    empty(&c);
    radio.advertisement(ADV, 0);
    next(&c, |_| {});
}

#[test]
fn idle_controller_advertises_only_the_buffers_it_can_accept() {
    let radio = SimulatedRadio::new();
    let c = Controller::simulated(&radio).expect("available scanner");
    assert_eq!(
        ready(ReadBdAddr::new().exec(&c)).expect("address").raw(),
        &[0; 6]
    );
    let buffers = ready(LeReadBufferSize::new().exec(&c)).expect("buffers");
    assert_eq!(buffers.total_num_le_acl_data_packets, 4);
    let length = buffers.le_acl_data_packet_length;
    assert_eq!(length, 251);
    assert!(matches!(
        ready(LeCreateConnCancel::new().exec(&c)),
        Err(cmd::Error::Hci(Status::CMD_DISALLOWED))
    ));
    let data = AclPacket::new(
        ConnHandle::new(1),
        AclPacketBoundary::FirstNonFlushable,
        AclBroadcastFlag::PointToPoint,
        &[0, 0, 4, 0],
    );
    assert_eq!(ready(c.write_acl_data(&data)), Err(Error::Disconnected));
}

mod connected {
    use super::*;
    use bt_hci::cmd::{AsyncCmd, le::LeCreateConn, link_control::Disconnect};
    use bt_hci::param::DisconnectReason;

    fn idle(radio: &SimulatedRadio) -> Controller<'_> {
        let c = scanning(radio, LeScanKind::Active);
        enable(&c, false);
        let mask = EventMask::new()
            .enable_le_meta(true)
            .enable_disconnection_complete(true);
        ready(SetEventMask::new(mask).exec(&c)).expect("connection events");
        c
    }

    fn create(min: u16, max: u16) -> LeCreateConn {
        LeCreateConn::new(
            Duration::from_u16(64),
            Duration::from_u16(60),
            false,
            AddrKind::RANDOM,
            BdAddr::new([1, 2, 3, 4, 5, 0xc0]),
            AddrKind::RANDOM,
            Duration::from_u16(min),
            Duration::from_u16(max),
            0,
            Duration::from_u16(200),
            Duration::from_u16(0),
            Duration::from_u16(0),
        )
    }

    fn connect(radio: &SimulatedRadio, c: &Controller<'_>) -> ConnHandle {
        ready(create(9, 12).exec(c)).expect("create connection");
        radio.central_connected();
        empty(c);
        radio.receive(&[1, 0]);
        let mut handle = 0;
        next(c, |data| {
            assert_eq!(&data[..2], &[1, 0]);
            handle = u16::from_le_bytes([data[2], data[3]]);
            assert_eq!(
                &data[4..],
                &[0, 1, 1, 2, 3, 4, 5, 0xc0, 9, 0, 0, 0, 200, 0, 0]
            );
        });
        ConnHandle::new(handle)
    }

    fn event(c: &Controller<'_>, kind: EventKind, expected: &[u8]) {
        let mut buf = c.alloc_buf().expect("buffer");
        let ControllerToHostPacket::Event(event) = ready(c.read(&mut buf)).expect("read") else {
            unreachable!("expected HCI event");
        };
        assert_eq!(event.kind, kind);
        assert_eq!(event.data, expected);
    }

    fn acl(handle: ConnHandle, data: &[u8]) -> AclPacket<'_> {
        AclPacket::new(
            handle,
            AclPacketBoundary::FirstNonFlushable,
            AclBroadcastFlag::PointToPoint,
            data,
        )
    }

    #[test]
    fn failed_establishment_and_cancel_complete_once_before_the_next_create() {
        let radio = SimulatedRadio::new();
        let c = idle(&radio);
        for (min, max) in [(5, 9), (10, 9), (6, 3201), (9, 800)] {
            assert!(matches!(
                ready(create(min, max).exec(&c)),
                Err(cmd::Error::Hci(Status::INVALID_HCI_PARAMETERS))
            ));
            assert!(radio.connection_request().is_none());
        }
        ready(create(9, 9).exec(&c)).expect("initiate");
        assert!(ready(LeSetScanEnable::new(true, false).exec(&c)).is_err());
        radio.central_connected();
        radio.event_end(7, false, 110_000);
        assert!(ready(create(9, 9).exec(&c)).is_err());
        next(&c, |data| assert_eq!(&data[..2], &[1, 0x3e]));
        empty(&c);
        ready(create(9, 9).exec(&c)).expect("initiate again");
        radio.central_connected();
        ready(LeCreateConnCancel::new().exec(&c)).expect("cancel before establishment");
        radio.receive(&[1, 0]);
        next(&c, |data| assert_eq!(&data[..2], &[1, 2]));
        empty(&c);
        enable(&c, true);
    }

    #[test]
    fn establishment_before_cancel_preserves_the_unread_connection_event() {
        let radio = SimulatedRadio::new();
        let c = idle(&radio);
        ready(create(9, 9).exec(&c)).expect("initiate");
        radio.central_connected();
        radio.receive(&[1, 0]);

        // The foreground timeout can race the first packet in the IRQ.
        // The host still needs the new handle so it can close the link.
        assert!(matches!(
            ready(LeCreateConnCancel::new().exec(&c)),
            Err(cmd::Error::Hci(Status::CMD_DISALLOWED))
        ));
        next(&c, |data| assert_eq!(&data[..4], &[1, 0, 1, 0]));
        empty(&c);
        let stop = Disconnect::new(
            ConnHandle::new(1),
            DisconnectReason::RemoteUserTerminatedConn,
        );
        ready(stop.exec(&c)).expect("disconnect");
        assert_eq!(radio.transmit(&mut [0; 257]), Some(&[3, 2, 2, 0x13][..]));
        radio.tx_acked();
        event(&c, EventKind::DisconnectionComplete, &[0, 1, 0, 0x16]);
        empty(&c);
        enable(&c, true);
    }

    #[test]
    fn transmit_does_not_reuse_previous_packet_when_the_queue_is_empty() {
        let radio = SimulatedRadio::new();
        let c = idle(&radio);
        let mut pdu = [0; 257];
        assert_eq!(radio.transmit(&mut pdu), None);
        let handle = connect(&radio, &c);
        ready(c.write_acl_data(&acl(handle, &[0, 0, 4, 0]))).expect("ACL credit");
        assert_eq!(radio.transmit(&mut pdu), Some(&[2, 4, 0, 0, 4, 0][..]));
        assert_eq!(radio.transmit(&mut pdu), None);
        radio.tx_acked();
        assert_eq!(radio.transmit(&mut pdu), None);
    }

    #[test]
    fn credits_follow_final_ack_and_handle_retirement_discards_pending_packets() {
        let radio = SimulatedRadio::new();
        let c = idle(&radio);
        let handle = connect(&radio, &c);
        let packet = acl(handle, &[7; 28]);
        let mut pdu = [0; 257];
        assert_eq!(
            ready(c.write_acl_data(&acl(handle, &[0; 252]))),
            Err(Error::InvalidLength)
        );
        for _ in 0..4 {
            ready(c.write_acl_data(&packet)).expect("ACL credit");
        }
        assert_eq!(ready(c.write_acl_data(&packet)), Err(Error::NoCredits));
        for _ in 0..2 {
            assert_eq!(radio.transmit(&mut pdu).expect("first fragment").len(), 29);
            radio.tx_acked();
            let tail = radio.transmit(&mut pdu).expect("continuation");
            assert_eq!(tail.len(), 3);
            assert_eq!(tail[0] & 3, 1);
            assert_eq!(ready(c.write_acl_data(&packet)), Err(Error::NoCredits));
            radio.tx_acked();
        }
        event(&c, EventKind::NumberOfCompletedPackets, &[1, 1, 0, 2, 0]);
        ready(c.write_acl_data(&packet)).expect("returned credit");
        assert_eq!(radio.transmit(&mut pdu).expect("first fragment").len(), 29);
        radio.tx_acked();
        assert_eq!(radio.transmit(&mut pdu).expect("continuation").len(), 3);
        radio.tx_acked();
        radio.receive(&[2, 4, 0, 0, 4, 0]);
        radio.receive(&[3, 2, 2, 0x13]);
        radio.event_end(0, true, 11_250);
        event(&c, EventKind::DisconnectionComplete, &[0, 1, 0, 0x13]);
        empty(&c);
        let new = connect(&radio, &c);
        assert_ne!(new, handle);
        radio.tx_acked();
        empty(&c);
        assert_eq!(ready(c.write_acl_data(&packet)), Err(Error::Disconnected));
        let disconnect = |h| Disconnect::new(h, DisconnectReason::RemoteUserTerminatedConn);
        assert!(matches!(
            ready(disconnect(handle).exec(&c)),
            Err(cmd::Error::Hci(Status::UNKNOWN_CONN_IDENTIFIER))
        ));
        ready(disconnect(new).exec(&c)).expect("disconnect");
        assert_eq!(radio.transmit(&mut pdu), Some(&[3, 2, 2, 0x13][..]));
        empty(&c);
        radio.tx_acked();
        event(&c, EventKind::DisconnectionComplete, &[0, 2, 0, 0x16]);
    }

    #[test]
    fn reset_and_receive_overflow_do_not_splice_fragments_across_connections() {
        let radio = SimulatedRadio::new();
        let c = idle(&radio);
        let _ = connect(&radio, &c);
        radio.receive(&[2, 4, 5, 0, 4, 0]);
        for _ in 0..4 {
            radio.receive(&[1, 1, 0]);
        }
        let mut tx = [0; 257];
        assert_eq!(radio.transmit(&mut tx), Some(&[3, 2, 2, 0x13][..]));
        radio.tx_acked();
        event(&c, EventKind::DisconnectionComplete, &[0, 1, 0, 0x16]);
        let new = connect(&radio, &c);
        radio.receive(&[2, 4, 0, 0, 4, 0]);
        ready(c.write_acl_data(&acl(new, &[0, 0, 4, 0]))).expect("new link");
        ready(Reset::new().exec(&c)).expect("reset");
        assert!(!radio.tx_pending());
        radio.tx_acked();
        empty(&c);
    }

    #[cfg(feature = "hci-pairing")]
    mod pairing {
        use super::*;
        use crate::stack::simulation::Peer;

        const PAIRING_REQUEST: &[u8] = &[2, 11, 7, 0, 6, 0, 1, 3, 0, 1, 16, 0, 1];

        fn controller(radio: &SimulatedRadio) -> Controller<'_> {
            let c = Controller::simulated(radio)
                .expect("radio")
                .require_encryption()
                .expect("idle controller");
            // TrouBLE issues HCI Reset on startup. The policy must survive it.
            ready(Reset::new().exec(&c)).expect("reset");
            ready(LeSetRandomAddr::new(BdAddr::new(c.address())).exec(&c)).expect("address");
            let mask = EventMask::new()
                .enable_le_meta(true)
                .enable_disconnection_complete(true);
            ready(SetEventMask::new(mask).exec(&c)).expect("connection events");
            c
        }

        fn negotiate(radio: &SimulatedRadio, c: &Controller<'_>, encryption: bool) {
            ready(create(9, 9).exec(c)).expect("create");
            radio.central_connected();
            radio.receive(&[1, 0]);
            empty(c);
            radio.event_end(0, true, 11_250);
            assert_eq!(tx(radio)[2], 0x0c); // LL_VERSION_IND
            radio.receive(&[3, 6, 0x0c, 9, 0, 0, 0, 0]);
            radio.event_end(1, true, 11_250);
            let request = tx(radio);
            assert_eq!(request[2], 8); // LL_FEATURE_REQ
            assert_eq!(request[3] & 1, 1);
            radio.receive(&[3, 9, 9, u8::from(encryption), 0, 0, 0, 0, 0, 0, 0]);
            radio.event_end(2, true, 11_250);
            if encryption {
                assert_eq!(tx(radio), PAIRING_REQUEST);
            }
            empty(c);
        }

        fn failed(radio: &SimulatedRadio, c: &Controller<'_>) {
            let mut pdu = [0; 257];
            // LL_TERMINATE_IND, authentication failure.
            assert_eq!(radio.transmit(&mut pdu), Some(&[3, 2, 2, 5][..]));
            empty(c);
            radio.tx_acked();
            next(c, |data| {
                assert_eq!(data[0], 1);
                assert_ne!(data[1], 0);
            });
            empty(c);
        }

        #[test]
        fn create_locks_the_encryption_policy() {
            let radio = SimulatedRadio::new();
            let c = idle(&radio);
            ready(create(9, 9).exec(&c)).expect("create");
            assert!(matches!(c.require_encryption(), Err(Error::Busy)));
        }

        #[test]
        fn missing_feature_response_and_short_keys_fail_closed() {
            let radio = SimulatedRadio::new();
            let c = controller(&radio);
            ready(create(9, 9).exec(&c)).expect("create");
            radio.central_connected();
            radio.receive(&[1, 0]);
            radio.event_end(0, true, 2_000_000);
            failed(&radio, &c);

            negotiate(&radio, &c, true);
            // A 15-byte key is valid for legacy SMP, but below our minimum.
            radio.receive(&[2, 11, 7, 0, 6, 0, 2, 3, 0, 1, 15, 0, 1]);
            failed(&radio, &c);
        }

        #[test]
        fn setup_report_preserves_the_original_error_and_resets_between_attempts() {
            use crate::PairingStage;
            use crate::hci::{SetupError, SetupReport};

            let radio = SimulatedRadio::new();
            let report = core::cell::Cell::new(None);
            let c = controller(&radio).with_setup_report(&report);
            negotiate(&radio, &c, true);
            radio.receive(&[2, 6, 2, 0, 6, 0, 11, 1]);
            radio.receive(&[2, 11, 7, 0, 6, 0, 2, 3, 0, 1, 15, 0, 1]);
            assert_eq!(report.get(), None);
            failed(&radio, &c);
            assert_eq!(
                report.get(),
                Some(SetupReport {
                    stage: Some(PairingStage::Response),
                    error: Some(SetupError::Policy),
                    response: Some([3, 0, 1, 15, 0, 1]),
                    security_request: Some(1),
                    status: 0x16,
                    ..SetupReport::default()
                })
            );

            negotiate(&radio, &c, true);
            radio.receive(&[2, 6, 2, 0, 6, 0, 5, 5]);
            failed(&radio, &c);
            assert_eq!(
                report.get(),
                Some(SetupReport {
                    stage: Some(PairingStage::Response),
                    error: Some(SetupError::Peer(5)),
                    status: 0x16,
                    ..SetupReport::default()
                })
            );
        }

        #[test]
        fn just_works_does_not_satisfy_an_authenticated_pairing_request() {
            let radio = SimulatedRadio::new();
            let c = controller(&radio);
            negotiate(&radio, &c, true);
            // Reject MITM in both a Security Request and a Pairing Response.
            radio.receive(&[2, 6, 2, 0, 6, 0, 11, 5]);
            failed(&radio, &c);
            negotiate(&radio, &c, true);
            radio.receive(&[2, 11, 7, 0, 6, 0, 2, 2, 0, 5, 16, 0, 1]);
            failed(&radio, &c);
        }

        #[test]
        fn peer_termination_before_handoff_is_neither_success_nor_a_local_timeout() {
            let radio = SimulatedRadio::new();
            let report = core::cell::Cell::new(None);
            let c = controller(&radio).with_setup_report(&report);
            negotiate(&radio, &c, true);
            radio.receive(&[3, 2, 2, 0]);
            radio.event_end(3, true, 11_250);
            next(&c, |data| assert_eq!(&data[..2], &[1, 0x3e]));
            assert_eq!(report.take().expect("termination").error, None);
            empty(&c);

            // Even the very first packet can be a peer termination.
            ready(create(9, 9).exec(&c)).expect("initiate");
            radio.central_connected();
            radio.receive(&[3, 2, 2, 0x3e]);
            radio.event_end(0, true, 11_250);
            next(&c, |data| assert_eq!(&data[..2], &[1, 0x3e]));
            assert_eq!(report.take().expect("termination").error, None);
            empty(&c);
        }

        #[test]
        fn unsupported_encryption_and_fragmented_pairing_failure_never_open_acl() {
            let radio = SimulatedRadio::new();
            let c = controller(&radio);
            negotiate(&radio, &c, false);
            failed(&radio, &c);

            negotiate(&radio, &c, true);
            let data = acl(ConnHandle::new(2), &[0, 0, 4, 0]);
            assert_eq!(ready(c.write_acl_data(&data)), Err(Error::Disconnected));
            radio.receive(&[2, 7, 3, 0, 4, 0, 2, 247, 0]); // plaintext ATT
            radio.receive(&[2, 5, 2, 0, 6, 0, 5]); // SMP Pairing Failed, missing reason
            empty(&c);
            assert!(!radio.tx_pending());
            radio.receive(&[1, 1, 5]); // pairing not supported
            radio.event_end(3, true, 11_250);
            failed(&radio, &c);
        }

        #[test]
        fn early_mtu_uses_the_local_limit_and_only_answers_setup_requests() {
            let radio = SimulatedRadio::new();
            assert!(matches!(
                controller(&radio).require_encryption_with_att_mtu(22),
                Err(Error::InvalidLength)
            ));
            let c = controller(&radio)
                .require_encryption_with_att_mtu(185)
                .expect("MTU");
            negotiate(&radio, &c, true);
            // Read, write, and notification PDUs must not reach a host
            // that has been promised an encrypted connection.
            for op in [0x0a, 0x12, 0x1b] {
                radio.receive(&[2, 7, 3, 0, 4, 0, op, 14, 0]);
            }
            assert!(!radio.tx_pending());
            empty(&c);

            // The client advertises 64, the local server advertises 185.
            // Only the effective ATT MTU is the smaller of the two.
            radio.receive(&[2, 5, 3, 0, 4, 0, 2]);
            assert!(!radio.tx_pending());
            radio.receive(&[1, 2, 64, 0]);
            assert_eq!(tx(&radio), [2, 7, 3, 0, 4, 0, 3, 185, 0]);
            assert!(!radio.tx_pending());
            empty(&c);

            // A successful local exchange cannot substitute for pairing.
            radio.receive(&[2, 6, 2, 0, 6, 0, 5, 5]);
            failed(&radio, &c);
        }

        #[test]
        fn malformed_requests_do_not_trigger_early_replies() {
            let radio = SimulatedRadio::new();
            let c = controller(&radio)
                .require_encryption_with_att_mtu(247)
                .expect("MTU");
            negotiate(&radio, &c, true);
            for bad in [
                &[2, 7, 3, 0, 4, 0, 2, 22, 0][..], // below default
                &[2, 6, 2, 0, 4, 0, 2, 23],        // missing high byte
                &[2, 8, 3, 0, 4, 0, 2, 23, 0, 0],  // exceeds L2CAP length
                &[2, 16, 12, 0, 5, 0, 0x12, 0, 8, 0, 9, 0, 12, 0, 0, 0, 200, 0],
                &[2, 16, 12, 0, 5, 0, 0x12, 1, 7, 0, 9, 0, 12, 0, 0, 0, 200, 0],
            ] {
                radio.receive(bad);
                assert!(!radio.tx_pending(), "unexpected reply to {bad:?}");
                empty(&c);
            }
            // Recover after an overlong final fragment. A continuation
            // cannot revive a rejected request.
            radio.receive(&[2, 5, 3, 0, 4, 0, 2]);
            radio.receive(&[1, 3, 23, 0, 0]);
            radio.receive(&[1, 2, 23, 0]);
            assert!(!radio.tx_pending());
            radio.receive(&[2, 7, 3, 0, 4, 0, 2, 23, 0]);
            assert_eq!(tx(&radio), [2, 7, 3, 0, 4, 0, 3, 247, 0]);
            empty(&c);
        }

        #[test]
        fn cancel_during_pairing_allows_retry_and_a_silent_peer_times_out() {
            let radio = SimulatedRadio::new();
            let c = controller(&radio);
            negotiate(&radio, &c, true);
            ready(LeCreateConnCancel::new().exec(&c)).expect("cancel pairing");
            next(&c, |data| assert_eq!(&data[..2], &[1, 2]));
            empty(&c);
            negotiate(&radio, &c, true);
            // Radio traffic keeps supervision alive, but SMP makes no progress.
            radio.event_end(3, true, 8_000_001);
            failed(&radio, &c);
        }

        #[test]
        fn aes_failures_survive_pairing_and_bonded_resume() {
            use crate::hci::SetupError;
            // Pairing computes two c1 values (two AES operations each)
            // and s1 before deriving the session key. Resume skips all five.
            // Each protected packet then prepares the engine once.
            for (resume, prior) in [
                (false, 0),
                (false, 5),
                (false, 6),
                (false, 7),
                (true, 0),
                (true, 1),
                (true, 2),
            ] {
                let radio = SimulatedRadio::new();
                let report = core::cell::Cell::new(None);
                let c = controller(&radio).with_setup_report(&report);
                let mut peer = Peer::new();
                peer.set_pairing(crate::Pairing::OnRequest);
                peer.stack()
                    .start(&[1, 2, 3, 4, 5, 0xc0], crate::Role::Peripheral);
                if resume {
                    exchange_mtu(&radio, &c, &mut peer, 1);
                    let stop = Disconnect::new(
                        ConnHandle::new(1),
                        DisconnectReason::RemoteUserTerminatedConn,
                    );
                    ready(stop.exec(&c)).expect("disconnect");
                    peer.rx(&tx(&radio));
                    peer.stack().event_end(64, true);
                    event(&c, EventKind::DisconnectionComplete, &[0, 1, 0, 0x16]);
                    assert_eq!(
                        report.take().expect("ordinary local disconnect").error,
                        None
                    );
                }
                radio.fail_aes_after(prior);
                ready(create(9, 9).exec(&c)).expect("create");
                let request = radio.connection_request().expect("CONNECT_IND");
                assert!(peer.stack().connection_request(&request));
                radio.central_connected();
                for counter in 0..64 {
                    radio.event_end(counter, true, 11_250);
                    peer.stack().event_end(counter, true);
                    peer.rx(&tx(&radio));
                    radio.receive(&peer.tx());
                }
                next(&c, |data| assert_eq!(&data[..2], &[1, 0x16]));
                let failure = report.get().expect("failed establishment");
                assert_eq!(
                    failure.error,
                    Some(SetupError::Hardware),
                    "resume={resume}, prior={prior}"
                );
                if resume {
                    assert_eq!(failure.stage, Some(crate::PairingStage::Resume));
                }
                empty(&c);
            }
        }

        #[test]
        fn aes_failure_after_handoff_keeps_successful_setup_status() {
            let radio = SimulatedRadio::new();
            let report = core::cell::Cell::new(None);
            let c = controller(&radio).with_setup_report(&report);
            let mut peer = Peer::new();
            peer.set_pairing(crate::Pairing::OnRequest);
            peer.stack()
                .start(&[1, 2, 3, 4, 5, 0xc0], crate::Role::Peripheral);
            exchange_mtu(&radio, &c, &mut peer, 1);
            radio.fail_aes_after(0);
            let data = acl(ConnHandle::new(1), &[0, 0, 4, 0]);
            ready(c.write_acl_data(&data)).expect("queued");
            assert!(tx(&radio).is_empty());
            event(&c, EventKind::DisconnectionComplete, &[0, 1, 0, 0x16]);
            let trace = report.get().expect("disconnect trace");
            assert_eq!(trace.status, 0);
            assert_eq!(trace.error, Some(crate::hci::SetupError::Hardware));
            empty(&c);
        }

        fn exchange_mtu(radio: &SimulatedRadio, c: &Controller<'_>, peer: &mut Peer, handle: u8) {
            ready(create(9, 9).exec(c)).expect("create");
            let request = radio.connection_request().expect("CONNECT_IND");
            assert!(peer.stack().connection_request(&request));
            radio.central_connected();

            // Run both link layers with one packet in each direction per event.
            let mut paired = false;
            for counter in 0..64 {
                radio.event_end(counter, true, 11_250);
                peer.stack().event_end(counter, true);
                let pdu = tx(radio);
                paired |= pdu == PAIRING_REQUEST;
                peer.rx(&pdu);
                radio.receive(&peer.tx());
            }
            assert_eq!(paired, handle == 1, "only pair on the first connection");
            next(c, |data| assert_eq!(&data[..4], &[1, 0, handle, 0]));
            empty(c);

            let mtu = [3, 0, 4, 0, 2, 247, 0];
            let h = ConnHandle::new(handle.into());
            ready(c.write_acl_data(&acl(h, &mtu))).expect("exchange MTU");
            let packet = tx(radio);
            assert_eq!(packet.len(), 13); // two header bytes, seven encrypted bytes, four-byte MIC
            assert_ne!(&packet[2..9], &mtu);
            peer.rx(&packet);
            event(
                c,
                EventKind::NumberOfCompletedPackets,
                &[1, handle, 0, 1, 0],
            );
            radio.receive(&peer.tx());
            let mut buf = c.alloc_buf().expect("buffer");
            let ControllerToHostPacket::Acl(reply) = ready(c.read(&mut buf)).expect("read") else {
                unreachable!("expected ATT response");
            };
            assert_eq!(reply.data(), &[3, 0, 4, 0, 3, 247, 0]);
            empty(c);
        }

        #[test]
        fn a_signalling_ack_is_not_an_att_ack() {
            for ack_att in [false, true] {
                let radio = SimulatedRadio::new();
                let report = core::cell::Cell::new(None);
                let c = idle(&radio).with_setup_report(&report);
                let handle = connect(&radio, &c);
                let signal = acl(handle, &[6, 0, 5, 0, 0x13, 1, 2, 0, 1, 0]);
                let mtu = acl(handle, &[3, 0, 4, 0, 2, 247, 0]);
                // Leave one completed packet unread and another ahead of
                // the MTU request. Only the third ACK belongs to ATT.
                ready(c.write_acl_data(&signal)).expect("first signal");
                assert_eq!(tx(&radio).len(), 12);
                ready(c.write_acl_data(&signal)).expect("second signal");
                ready(c.write_acl_data(&mtu)).expect("MTU");
                assert_eq!(tx(&radio).len(), 12);
                if ack_att {
                    assert_eq!(tx(&radio).len(), 9);
                }
                radio.receive(&[3, 2, 2, 0x13]);
                radio.event_end(0, true, 11_250);
                event(&c, EventKind::DisconnectionComplete, &[0, 1, 0, 0x13]);
                let trace = report.get().expect("trace");
                assert_eq!(trace.tx_att, Some(2));
                assert_eq!(trace.acknowledged, ack_att);
                assert_eq!(trace.rx_att, None);
            }
        }

        #[test]
        fn early_requests_are_isolated_until_the_encrypted_connection_is_visible() {
            let radio = SimulatedRadio::new();
            let report = core::cell::Cell::new(None);
            let c = controller(&radio).with_setup_report(&report);
            let mut peer = Peer::new();
            peer.set_pairing(crate::Pairing::OnRequest);
            peer.stack()
                .start(&[1, 2, 3, 4, 5, 0xc0], crate::Role::Peripheral);
            ready(create(9, 9).exec(&c)).expect("create");
            assert!(
                peer.stack()
                    .connection_request(&radio.connection_request().expect("CONNECT_IND"))
            );
            radio.central_connected();
            // A plaintext request with a different MTU must not be
            // replayed or occupy the slot for an encrypted request.
            radio.receive(&[2, 7, 3, 0, 4, 0, 2, 99, 0]);
            empty(&c);
            for counter in 0..64 {
                radio.event_end(counter, true, 11_250);
                peer.stack().event_end(counter, true);
                let pdu = tx(&radio);
                peer.rx(&pdu);
                if matches!(&pdu[..], [3, 23, 3, ..]) {
                    // LL_ENC_REQ
                    peer.request_during_encryption();
                }
                radio.receive(&peer.tx());
            }
            next(&c, |data| assert_eq!(&data[..4], &[1, 0, 1, 0]));
            let mut buf = c.alloc_buf().expect("buffer");
            let ControllerToHostPacket::Acl(request) = ready(c.read(&mut buf)).expect("read")
            else {
                unreachable!("expected the encrypted request");
            };
            assert_eq!(request.data(), &[3, 0, 4, 0, 2, 185, 0]);
            empty(&c);
            let h = ConnHandle::new(1);
            ready(c.write_acl_data(&acl(h, &[3, 0, 4, 0, 3, 247, 0]))).expect("reply");
            peer.rx(&tx(&radio));
            event(&c, EventKind::NumberOfCompletedPackets, &[1, 1, 0, 1, 0]);
            ready(Disconnect::new(h, DisconnectReason::RemoteUserTerminatedConn).exec(&c))
                .expect("stop");
            peer.rx(&tx(&radio));
            event(&c, EventKind::DisconnectionComplete, &[0, 1, 0, 0x16]);
            let trace = report.get().expect("handoff trace");
            assert!(trace.deferred_mtu);
            assert_eq!(trace.early_att, Some(2));
            assert_eq!(trace.early_signal, Some(0x12));
            assert_eq!(trace.rx_att, Some(2));
            assert_eq!(trace.tx_att, Some(3));
            assert!(trace.acknowledged);
            assert_eq!(trace.rx_signal, None);
        }

        #[test]
        fn pairing_and_bonded_reconnect_encrypt_att_and_only_credit_host_traffic() {
            let radio = SimulatedRadio::new();
            let c = controller(&radio);
            let mut peer = Peer::new();
            peer.set_pairing(crate::Pairing::OnRequest);
            peer.stack()
                .start(&[1, 2, 3, 4, 5, 0xc0], crate::Role::Peripheral);
            exchange_mtu(&radio, &c, &mut peer, 1);

            let stop = Disconnect::new(
                ConnHandle::new(1),
                DisconnectReason::RemoteUserTerminatedConn,
            );
            ready(stop.exec(&c)).expect("disconnect");
            peer.rx(&tx(&radio));
            peer.stack().event_end(64, true);
            event(&c, EventKind::DisconnectionComplete, &[0, 1, 0, 0x16]);
            exchange_mtu(&radio, &c, &mut peer, 2);
        }
    }
}

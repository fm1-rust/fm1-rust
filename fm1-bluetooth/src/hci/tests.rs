// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0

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
fn observer_never_promises_connections_or_acl_credits() {
    let radio = SimulatedRadio::new();
    let c = Controller::simulated(&radio).expect("available scanner");
    assert_eq!(
        ready(ReadBdAddr::new().exec(&c)).expect("address").raw(),
        &[0; 6]
    );
    let buffers = ready(LeReadBufferSize::new().exec(&c)).expect("buffers");
    assert_eq!(buffers.total_num_le_acl_data_packets, 0);
    assert!(matches!(
        ready(LeCreateConnCancel::new().exec(&c)),
        Err(cmd::Error::Hci(Status::UNKNOWN_CMD))
    ));
    let data = AclPacket::new(
        ConnHandle::new(1),
        AclPacketBoundary::FirstNonFlushable,
        AclBroadcastFlag::PointToPoint,
        &[0, 0, 4, 0],
    );
    assert_eq!(ready(c.write_acl_data(&data)), Err(Error::Unsupported));
}

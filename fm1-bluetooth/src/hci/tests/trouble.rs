// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Drive the TrouBLE runner, scanner, and both GATT roles against the simulated radio.

#[cfg(feature = "trouble")]
mod midi;
#[cfg(feature = "hci-pairing")]
mod pairing;
#[cfg(feature = "trouble-peripheral")]
mod peripheral;

use crate::hci::{Controller, SimulatedRadio};
use crate::midi::MIDI_SERVICE;
use alloc::{sync::Arc, task::Wake};
use bt_hci::param::{Error as HciError, LeAdvEventKind, Status};
use core::cell::Cell;
use core::pin::{Pin, pin};
use core::sync::atomic::{AtomicBool, Ordering};
use core::task::{Context, Poll, Waker};
use embassy_time::Duration;
use trouble_host::prelude::{
    AddrKind, Address, BleHostError, ConnectConfig, ConnectionEvent, DefaultPacketPool, Error,
    EventHandler, GattClient, HostResources, LeAdvReportsIter, RequestedConnParams, ScanConfig,
    Scanner,
};

// The GATT client arms a transaction timeout. Keep Embassy time frozen
// and drive completion with packets. Link supervision uses the radio clock.
struct Clock;

impl embassy_time_driver::Driver for Clock {
    fn now(&self) -> u64 {
        0
    }

    fn schedule_wake(&self, _at: u64, _waker: &Waker) {}
}

embassy_time_driver::time_driver_impl!(static CLOCK: Clock = Clock);

// A legacy advertiser can put the service UUID in ADV_IND and its complete
// name in SCAN_RSP. Both carry the same random address, least significant
// octet first. Use the wire bytes independently of the HCI encoder.
const ADV: &[u8] = b"\x40\x18\x31\x94\x48\x0e\x4c\xd0\x11\x07\
    \x00\xc7\xc4\x4e\xe3\x6c\x51\xa7\x33\x4b\xe8\xed\x5a\x0e\xb8\x03";
const RESPONSE: &[u8] = b"\x44\x1b\x31\x94\x48\x0e\x4c\xd0\x14\x09DJControl Mix Ultra";

// These ATT PDUs fit in a single 27-byte LL payload. Include the LL
// header, L2CAP length, and ATT channel ID in both directions.
#[cfg(any(feature = "trouble", feature = "trouble-peripheral"))]
fn att(body: &[u8]) -> alloc::vec::Vec<u8> {
    let len = u8::try_from(body.len()).expect("short ATT packet");
    let mut packet = alloc::vec![2, len.checked_add(4).expect("LL length"), len, 0, 4, 0];
    packet.extend_from_slice(body);
    packet
}

#[derive(Default)]
struct Reports(Cell<Option<LeAdvEventKind>>);

impl EventHandler for Reports {
    fn on_adv_reports(&self, reports: LeAdvReportsIter<'_>) {
        for report in reports {
            let report = report.expect("valid legacy HCI advertising report");
            assert_eq!(report.addr_kind, AddrKind::RANDOM);
            assert_eq!(report.addr.raw(), &ADV[2..8]);
            assert_eq!(report.rssi, 127); // Raw WL82 values have no dBm calibration.
            match report.event_kind {
                LeAdvEventKind::AdvInd => {
                    assert_eq!(report.data, &ADV[8..]);
                    assert_eq!(&report.data[2..], MIDI_SERVICE);
                }
                LeAdvEventKind::ScanRsp => assert_eq!(report.data, &RESPONSE[8..]),
                _ => unreachable!("unexpected event kind"),
            }
            assert_eq!(self.0.replace(Some(report.event_kind)), None);
        }
    }
}

#[derive(Default)]
pub(super) struct Notification(pub(super) AtomicBool);

impl Wake for Notification {
    fn wake(self: Arc<Self>) {
        self.0.store(true, Ordering::Relaxed);
    }
}

// Check for wakeups before driving the runner manually. Polling a task
// unconditionally can conceal a lost notification from a radio interrupt.
fn driver<'a, F: Future>(
    mut run: Pin<&'a mut F>,
    notification: &'a Arc<Notification>,
) -> impl FnMut() + 'a
where
    F::Output: core::fmt::Debug,
{
    let waker = Waker::from(Arc::clone(notification));
    move || {
        let result = run.as_mut().poll(&mut Context::from_waker(&waker));
        assert!(
            result.is_pending(),
            "runner exited unexpectedly: {result:?}"
        );
        notification.0.store(false, Ordering::Relaxed);
    }
}

#[test]
fn failed_stop_in_irq_wakes_and_terminates_runner_without_a_packet() {
    let radio = SimulatedRadio::new();
    let controller = Controller::simulated(&radio).expect("idle simulated radio");
    let mut resources = HostResources::<DefaultPacketPool, 1, 1, 0, 0>::new();
    let stack = trouble_host::new(controller, &mut resources).build();
    let mut runner = stack.runner();
    let mut run = pin!(runner.run());
    let notification = Arc::new(Notification::default());
    let waker = Waker::from(Arc::clone(&notification));
    let mut cx = Context::from_waker(&waker);
    assert!(run.as_mut().poll(&mut cx).is_pending());
    notification.0.store(false, Ordering::Relaxed);

    radio.fail_stop_in_irq();
    assert!(notification.0.load(Ordering::Relaxed));
    assert!(matches!(
        run.as_mut().poll(&mut cx),
        Poll::Ready(Err(BleHostError::Controller(crate::hci::Error::StopFailed)))
    ));
}

#[test]
fn discover_stop_and_restart() {
    let radio = SimulatedRadio::new();
    let controller = Controller::simulated(&radio).expect("idle simulated radio");
    let address = Address::random(controller.address());
    let mut resources = HostResources::<DefaultPacketPool, 1, 1, 0, 0>::new();
    let stack = trouble_host::new(controller, &mut resources)
        .set_random_address(address)
        .build();

    // The runner performs reset and host initialization on its first poll.
    let reports = Reports::default();
    let mut runner = stack.runner();
    let notification = Arc::new(Notification::default());
    let run = pin!(runner.run_with_handler(&reports));
    let mut drive = driver(run, &notification);
    drive();
    assert!(!radio.scanning());

    // All scan commands complete synchronously on the local controller.
    // Match the existing WL82 central's 37.5 ms window and 40 ms interval.
    let mut central = stack.central();
    let mut scanner = Scanner::new(&mut central);
    let config = ScanConfig {
        active: true,
        interval: Duration::from_millis(40),
        window: Duration::from_micros(37_500),
        ..ScanConfig::default()
    };
    let mut start = |params: &ScanConfig<'_>| {
        let mut cx = Context::from_waker(Waker::noop());
        let Poll::Ready(result) = pin!(scanner.scan(params)).poll(&mut cx) else {
            unreachable!("scan command stalled");
        };
        result
    };

    // The WL82 needs a gap between windows. TrouBLE cancels a rejected
    // scan through the runner before it can request another one.
    let continuous = ScanConfig {
        window: config.interval,
        ..config
    };
    assert!(matches!(
        start(&continuous),
        Err(BleHostError::BleHost(Error::Hci(HciError::UNSUPPORTED)))
    ));
    drive();
    assert!(!radio.scanning());

    let session = start(&config).expect("active legacy scan");
    assert!(radio.scanning());
    for (pdu, expected) in [
        (ADV, LeAdvEventKind::AdvInd),
        (RESPONSE, LeAdvEventKind::ScanRsp),
    ] {
        radio.advertisement(pdu, 0);
        assert!(notification.0.load(Ordering::Relaxed));
        drive();
        assert_eq!(reports.0.take(), Some(expected));
    }

    // Dropping the session requests cancellation. The runner issues the
    // disable command. A late interrupt must not reach either scan.
    drop(session);
    assert!(notification.0.load(Ordering::Relaxed));
    drive();
    assert!(!radio.scanning());
    radio.advertisement(RESPONSE, 0);
    assert!(!notification.0.load(Ordering::Relaxed));
    drive();
    assert_eq!(reports.0.take(), None);

    let session = start(&config).expect("restart active scan");
    assert!(radio.scanning());
    radio.advertisement(ADV, 0);
    assert!(notification.0.load(Ordering::Relaxed));
    drive();
    assert_eq!(reports.0.take(), Some(LeAdvEventKind::AdvInd));

    // The firmware awaits explicit cancellation between rounds. The stop
    // future must wait for the runner to disable the scan before returning.
    let mut stop = pin!(session.stop());
    let mut cx = Context::from_waker(Waker::noop());
    assert!(stop.as_mut().poll(&mut cx).is_pending());
    drive();
    assert!(stop.as_mut().poll(&mut cx).is_ready());
    assert!(!radio.scanning());
}

#[derive(Default)]
struct Completions(Cell<usize>);

impl EventHandler for Completions {
    fn on_packets_completed(&self, count: usize) {
        self.0.set(self.0.get().saturating_add(count));
    }
}

fn connect_config(peer: &Address) -> ConnectConfig<'_> {
    ConnectConfig {
        scan_config: ScanConfig {
            filter_accept_list: core::slice::from_ref(peer),
            interval: Duration::from_millis(40),
            window: Duration::from_micros(37_500),
            ..ScanConfig::default()
        },
        connect_params: RequestedConnParams {
            min_connection_interval: Duration::from_micros(11_250),
            max_connection_interval: Duration::from_micros(11_250),
            supervision_timeout: Duration::from_secs(2),
            ..RequestedConnParams::default()
        },
    }
}

#[test]
fn cancel_connect_exchange_mtu_and_reconnect() {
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

    let completed = Completions::default();
    let mut runner = stack.runner();
    let notification = Arc::new(Notification::default());
    let run = pin!(runner.run_with_handler(&completed));
    let mut drive = driver(run, &notification);
    let mut cx = Context::from_waker(Waker::noop());
    drive();

    // Dropping connect queues a cancellation. The runner issues the HCI
    // command and consumes its completion before the next attempt.
    {
        let mut attempt = pin!(central.connect(&config));
        assert!(attempt.as_mut().poll(&mut cx).is_pending());
        assert!(radio.connection_request().is_some());
    }
    drive();
    assert!(radio.connection_request().is_none());
    radio.central_connected(); // Late interrupt for the cancelled attempt.
    drive();
    assert!(stack.connections().next().is_none());

    // Reuse the single host slot with a different peer MTU the second time.
    for (mtu, reason) in [
        (64, Status::REMOTE_USER_TERMINATED_CONN),
        (96, Status::CONN_TIMEOUT),
    ] {
        let mut attempt = pin!(central.connect(&config));
        assert!(attempt.as_mut().poll(&mut cx).is_pending());
        let request = radio.connection_request().expect("CONNECT_IND");
        assert_eq!(&request[2..8], address.addr.raw());
        assert_eq!(&request[8..14], peer.addr.raw());
        assert_eq!(&request[24..30], &[9, 0, 0, 0, 200, 0]);
        radio.central_connected();
        radio.receive(&[1, 0]);
        radio.event_end(0, true, 11_250);
        assert!(notification.0.load(Ordering::Relaxed));
        drive();
        let Poll::Ready(result) = attempt.as_mut().poll(&mut cx) else {
            unreachable!("missing LE Connection Complete");
        };
        let conn = result.expect("direct connection");
        assert_eq!(conn.peer_address(), peer);
        assert_eq!(conn.params().conn_interval, Duration::from_micros(11_250));
        assert_eq!(conn.params().supervision_timeout, Duration::from_secs(2));
        assert_eq!(conn.att_mtu(), 23);

        // An LL_VERSION_IND has priority over the client's queued data.
        // Acknowledging control traffic must not give the host a credit.
        let mut client = pin!(GattClient::<_, _, 0>::new(&stack, &conn));
        assert!(client.as_mut().poll(&mut cx).is_pending());
        drive();
        let mut packet = [0; 257];
        let version = radio.transmit(&mut packet).expect("LL_VERSION_IND");
        assert_eq!(version.len(), 8);
        assert_eq!((version[0] & 3, version[2]), (3, 0x0c));
        radio.tx_acked();
        drive();
        assert_eq!(completed.0.get(), 0);

        // The 251-byte host buffer includes the four-byte L2CAP header.
        // Expect one header, the ATT request opcode, and a 247-byte MTU.
        let request = radio.transmit(&mut packet).expect("MTU request");
        assert_eq!(request[0] & 3, 2);
        assert_eq!(&request[1..], &[7, 3, 0, 4, 0, 2, 247, 0]);
        drive();
        assert_eq!(completed.0.get(), 0);
        radio.tx_acked();
        assert!(notification.0.load(Ordering::Relaxed));
        drive();
        assert_eq!(completed.0.take(), 1);

        // Split the ATT response between its opcode and its MTU.
        // The host must not complete the transaction on a partial value.
        radio.receive(&[2, 5, 3, 0, 4, 0, 3]);
        assert!(notification.0.load(Ordering::Relaxed));
        drive();
        assert!(client.as_mut().poll(&mut cx).is_pending());
        radio.receive(&[1, 2, mtu, 0]);
        assert!(notification.0.load(Ordering::Relaxed));
        drive();
        assert!(matches!(client.as_mut().poll(&mut cx), Poll::Ready(Ok(_))));
        assert_eq!(conn.att_mtu(), u16::from(mtu));

        if reason == Status::CONN_TIMEOUT {
            radio.event_end(1, false, 2_000_001);
        } else {
            radio.receive(&[3, 2, 2, 0x13]);
            radio.event_end(1, true, 11_250);
        }
        assert!(notification.0.load(Ordering::Relaxed));
        drive();
        assert!(!conn.is_connected());
        let Poll::Ready(ConnectionEvent::Disconnected { reason: reported }) =
            pin!(conn.next()).poll(&mut cx)
        else {
            unreachable!("missing Disconnection Complete");
        };
        assert_eq!(reported, reason);
        assert_eq!(completed.0.get(), 0);
    }
}

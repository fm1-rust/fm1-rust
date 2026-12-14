// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Drive the actual TrouBLE runner and scanner against the simulated radio.

use crate::hci::{Controller, SimulatedRadio};
use crate::midi::MIDI_SERVICE;
use alloc::{sync::Arc, task::Wake};
use bt_hci::param::{Error as HciError, LeAdvEventKind};
use core::cell::Cell;
use core::pin::pin;
use core::sync::atomic::{AtomicBool, Ordering};
use core::task::{Context, Poll, Waker};
use embassy_time::Duration;
use trouble_host::prelude::{
    AddrKind, Address, BleHostError, DefaultPacketPool, Error, EventHandler, HostResources,
    LeAdvReportsIter, ScanConfig, Scanner,
};

// The scanner links against Embassy time even when no timeout is requested.
// Stop each scan explicitly so this test never needs to advance the clock.
struct Clock;

impl embassy_time_driver::Driver for Clock {
    fn now(&self) -> u64 {
        0
    }

    fn schedule_wake(&self, _at: u64, _waker: &Waker) {
        unreachable!("scan must not depend on a timer");
    }
}

embassy_time_driver::time_driver_impl!(static CLOCK: Clock = Clock);

// A legacy advertiser can put the service UUID in ADV_IND and its complete
// name in SCAN_RSP. Both carry the same random address, least significant
// octet first. Use the wire bytes independently of the HCI encoder.
const ADV: &[u8] = b"\x40\x18\x31\x94\x48\x0e\x4c\xd0\x11\x07\
    \x00\xc7\xc4\x4e\xe3\x6c\x51\xa7\x33\x4b\xe8\xed\x5a\x0e\xb8\x03";
const RESPONSE: &[u8] = b"\x44\x1b\x31\x94\x48\x0e\x4c\xd0\x14\x09DJControl Mix Ultra";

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
struct Notification(AtomicBool);

impl Wake for Notification {
    fn wake(self: Arc<Self>) {
        self.0.store(true, Ordering::Relaxed);
    }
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
    // Use a real waker so polling by hand cannot conceal a lost notification.
    let reports = Reports::default();
    let mut runner = stack.runner();
    let mut run = pin!(runner.run_with_handler(&reports));
    let notification = Arc::new(Notification::default());
    let waker = Waker::from(Arc::clone(&notification));
    let mut drive = || {
        let result = run.as_mut().poll(&mut Context::from_waker(&waker));
        assert!(
            result.is_pending(),
            "runner exited unexpectedly: {result:?}"
        );
        notification.0.store(false, Ordering::Relaxed);
    };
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

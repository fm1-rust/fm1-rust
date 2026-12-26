//! Simulate the WL82 detector independently of the USB controller.
//! These tests check register sequences and timing, not cable voltages.

use super::{Board, Vec, with_chip};
use crate::{
    usb::{Attachment, LineState, UsbProbe, tests::USB},
    usb_midi::Identity,
};

// TIMER4 advances 1 ms on each read. The detector returns the control
// bits alongside the two inputs and the active-low D+ pull-down status.
const MS: u32 = 24_000;
const DETECTOR: u32 = 0x201;
const OPEN: u32 = DETECTOR | (1 << 15);
const DP: u32 = 1 << 17;
const DM: u32 = 1 << 16;

fn sample(probe: &mut UsbProbe, value: u32) -> Option<Attachment> {
    with_chip(|chip| chip.regs.insert(0x11800, value));
    probe.poll()
}

fn pending(probe: &mut UsbProbe, value: u32, ms: u32) {
    for _ in 0..ms {
        assert_eq!(sample(probe, value), None);
    }
}

fn change(probe: &mut UsbProbe, value: u32, expected: Attachment) {
    // With 1 ms between samples, 101 agreeing samples span 100 ms.
    pending(probe, value, 100);
    assert_eq!(sample(probe, value), Some(expected));
}

#[test]
fn warm_boot_and_cancellation_keep_the_sie_in_reset_and_preserve_dma_addresses() {
    let _usb = USB.lock().expect("exclusive port");
    let board = Board::init();
    for cancel in [true, false] {
        with_chip(|chip| {
            // Start with a different clock source, D+ asserted, and
            // an endpoint still pointing into the loader's workspace.
            chip.regs.insert(0x10010, 0x5aa5_ffff);
            chip.regs.insert(0x11800, 0x3d);
            chip.regs.insert(0x11804, 0x8012);
            chip.regs.insert(0x11818, 0x01c0_1230);
            chip.regs.insert(0x51000, 0x1640);
            chip.usb_trace = Some(Vec::new());
        });
        let mut probe = board.take_usb().expect("idle").probe();
        assert!(board.take_usb().is_none());
        pending(&mut probe, OPEN, 24);
        assert_eq!(probe.lines(), None);
        if cancel {
            drop(probe);
        } else {
            let port = crate::Cpu0::from(probe).into_inner().into_port();
            assert!(board.take_usb().is_none());
            drop(port);
        }
        with_chip(|chip| {
            let detach = [(0x11800, 0), (0x11804, 0), (0x51000, 0x0c)];
            let enable = [
                (0x10010, 0x5aa5_fffc),
                (0x11800, 0x1001),
                (0x51000, 0x663c),
                (0x11800, DETECTOR),
            ];
            let writes = chip.usb_trace.take().expect("USB trace");
            assert_eq!(writes, [&detach[..], &enable, &detach].concat());
            assert_eq!(chip.regs[&0x11818], 0x01c0_1230);
        });
        assert!(board.take_usb().is_some());
    }
}

#[test]
fn an_open_port_can_accept_either_peer_even_after_a_long_wait() {
    let _usb = USB.lock().expect("exclusive port");
    let board = Board::init();
    for (value, expected) in [
        (OPEN | DP, Attachment::FullSpeed),
        (DETECTOR, Attachment::HostPullDown),
    ] {
        let mut probe = board.take_usb().expect("idle").probe();
        // Keep the port open beyond a full 24 MHz TIMER4 wrap (~179 s).
        pending(&mut probe, OPEN, 180_000);
        assert_eq!(
            probe.lines(),
            Some(LineState {
                dp: false,
                dm: false,
                pull_down: false
            })
        );
        change(&mut probe, value, expected);
        pending(&mut probe, value, 200);
        assert_eq!(
            probe.lines(),
            Some(LineState {
                dp: value & DP != 0,
                dm: false,
                pull_down: value == DETECTOR
            })
        );
    }
}

#[test]
fn removal_and_reinsertion_each_require_a_fresh_stable_interval() {
    let _usb = USB.lock().expect("exclusive port");
    let mut probe = Board::init()
        .take_usb()
        .expect("idle")
        .probe_after(Attachment::FullSpeed);
    // Ignore the same drive and a 99 ms loss of its pull-up. A brief
    // return of D+ cancels all credit toward the next removal.
    pending(&mut probe, OPEN | DP, 500);
    pending(&mut probe, OPEN, 100);
    pending(&mut probe, OPEN | DP, 1);
    for _ in 0..2 {
        change(&mut probe, OPEN, Attachment::Detached);
        pending(&mut probe, OPEN, 200);
        change(&mut probe, OPEN | DP, Attachment::FullSpeed);
        pending(&mut probe, OPEN | DP, 200);
    }
}

#[test]
fn host_handoff_detects_a_computer_without_an_observed_open_interval() {
    let _usb = USB.lock().expect("exclusive port");
    let board = Board::init();
    let port = board.take_usb().expect("idle");
    // SAFETY: The fixture has no DMA master and this test owns USB0.
    let mut host = unsafe { port.into_storage_host() };
    // Model a cancelled session whose borrower never ran its destructor.
    // The host must stop the controller even in this case.
    core::mem::forget(host.embassy_port());
    with_chip(|chip| chip.regs.insert(0x11800, 0x25));
    let idle = host.into_port();
    with_chip(|chip| assert_eq!(chip.regs[&0x11800], 0));
    assert!(board.take_usb().is_none());

    let mut probe = idle.probe_after(Attachment::FullSpeed);
    pending(&mut probe, DETECTOR, 24);
    assert_eq!(probe.lines(), None);
    change(&mut probe, DETECTOR, Attachment::HostPullDown);
    pending(&mut probe, DETECTOR, 200);
    change(&mut probe, OPEN | DP, Attachment::FullSpeed);
    drop(probe);
    assert!(board.take_usb().is_some());
}

#[test]
fn pull_ups_take_precedence_over_the_pull_down_detector() {
    let _usb = USB.lock().expect("exclusive port");
    let board = Board::init();
    for (pins, expected) in [
        (DP, Attachment::FullSpeed),
        (DM, Attachment::LowSpeed),
        (DP | DM, Attachment::Unstable),
    ] {
        with_chip(|chip| chip.ticks = u32::MAX - 70 * MS);
        let mut probe = board.take_usb().expect("idle").probe();
        pending(&mut probe, DETECTOR | pins, 124);
        assert_eq!(sample(&mut probe, DETECTOR | pins), Some(expected));
    }
}

#[test]
fn a_change_or_long_gap_restarts_debounce() {
    let _usb = USB.lock().expect("exclusive port");
    let board = Board::init();
    for interruption in [OPEN, DETECTOR, OPEN | DM, OPEN | DP | DM, OPEN | DP] {
        let mut probe = board.take_usb().expect("idle").probe();
        pending(&mut probe, OPEN | DP, 124);
        if interruption == OPEN | DP {
            // Unchanged lines, but the next poll is 6 ms after the last.
            with_chip(|chip| chip.ticks = chip.ticks.wrapping_add(5 * MS));
        } else {
            pending(&mut probe, interruption, 1);
        }
        change(&mut probe, OPEN | DP, Attachment::FullSpeed);
    }
}

#[test]
fn an_unconfigured_midi_trial_can_return_the_same_port_for_a_late_drive() {
    let _usb = USB.lock().expect("exclusive port");
    let board = Board::init();
    let mut probe = board.take_usb().expect("idle").probe();
    pending(&mut probe, DETECTOR, 124);
    assert_eq!(sample(&mut probe, DETECTOR), Some(Attachment::HostPullDown));

    // A charger can look like a host but never sends SETUP. The fixture
    // leaves SIE commands unanswered so the device backs off after attach.
    let port = probe.into_port();
    let id = Identity {
        vendor_id: 0x1209,
        product_id: 1,
        manufacturer: "fm1-rust",
        product: "test",
    };
    // SAFETY: The host fixture has no DMA master. Only this test owns USB0.
    let mut midi = unsafe { port.assume_midi_dma() }.into_midi(id);
    for _ in 0..25 {
        midi.poll();
    }
    assert_eq!(midi.session(), None);
    assert_eq!(midi.status().retries, 1);
    let port = midi.into_port();
    assert!(board.take_usb().is_none());
    with_chip(|chip| assert_eq!(chip.regs[&0x11800], 0));
    let mut probe = port.probe();
    pending(&mut probe, OPEN, 1000);
    change(&mut probe, OPEN | DP, Attachment::FullSpeed);
}

#[test]
fn invalid_readback_cannot_fake_a_host_pull_down() {
    let _usb = USB.lock().expect("exclusive port");
    let board = Board::init();
    for bad in [0, 1, 0x200, DETECTOR | 4, u32::MAX] {
        let mut probe = board.take_usb().expect("idle").probe();
        pending(&mut probe, DETECTOR, 124);
        assert_eq!(sample(&mut probe, bad), Some(Attachment::Unstable));
        assert_eq!(probe.lines(), None);
        pending(&mut probe, bad, 10);
        change(&mut probe, DETECTOR, Attachment::HostPullDown);
    }
}

#[test]
fn detector_faults_cannot_remount_a_drive_that_never_left() {
    let _usb = USB.lock().expect("exclusive port");
    let mut probe = Board::init()
        .take_usb()
        .expect("idle")
        .probe_after(Attachment::FullSpeed);
    let drive = OPEN | DP;
    pending(&mut probe, drive, 125);

    // Invalid readback reports immediately. Both lines high must first
    // persist for a full debounce interval.
    for fault in [0, OPEN | DP | DM] {
        assert!(!probe.is_unstable());
        if fault == 0 {
            assert_eq!(sample(&mut probe, fault), Some(Attachment::Unstable));
        } else {
            change(&mut probe, fault, Attachment::Unstable);
        }
        assert!(probe.is_unstable());
        pending(&mut probe, 0, 1);

        // Recovery takes a full debounce interval. The previous drive
        // is still present, so no fresh FullSpeed edge may be emitted.
        pending(&mut probe, drive, 100);
        assert!(probe.is_unstable());
        pending(&mut probe, drive, 1);
        assert!(!probe.is_unstable());
        pending(&mut probe, drive, 125);
    }

    // An actual unplug and replug must still allow another mount.
    change(&mut probe, OPEN, Attachment::Detached);
    change(&mut probe, drive, Attachment::FullSpeed);
}

#[test]
fn a_fault_cancels_pending_removal_but_allows_a_direct_role_change() {
    let _usb = USB.lock().expect("exclusive port");
    let mut probe = Board::init()
        .take_usb()
        .expect("idle")
        .probe_after(Attachment::FullSpeed);
    pending(&mut probe, OPEN, 124);
    assert_eq!(sample(&mut probe, 0), Some(Attachment::Unstable));
    pending(&mut probe, OPEN, 100);
    assert!(probe.is_unstable());
    change(&mut probe, DETECTOR, Attachment::HostPullDown);
    assert!(!probe.is_unstable());
}

#[test]
fn a_stopped_timer_has_an_independent_poll_limit() {
    let _usb = USB.lock().expect("exclusive port");
    let mut probe = Board::init()
        .take_usb()
        .expect("idle")
        .probe_after(Attachment::FullSpeed);
    for n in 1..=1024 {
        with_chip(|chip| chip.ticks = chip.ticks.wrapping_sub(MS));
        assert_eq!(
            sample(&mut probe, OPEN | DP),
            (n == 1024).then_some(Attachment::Unstable)
        );
    }
    assert!(probe.is_unstable());
    pending(&mut probe, OPEN | DP, 125);
    assert!(!probe.is_unstable());
}

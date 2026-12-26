//! Check the USB0 detector with symbolic pad readings and TIMER4 counts.
//! The model supplies samples, with no assumptions about cable voltages.
#![expect(dead_code, reason = "Kani selects the hardware stubs by name.")]

use super::*;
use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

static PADS: AtomicU32 = AtomicU32::new(0);
static NOW: AtomicU32 = AtomicU32::new(0);

fn clock() -> u32 {
    NOW.load(Relaxed)
}

fn pads(addr: usize) -> u32 {
    if addr == super::super::CLOCK {
        return 3;
    }
    assert_eq!(addr, CON0);
    PADS.load(Relaxed)
}

fn ignore_write(_: usize, _: u32) {}

fn probe(previous: Attachment, since: u32) -> UsbProbe {
    // Start the probe early enough that the first sample at `since`
    // lands exactly on the end of the PHY settling interval.
    NOW.store(since.wrapping_sub(SETTLE), Relaxed);
    UsbPort(crate::Token::new()).probe_after(previous)
}

fn poll(probe: &mut UsbProbe, pins: u32, now: u32) -> Option<Attachment> {
    PADS.store(pins, Relaxed);
    NOW.store(now, Relaxed);
    probe.poll()
}

// Choose a physical observation independently on each call. A pull-up
// overrides CHKDPO, so allow either pull-down reading for both speeds.
fn peer() -> (u32, Attachment) {
    let detector = PHY_ON | PDCHKDP;
    let bias = if kani::any() { CHKDPO } else { 0 };
    match kani::any::<u8>() & 3 {
        0 => (detector | CHKDPO, Attachment::Detached),
        1 => (detector, Attachment::HostPullDown),
        2 => (detector | DP_SE | bias, Attachment::FullSpeed),
        _ => (detector | DM_SE | bias, Attachment::LowSpeed),
    }
}

#[kani::proof]
#[kani::stub(crate::registers::read, pads)]
#[kani::stub(crate::registers::write, ignore_write)]
#[kani::stub(crate::time::cycles, clock)]
fn attachment_debounce() {
    assert_eq!(MAX_GAP, 5 * MS);
    assert_eq!(DEBOUNCE, 100 * MS);
    let (_, previous) = peer();
    let (pins, candidate) = peer();
    kani::assume(previous != candidate);
    let since = kani::any::<u32>();
    let mut probe = probe(previous, since);
    assert_eq!(poll(&mut probe, pins, since), None);
    assert_eq!(probe.candidate, Some((candidate, since)));

    // Summarize any still-pending run of matching samples by its age.
    // Check one more poll at every possible nonzero gap. Express the
    // reference interval in 64 bits so TIMER4 wrap cannot affect it.
    let age = kani::any::<u32>();
    kani::assume(age < DEBOUNCE);
    probe.last = since.wrapping_add(age);
    let gap = kani::any::<u32>();
    kani::assume(gap > 0);
    let now = probe.last.wrapping_add(gap);
    let (pins, next) = peer();
    let elapsed = u64::from(age) + u64::from(gap);
    let continuous = next == candidate && gap <= MAX_GAP;
    let ready = continuous && elapsed >= u64::from(DEBOUNCE);

    // Only a continuous run can commit an edge. Every interruption
    // must also erase the old timestamp to protect the following poll.
    assert_eq!(poll(&mut probe, pins, now), ready.then_some(next));
    assert_eq!(probe.previous, if ready { next } else { previous });
    if ready || next == previous {
        assert!(probe.candidate.is_none());
    } else {
        let first = if continuous { since } else { now };
        assert_eq!(probe.candidate, Some((next, first)));
    }
    kani::cover!(ready && now < since && next == Attachment::Detached);
    kani::cover!(ready && gap == MAX_GAP && elapsed == u64::from(DEBOUNCE));
}

#[kani::proof]
#[kani::stub(crate::registers::read, pads)]
#[kani::stub(crate::registers::write, ignore_write)]
#[kani::stub(crate::time::cycles, clock)]
fn probe_fault_recovery() {
    let (pins, previous) = peer();
    let since = kani::any::<u32>();
    let mut probe = probe(previous, since);
    assert_eq!(poll(&mut probe, pins, since), None);

    // Jump to the last observation needed to report each fault. A
    // stopped clock cannot use elapsed time, only the poll count.
    let fault = kani::any::<u8>();
    let event = match fault {
        0 => {
            probe.stalled = 1023;
            poll(&mut probe, pins, since)
        }
        1 => {
            let high = PHY_ON | PDCHKDP | DM_SE | DP_SE;
            let start = since.wrapping_add(MS);
            assert_eq!(poll(&mut probe, high, start), None);
            let end = start.wrapping_add(DEBOUNCE);
            probe.last = end.wrapping_sub(MS);
            poll(&mut probe, high, end)
        }
        _ => {
            let bad = kani::any::<u32>();
            kani::assume(bad & (PHY_ON | PDCHKDP | USB_NRST) != (PHY_ON | PDCHKDP));
            poll(&mut probe, bad, since.wrapping_add(MS))
        }
    };
    assert_eq!(event, Some(Attachment::Unstable));
    assert!(probe.is_unstable() && probe.previous == previous);
    assert!(probe.candidate.is_none());

    // A second fault and then a full interval of healthy observations
    // must produce exactly one physical edge if the peer changed.
    let again = probe.last.wrapping_add(MS);
    assert_eq!(poll(&mut probe, 0, again), None);
    let (pins, next) = peer();
    let start = again.wrapping_add(MS);
    assert_eq!(poll(&mut probe, pins, start), None);
    assert!(probe.is_unstable());
    let end = start.wrapping_add(DEBOUNCE);
    probe.last = end.wrapping_sub(MS);
    assert_eq!(
        poll(&mut probe, pins, end),
        (next != previous).then_some(next)
    );
    assert!(!probe.is_unstable() && probe.previous == next);
    assert_eq!(poll(&mut probe, pins, end.wrapping_add(MS)), None);
    kani::cover!(previous == Attachment::FullSpeed && next == previous);
    kani::cover!(previous == Attachment::FullSpeed && next == Attachment::HostPullDown);
}

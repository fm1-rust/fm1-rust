//! One polled boundary. The selector and pending flags can change
//! independently between observations, including an entire DMA lap.

use super::{Alnk0, Tx};
use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

static STATUS: AtomicU32 = AtomicU32::new(0);
static CONTROL: AtomicU32 = AtomicU32::new(0);
static STEP: AtomicU32 = AtomicU32::new(0);

fn read(addr: usize) -> u32 {
    match (STEP.fetch_add(1, Relaxed), addr) {
        (0 | 5, 0x12e08) => STATUS.load(Relaxed),
        (2 | 4, 0x12e00) => CONTROL.load(Relaxed),
        _ => unreachable!("unexpected ALNK0 read"),
    }
}

fn write(addr: usize, value: u32) {
    assert_eq!(STEP.fetch_add(1, Relaxed), 3);
    assert_eq!(addr, 0x12e08);
    assert_eq!(value, (STATUS.load(Relaxed) >> 4) & 15);
}

#[kani::proof]
fn alnk0_observe_and_recheck() {
    let status: u32 = kani::any();
    let control: u32 = kani::any();
    STATUS.store(status, Relaxed);
    CONTROL.store(control, Relaxed);
    let mut tx = Tx(Alnk0::simulated(read, write));
    let event = tx.take_boundary(|| assert_eq!(STEP.fetch_add(1, Relaxed), 1));

    // Ignore low ACK bits, acknowledge all observed pending flags,
    // and never deliver auxiliary channels as audio events.
    assert_eq!(STEP.load(Relaxed), if status & 0xf0 == 0 { 1 } else { 4 });
    assert_eq!(event.is_some(), status & 0x80 != 0);
    if let Some(((), boundary)) = event {
        let active = usize::from(control & 0x8000 != 0);
        assert_eq!(usize::from(boundary.active()), active);
        assert_eq!(boundary.inactive(), 1 - active);

        let next: u32 = kani::any();
        let pending: u32 = kani::any();
        CONTROL.store(next, Relaxed);
        STATUS.store(pending, Relaxed);
        let changed = (control ^ next) & 0x8000 != 0;
        assert_eq!(tx.advanced(boundary), changed || pending & 0x80 != 0);
        assert_eq!(STEP.load(Relaxed), if changed { 5 } else { 6 });
    }
}

//! One suspended USB0 polling interval. The host tests drive full SETUP
//! sequences. Here we start at any attached milestone, inject one interrupt,
//! and model the pads and TIMER4. The model assumes successful SIE accesses,
//! a stationary frame counter during suspend, and no simultaneous transfers.
#![allow(dead_code, reason = "Kani selects the hardware stubs by name.")]

use super::*;
use crate::{
    Board,
    usb_midi::{controller as hw, fixtures},
};
use core::sync::atomic::{AtomicU8, AtomicU32, Ordering::Relaxed};

static FLAGS: AtomicU8 = AtomicU8::new(0);
static PADS: AtomicU32 = AtomicU32::new(0);
static LINES: AtomicU32 = AtomicU32::new(0);
static NOW: AtomicU32 = AtomicU32::new(0);

fn read_reg(addr: usize) -> u32 {
    match addr {
        0x13e08 => 1, // P33 busy during Board::init, no settling waits.
        IO => PADS.load(Relaxed),
        CON0 => LINES.load(Relaxed),
        _ => 0,
    }
}

fn write_reg(addr: usize, value: u32) {
    if addr == IO {
        PADS.store(value, Relaxed);
    }
}

fn read_sie(reg: u8) -> hw::Result<u8> {
    Ok(if reg == hw::INTR_USB {
        FLAGS.swap(0, Relaxed)
    } else {
        0
    })
}

fn now() -> u32 {
    NOW.load(Relaxed)
}

const ATTACHED: u32 = 0x164c;
const MS: u32 = Timers::CRYSTAL_HZ / 1000;

fn suspend(stage: EnumerationStage) -> MidiDevice {
    let mut midi = fixtures::device(Board::init().take_usb().expect("USB0"));
    // Skip only attachment and the control transfers leading to this
    // milestone. The normal service pass must consume SUSPEND and apply
    // the weak bias, independently of the displayed enumeration stage.
    midi.wait = None;
    midi.status.stage = stage;
    midi.interface.configured = stage == EnumerationStage::Configured;
    PADS.store(ATTACHED, Relaxed);
    FLAGS.store(hw::SUSPEND, Relaxed);
    assert!(!midi.poll_for_disconnect());
    assert!(midi.suspended);
    assert_eq!(PADS.load(Relaxed), ATTACHED | DMPU);
    midi
}

#[kani::proof]
#[kani::unwind(17)] // Board::init shifts 16 panel bits.
#[kani::stub(crate::registers::read, read_reg)]
#[kani::stub(crate::registers::write, write_reg)]
#[kani::stub(crate::usb::rd, read_sie)]
#[kani::stub(crate::time::cycles, now)]
fn disconnect_during_enumeration() {
    let stage = match kani::any::<u8>() {
        0 => EnumerationStage::Attached,
        1 => EnumerationStage::Reset,
        2 => EnumerationStage::Setup,
        3 => EnumerationStage::Addressed,
        _ => EnumerationStage::Configured,
    };
    let start: u32 = kani::any();
    NOW.store(start, Relaxed);
    let mut midi = suspend(stage);
    LINES.store(BOTH_HIGH, Relaxed);
    assert!(!midi.poll_for_disconnect());
    assert!(
        matches!(midi.unplug, Detector::High { since, last } if since == start && last == start)
    );

    // Summarize a run of high samples that has not yet fired. Use an
    // unwrapped sum for the expected duration, including when the next
    // TIMER4 sample crosses zero. A gap spans less than a counter period.
    let age: u32 = kani::any();
    let gap: u32 = kani::any();
    kani::assume(age < 100 * MS);
    let previous = start.wrapping_add(age);
    let next = previous.wrapping_add(gap);
    midi.unplug = Detector::High {
        since: start,
        last: previous,
    };
    NOW.store(next, Relaxed);
    let removed = midi.poll_for_disconnect();
    let duration = u64::from(age) + u64::from(gap);
    assert_eq!(removed, gap <= 5 * MS && duration >= u64::from(100 * MS));
    let expected = if gap > 5 * MS { next } else { start };
    assert!(
        matches!(midi.unplug, Detector::High { since, last } if since == expected && last == next)
    );
    kani::cover!(removed && next < start && stage == EnumerationStage::Reset);
    kani::cover!(removed && gap == 5 * MS && stage == EnumerationStage::Addressed);
}

#[kani::proof]
#[kani::unwind(17)]
#[kani::stub(crate::registers::read, read_reg)]
#[kani::stub(crate::registers::write, write_reg)]
#[kani::stub(crate::usb::rd, read_sie)]
#[kani::stub(crate::time::cycles, now)]
fn suspend_preserves_attachment() {
    let mut midi = suspend(EnumerationStage::Configured);
    // Even on the last sample before removal, a host still holding D-
    // low cancels the entire run. Sleeping alone never selects a role.
    let elapsed: u32 = kani::any();
    NOW.store(elapsed, Relaxed);
    let wait = kani::any::<bool>();
    if !wait {
        midi.unplug = Detector::High {
            since: elapsed.wrapping_sub(100 * MS),
            last: elapsed.wrapping_sub(MS),
        };
    }
    LINES.store(1 << 17, Relaxed);
    assert!(!midi.poll_for_disconnect());
    assert!(matches!(midi.unplug, Detector::Waiting));
    assert!(midi.session().is_none());

    FLAGS.store(hw::RESUME, Relaxed);
    assert!(!midi.poll_for_disconnect());
    assert!(midi.session().is_some());
    assert!(matches!(midi.unplug, Detector::Off));
    assert_eq!(PADS.load(Relaxed), ATTACHED);
    kani::cover!(wait && elapsed > 2 * Timers::CRYSTAL_HZ);
}

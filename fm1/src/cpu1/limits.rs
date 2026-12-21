//! Save the supervisor and user limits before release. Only the monitored
//! ROM entry changes them. They stay armed until CPU0 verifies the hold.

use crate::registers::{csync, read, write};
use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

// AC79 SDK wl82/csfr.h, q32DSP(1) words 0x34 through 0x39.
const EMU_CON: usize = 0x01ee_f2d0;
const EMU_MSG: usize = EMU_CON + 4;
const STACK: u32 = 1 << 3;
const BOUNDS: usize = EMU_CON + 8;

// Only CPU0 touches this snapshot, with interrupts masked. It must outlive
// start() for a persistent worker. No worker storage is reclaimed on stop.
static ENABLE: AtomicU32 = AtomicU32::new(0);
static SAVED: [AtomicU32; 4] = [const { AtomicU32::new(0) }; 4];

pub(super) fn record() -> usize {
    unsafe extern "C" {
        safe static fm1_cpu1_stack_record: u32;
    }
    fm1_cpu1_stack_record as usize
}

pub(super) fn save() {
    let base = record();
    if base == 0 {
        return;
    }
    // Invalidate the NOLOAD record before this launch. Only the stackless
    // exception handler can commit it by writing one to the last word.
    write(base.wrapping_add(7 * 4), 0);
    csync();
    ENABLE.store(read(EMU_CON) & STACK, Relaxed);
    for (i, slot) in SAVED.iter().enumerate() {
        slot.store(read(BOUNDS.wrapping_add(i << 2)), Relaxed);
    }
}

pub(super) fn restore() {
    if record() == 0 {
        return;
    }
    // Both banks must be stable before reenabling the monitor. Preserve
    // any unrelated EMU_CON changes made since the initial snapshot.
    write(EMU_CON, read(EMU_CON) & !STACK);
    csync();
    for (i, slot) in SAVED.iter().enumerate() {
        write(BOUNDS.wrapping_add(i << 2), slot.load(Relaxed));
    }
    csync();
    write(EMU_CON, (read(EMU_CON) & !STACK) | ENABLE.load(Relaxed));
    csync();
}

pub(super) fn fault() -> bool {
    record() != 0 && read(EMU_MSG) & STACK != 0
}

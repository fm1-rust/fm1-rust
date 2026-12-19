//! CPU0 holds CPU1 before reusing SRAM at startup or resetting the chip.
//! The reset prefix runs with interrupts masked on CPU0's private stack,
//! before the CRT initializes RAM. Keep that path independent of statics.

use crate::registers::{csync, read, write};
use core::{ffi::c_int, sync::atomic::AtomicU32};

// AC79 SDK wl82/csfr.h. See also pi32v2-isa docs/CPU1.md.
const C1_CON: usize = 0x01ee_e004;
const DBG_WR_EN: usize = 0x01ee_e240;
const DBG_MSG_CLR: usize = 0x01ee_e248;
const DBG_EN: usize = 0x01ee_e340;
const HOLD: u32 = 1 << 1;
const RUN: u32 = 1 << 3;
const BUS_CAUSES: u32 = 0x003f_0030;

// SAFETY: This is the sole definition of the atomic word in cpu1_state.h.
// The CRT clears it before use. CPU0 publishes the verified worker reply
// after startup and clears it only after confirming hold.
#[unsafe(export_name = "fm1_cpu1_live_reply")]
pub(crate) static LIVE_REPLY: AtomicU32 = AtomicU32::new(0);

// SAFETY: Implements the debug access entry in cpu1_state.h.
#[unsafe(export_name = "fm1_cpu1_debug_access")]
extern "C" fn debug_access(enabled: u32) {
    // Writing the key toggles access. A redundant write would undo it.
    if read(DBG_WR_EN) & 1 != enabled {
        write(DBG_WR_EN, 0xe7);
    }
    csync();
}

/// # Safety
/// Only CPU0 may call this, with interrupts masked and the peer's
/// resources reserved until it acknowledges hold.
// SAFETY: Implements the hold entry in cpu1_state.h with the same C ABI.
#[unsafe(export_name = "fm1_cpu1_try_hold")]
pub(crate) unsafe extern "C" fn try_hold() -> c_int {
    unsafe extern "C" {
        safe fn fm1_cpu1_hold_delay();
    }

    // A hold can raise a delayed bus fault. Mask just those causes and
    // preserve the incoming debug access and enable state.
    let access = read(DBG_WR_EN) & 1;
    debug_access(1);
    let debug = read(DBG_EN);
    write(DBG_EN, debug & !BUS_CAUSES);
    csync();

    write(C1_CON, read(C1_CON) | HOLD);
    write(C1_CON, read(C1_CON) & !RUN);
    csync();
    fm1_cpu1_hold_delay();
    write(DBG_MSG_CLR, BUS_CAUSES);
    csync();
    write(DBG_EN, debug);
    csync();
    debug_access(access);

    c_int::from(read(C1_CON) & (HOLD | RUN) == HOLD)
}

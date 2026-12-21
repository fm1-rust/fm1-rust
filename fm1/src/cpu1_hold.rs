//! CPU0 holds CPU1 before reusing SRAM at startup or resetting the chip.
//! The reset prefix runs with interrupts masked on CPU0's private stack,
//! before the CRT initializes RAM. Keep that path independent of statics.

#![cfg_attr(
    kani,
    allow(
        dead_code,
        reason = "Kani stubs and target-only callers are invisible to this lint."
    )
)]

use crate::registers::{csync, read, write};
use core::{ffi::c_int, sync::atomic::AtomicU32};

// AC79 SDK wl82/csfr.h. See also pi32v2-isa docs/CPU1.md.
pub(crate) const C1_CON: usize = 0x01ee_e004;
pub(crate) const DBG_WR_EN: usize = 0x01ee_e240;
pub(crate) const DBG_MSG_CLR: usize = 0x01ee_e248;
const DBG_EN: usize = 0x01ee_e340;
pub(crate) const HOLD: u32 = 1 << 1;
pub(crate) const RUN: u32 = 1 << 3;
const BUS_CAUSES: u32 = 0x003f_0030;

// SAFETY: This is the only definition of the linked worker status word.
// The CRT clears it before use. CPU0 publishes the verified worker reply
// after startup and clears it only after confirming hold.
#[unsafe(export_name = "fm1_cpu1_live_reply")]
pub(crate) static LIVE_REPLY: AtomicU32 = AtomicU32::new(0);

// SAFETY: The stack survey calls this unique entry with a u32 enable flag.
#[unsafe(export_name = "fm1_cpu1_debug_access")]
pub(crate) extern "C" fn debug_access(enabled: u32) {
    // Writing the key toggles access. A redundant write would undo it.
    if read(DBG_WR_EN) & 1 != enabled {
        write(DBG_WR_EN, 0xe7);
    }
    csync();
}

// A hold can interrupt a bus access. Save the debug state locally because
// the reset prefix runs before initialization of .data and .bss.
#[must_use = "keep bus faults masked through both writes and the final CSYNC"]
struct BusFaultMask {
    access: u32,
    enables: u32,
}

impl BusFaultMask {
    fn enter() -> Self {
        let access = read(DBG_WR_EN) & 1;
        debug_access(1);
        let enables = read(DBG_EN);
        write(DBG_EN, enables & !BUS_CAUSES);
        csync();
        Self { access, enables }
    }
}

impl Drop for BusFaultMask {
    fn drop(&mut self) {
        // Let delayed bus faults arrive before clearing only those causes
        // and restoring their enables. The assembly loop is independent of
        // TIMER4, which may not have started yet.
        fm1_cpu1_hold_delay();
        write(DBG_MSG_CLR, BUS_CAUSES);
        csync();
        write(DBG_EN, self.enables);
        csync();
        debug_access(self.access);
    }
}

// SAFETY: runtime/shim.S supplies a fixed delay with no preconditions.
unsafe extern "C" {
    safe fn fm1_cpu1_hold_delay();
}

/// Request a hold and return one only if CPU1 reports HOLD with RUN clear.
/// A failed readback must keep the reset prefix out of the CRT.
///
/// # Safety
/// Call on CPU0 with interrupts masked and exclusive access to the debug
/// registers. Keep the worker's storage reserved even after a successful hold.
// SAFETY: The reset and shutdown paths share this unique C ABI entry.
#[unsafe(export_name = "fm1_cpu1_try_hold")]
pub(crate) unsafe extern "C" fn try_hold() -> c_int {
    let mask = BusFaultMask::enter();

    // Request HOLD before clearing RUN. Use a fresh sample for the second
    // write so a refused or delayed HOLD is not replayed from the first.
    write(C1_CON, read(C1_CON) | HOLD);
    write(C1_CON, read(C1_CON) & !RUN);
    csync();
    drop(mask);

    c_int::from(read(C1_CON) & (HOLD | RUN) == HOLD)
}

#[cfg(kani)]
mod proofs {
    use super::*;
    use core::sync::atomic::Ordering::Relaxed;

    // Only the single CPU0 caller runs in this model. Check the sequence
    // against pi32v2-isa docs/CPU1.md, "Stop procedure, executed by CPU0".
    // Check all six barriers and the position of the assembly delay. Timing
    // is outside the model. Key writes toggle access without advancing STEP.
    static STEP: AtomicU32 = AtomicU32::new(0);
    static ACCESS: AtomicU32 = AtomicU32::new(0);
    static ENABLES: AtomicU32 = AtomicU32::new(0);
    static CONTROL: AtomicU32 = AtomicU32::new(0);

    fn sample(addr: usize) -> u32 {
        match (STEP.fetch_add(1, Relaxed), addr) {
            (0 | 1 | 16, DBG_WR_EN) => ACCESS.load(Relaxed),
            (3, DBG_EN) => ENABLES.load(Relaxed),
            (6 | 8 | 18, C1_CON) => {
                // Every read is independent. Hardware may ignore either write.
                let word = kani::any();
                CONTROL.store(word, Relaxed);
                word
            }
            _ => panic!("unexpected hold read"),
        }
    }

    fn store(addr: usize, value: u32) {
        if addr == DBG_WR_EN {
            assert_eq!(value, 0xe7);
            let old = ACCESS.fetch_xor(1, Relaxed) & 1;
            assert!(matches!((STEP.load(Relaxed), old), (2, 0) | (17, 1)));
            return;
        }

        // Compare both C1_CON writes with their respective samples.
        // Spell out the masks independently of the driver constants.
        assert_eq!(ACCESS.load(Relaxed) & 1, 1);
        match (STEP.fetch_add(1, Relaxed), addr) {
            (4, DBG_EN) => assert_eq!(value, ENABLES.load(Relaxed) & !0x003f_0030),
            (7, C1_CON) => assert_eq!(value, CONTROL.load(Relaxed) | 2),
            (9, C1_CON) => assert_eq!(value, CONTROL.load(Relaxed) & !8),
            (12, DBG_MSG_CLR) => assert_eq!(value, 0x003f_0030),
            (14, DBG_EN) => assert_eq!(value, ENABLES.load(Relaxed)),
            _ => panic!("unexpected hold write"),
        }
    }

    fn barrier() {
        assert!(matches!(
            STEP.fetch_add(1, Relaxed),
            2 | 5 | 10 | 13 | 15 | 17
        ));
    }

    extern "C" fn delay() {
        assert_eq!(STEP.fetch_add(1, Relaxed), 11);
    }

    #[kani::proof]
    #[kani::stub(crate::registers::read, sample)]
    #[kani::stub(crate::registers::write, store)]
    #[kani::stub(crate::registers::csync, barrier)]
    #[kani::stub(super::fm1_cpu1_hold_delay, delay)]
    fn cpu1_hold_sequence() {
        let access = kani::any();
        ACCESS.store(access, Relaxed);
        ENABLES.store(kani::any(), Relaxed);

        // SAFETY: All register operations are confined to this isolated model.
        let result = unsafe { try_hold() };
        assert_eq!(STEP.load(Relaxed), 19);
        assert_eq!(ACCESS.load(Relaxed), access);

        let state = CONTROL.load(Relaxed) & 0xa;
        assert_eq!(result, c_int::from(state == 2));
        kani::cover!(state == 2, "hold confirmed");
        kani::cover!(state == 0, "HOLD refused");
        kani::cover!(state == 0xa, "RUN stuck high");
    }
}

//! CPU0-only model. Model each peer sample independently, including a
//! changed context or reply after the first read. The linked tests check
//! the real hold sequence, ROM vectors, stack limits, and register ordering.

#![allow(dead_code, reason = "Kani invokes the hardware stubs by name.")]

use super::*;

static HOLDS: AtomicU32 = AtomicU32::new(0);
static VECTOR: AtomicU32 = AtomicU32::new(0);
static EXPECTED: AtomicU32 = AtomicU32::new(0);
static FIRST: AtomicU32 = AtomicU32::new(0);
static TIMER_WRITES: AtomicU32 = AtomicU32::new(0);

fn sample(addr: usize) -> u32 {
    if addr == EXCEPTION {
        VECTOR.load(Relaxed)
    } else {
        kani::any()
    }
}

fn store(addr: usize, value: u32) {
    // Count even a write of the previous value. Restoring the registers
    // after a temporary stop cannot restore the lost crystal cycles.
    if matches!(addr, T4_CON | T4_CNT | T4_PRD) {
        TIMER_WRITES.fetch_add(1, Relaxed);
    }
    if addr == EXCEPTION {
        VECTOR.store(value, Relaxed);
    }
}

extern "C" fn seed(word: u32) {
    let expected = response(word);
    assert_ne!(expected >> 31, 0);
    EXPECTED.store(expected, Relaxed);
}

fn first_reply(polls: u32) -> u32 {
    assert_eq!(polls, 1_000_000);
    FIRST.load(Relaxed)
}

extern "C" fn reply() -> u32 {
    kani::any()
}

fn context() -> bool {
    kani::any()
}

fn record() -> usize {
    // Exercise the monitored path, including all four saved bounds.
    0x01c0_0100
}

extern "C" fn confirmed() -> core::ffi::c_int {
    // The separate hold proof covers failed readback. Only successful
    // holds return control to the bootstrap.
    assert_eq!(HOLDS.swap(1, Relaxed), 0);
    1
}

#[kani::proof]
#[kani::unwind(34)]
#[kani::stub(crate::registers::read, sample)]
#[kani::stub(crate::registers::write, store)]
#[kani::stub(crate::cpu1_hold::try_hold, confirmed)]
#[kani::stub(super::fm1_cpu1_seed, seed)]
#[kani::stub(super::fm1_cpu1_reply, reply)]
#[kani::stub(super::wait_for_reply, first_reply)]
#[kani::stub(super::context_ok, context)]
#[kani::stub(super::limits::record, record)]
fn cpu1_boot_and_shutdown() {
    let persistent: u32 = kani::any();
    let board_clock = persistent != 0 && kani::any();
    let initial = kani::any();
    VECTOR.store(initial, Relaxed);
    FIRST.store(kani::any(), Relaxed);

    let result = if board_clock {
        // SAFETY: The model owns the registers and peer with a running
        // board clock and no cache mapping.
        unsafe { launch(Mode::BoardWorker) }
    } else {
        // SAFETY: The early model owns the peer and all registers, including TIMER4.
        unsafe { run(persistent) }
    };
    if result == BootStatus::Passed {
        assert_eq!(FIRST.load(Relaxed), EXPECTED.load(Relaxed));
    }
    if persistent != 0 && result == BootStatus::Passed {
        assert_eq!(HOLDS.load(Relaxed), 0);
        assert_eq!(LIVE_REPLY.load(Acquire), EXPECTED.load(Relaxed));
        kani::cover!(true, "persistent worker running");
    } else {
        assert_eq!(HOLDS.load(Relaxed), 1);
        assert_eq!(LIVE_REPLY.load(Acquire), 0);
        assert_eq!(VECTOR.load(Relaxed), initial);
        kani::cover!(result == BootStatus::Passed, "one-shot worker held");
        kani::cover!(result == BootStatus::WrongContext, "invalid stack rejected");
    }

    // SAFETY: The model still owns CPU0, including on failed startup.
    unsafe { stop() };
    assert_eq!(TIMER_WRITES.load(Relaxed), if board_clock { 0 } else { 5 });
    assert_eq!(HOLDS.load(Relaxed), 1);
    assert_eq!(LIVE_REPLY.load(Acquire), 0);
    assert_eq!(VECTOR.load(Relaxed), initial);
}

#[kani::proof]
#[kani::unwind(4)]
#[kani::stub(crate::registers::read, sample)]
#[kani::stub(super::fm1_cpu1_reply, reply)]
fn cpu1_poll_no_panic() {
    // Arbitrary timer values include wrap, a frozen timer, and expiry.
    // A reduced budget reaches the same exhaustion branch without
    // unrolling one million iterations.
    let _ = wait_for_reply(3);
}

//! CPU0-only model. Model each peer sample independently, including a
//! changed context or reply after the first read. The linked tests check
//! the real hold sequence, ROM vectors, stack limits, and register ordering.

#![allow(dead_code, reason = "Kani invokes the hardware stubs by name.")]

use super::*;

static HOLDS: AtomicU32 = AtomicU32::new(0);
static VECTOR: AtomicU32 = AtomicU32::new(0);
static EXPECTED: AtomicU32 = AtomicU32::new(0);
static FIRST: AtomicU32 = AtomicU32::new(0);

fn sample(addr: usize) -> u32 {
    if addr == EXCEPTION {
        VECTOR.load(Relaxed)
    } else {
        kani::any()
    }
}

fn store(addr: usize, value: u32) {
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
    let persistent = kani::any();
    let initial = kani::any();
    VECTOR.store(initial, Relaxed);
    FIRST.store(kani::any(), Relaxed);

    // SAFETY: The model owns the entire register and peer state.
    let result = unsafe { run(persistent) };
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

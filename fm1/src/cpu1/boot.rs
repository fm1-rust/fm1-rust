//! CPU0 side of the AC791N ROM handshake. See pi32v2-isa docs/CPU1.md
//! for the release sequence and the AC79 SDK wl82/csfr.h for the registers.

use super::{BootStatus, limits, response};
use crate::{
    cpu1_hold::{C1_CON, DBG_MSG_CLR, DBG_WR_EN, HOLD, LIVE_REPLY, RUN, debug_access, try_hold},
    registers::{bus_address, csync, read, with_interrupts_masked, write},
};
use core::sync::atomic::{
    AtomicU32,
    Ordering::{Acquire, Relaxed, Release},
};

const SYS_DIV: usize = 0x0001_0008;
const T4_CON: usize = 0x0001_0800;
const T4_CNT: usize = T4_CON + 4;
const T4_PRD: usize = T4_CON + 8;
const DBG_MSG: usize = 0x01ee_e244;
const C0_WR_LIMIT: usize = 0x01ee_e348;
const PC_LIMIT: usize = 0x01ee_e380;
const C1_IRQ_CFG: usize = 0x01ee_f300;
const C1_IRQ_CLEAR: usize = 0x01ee_f3a4;
const EXCEPTION: usize = 0x01c7_fe04; // shared vector 1
const BOOT_PC: usize = 0x01c7_fff8; // also CPU0 SOFT6, vector 126
const VECTOR_PROTECTION: u32 = 1 << 2;

// CPU0 publishes these with LIVE_REPLY. Its nonzero value means the worker
// still owns the exception vector and any installed stack limits.
static SAVED_VECTOR: AtomicU32 = AtomicU32::new(0);
static INITIAL_CAUSES: AtomicU32 = AtomicU32::new(0);

unsafe extern "C" {
    fn __fm1_cpu1_boot_entry();
    fn __fm1_cpu1_boot_exception();
    // These labels mark the exclusive ends of the stacks. The next byte
    // can belong to the painted supervisor stack or the writable fault record.
    static __fm1_cpu1_boot_usp: [u8; 0];
    static fm1_cpu1_sstack_top: [u8; 0];
    static mut fm1_cpu1_response: [u32; 8];
    fn fm1_cpu1_seed(challenge: u32);
    // The assembly reader issues CSYNC and reads one permanently reserved word.
    safe fn fm1_cpu1_reply() -> u32;
}

/// # Safety
/// CPU0 must own the debug registers with interrupts masked. This also
/// runs on the reset stack before RAM initialization, so use no statics.
// SAFETY: cpu1_entry.S calls this symbol before it can enter the CRT.
#[unsafe(export_name = "fm1_cpu1_hold")]
unsafe extern "C" fn hold() {
    // SAFETY: Both reset and terminal shutdown meet the hold contract.
    if unsafe { try_hold() } == 0 {
        // Reusing SRAM or restoring the vector with a running peer is unsafe.
        loop {
            core::hint::spin_loop();
        }
    }
}

pub(super) fn healthy() -> bool {
    let expected = LIVE_REPLY.load(Acquire);
    expected != 0
        && fm1_cpu1_reply() == expected
        && read(DBG_MSG) & !INITIAL_CAUSES.load(Relaxed) == 0
        && !limits::fault()
}

fn allow_vectors(protection: u32) {
    write(C0_WR_LIMIT, protection & !VECTOR_PROTECTION);
    csync();
}

/// # Safety
/// CPU0 owns terminal shutdown. No flash transaction can be active.
pub(super) unsafe fn stop() {
    with_interrupts_masked(|| {
        if LIVE_REPLY.load(Acquire) == 0 {
            return;
        }
        // SAFETY: CPU0 owns shutdown and has now masked interrupts.
        unsafe { hold() };
        limits::restore();
        let access = read(DBG_WR_EN) & 1;
        debug_access(1);
        let protection = read(C0_WR_LIMIT);
        allow_vectors(protection);
        write(EXCEPTION, SAVED_VECTOR.load(Relaxed));
        csync();
        write(C0_WR_LIMIT, protection);
        csync();
        debug_access(access);
        LIVE_REPLY.store(0, Release);
    });
}

fn context_ok() -> bool {
    // CPU1 publishes core, USP, active SP, and SSP before its first reply.
    // Read the fixed assembly scratch words only after the acquire barrier.
    let base = (&raw const fm1_cpu1_response).cast::<u32>();
    let user = bus_address(&raw const __fm1_cpu1_boot_usp);
    // SAFETY: Words 1..=4 are aligned, initialized before release, and
    // immutable after the expected reply. Only word 0 may still change.
    unsafe {
        base.wrapping_add(1).read_volatile() == 1
            && base.wrapping_add(2).read_volatile() == user
            && base.wrapping_add(3).read_volatile() == user
            && base.wrapping_add(4).read_volatile() == bus_address(&raw const fm1_cpu1_sstack_top)
    }
}

fn challenge(tick: u32) -> u32 {
    // response() rotates bit 24 into bit 31, outside the status code range.
    (tick ^ 0x7910_0000) | (1 << 24)
}

fn wait_for_reply(polls: u32) -> u32 {
    let start = read(T4_CNT);
    // 20 ms at 24 MHz, with a separate bound if TIMER4 stalls.
    for _ in 0..polls {
        if read(T4_CNT).wrapping_sub(start) >= 480_000 {
            break;
        }
        let reply = fm1_cpu1_reply();
        if reply != 0 {
            return reply;
        }
    }
    0
}

// Only the exact response can indicate success. A literal 1 from CPU1 is
// a wrong reply, even though Passed has that value in the CPU0 status ABI.
fn status(reply: u32, expected: u32, context_rejected: bool) -> BootStatus {
    match reply {
        0 => BootStatus::Timeout,
        2 => BootStatus::WrongContext,
        4 => BootStatus::Fault,
        word if word != expected || fm1_cpu1_reply() != word => BootStatus::WrongReply,
        _ if context_rejected || !context_ok() => BootStatus::WrongContext,
        _ => BootStatus::Passed,
    }
}

/// # Safety
/// Call once after CRT initialization on CPU0, with CPU1 held, interrupts
/// masked, and exclusive access to TIMER4, the vectors, and debug registers.
/// The terminal stack survey takes over these resources after board startup.
// SAFETY: The stack survey calls this same entry with a zero argument.
// The survey and linked firmware check both use the u32 status ABI.
#[unsafe(export_name = "fm1_cpu1_probe_run")]
#[inline(never)]
pub(super) unsafe extern "C" fn run(persistent: u32) -> BootStatus {
    let mode = if persistent == 0 {
        Mode::Probe
    } else {
        Mode::EarlyWorker
    };
    // SAFETY: Both modes inherit the caller's exclusive TIMER4 ownership.
    unsafe { launch(mode) }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Mode {
    Probe,
    EarlyWorker,
    BoardWorker,
}

/// # Safety
/// CPU0 owns the masked startup context, vectors, debug registers and
/// linked worker storage with CPU1 held. For BoardWorker the caller holds
/// the cache RAM port and borrows the running 24 MHz TIMER4. Otherwise
/// the caller owns TIMER4 exclusively, as required by `run`.
pub(super) unsafe fn launch(mode: Mode) -> BootStatus {
    for addr in (C1_IRQ_CFG..C1_IRQ_CFG + 32 * 4).step_by(4) {
        write(addr, 0);
    }
    write(C1_IRQ_CLEAR, 0xff);
    // The challenge uses a sample and the deadline uses a wrapping
    // difference. Neither needs a zero origin on the board clock.
    if mode != Mode::BoardWorker {
        write(T4_CON, 0x4000);
        write(T4_CNT, 0);
        write(T4_PRD, u32::MAX);
        write(T4_CON, 0x4009);
    }

    let access = read(DBG_WR_EN) & 1;
    debug_access(1);
    let pc: [u32; 4] = core::array::from_fn(|i| read(PC_LIMIT.wrapping_add(i << 2)));
    // Each PC window is a high/low pair. Walk the registers directly
    // so the target need not copy an address table onto the stack.
    for high in (PC_LIMIT..PC_LIMIT + 16).step_by(8) {
        write(high, u32::MAX);
        write(high.wrapping_add(4), 0);
    }
    let protection = read(C0_WR_LIMIT);
    allow_vectors(protection);
    let vector = read(EXCEPTION);
    let entry = read(BOOT_PC);
    let divider = read(SYS_DIV);
    let causes = read(DBG_MSG);
    write(
        EXCEPTION,
        bus_address(__fm1_cpu1_boot_exception as *const ()),
    );
    write(BOOT_PC, bus_address(__fm1_cpu1_boot_entry as *const ()));
    let seed = challenge(read(T4_CNT));
    let expected = response(seed);
    // SAFETY: CPU1 is held and CPU0 owns both mailbox lines until release.
    unsafe { fm1_cpu1_seed(seed) };
    limits::save();
    write(SYS_DIV, divider | 8);
    csync();
    write(C1_CON, read(C1_CON) | RUN);
    write(C1_CON, read(C1_CON) & !HOLD);
    csync();

    let reply = wait_for_reply(1_000_000);
    csync(); // Acquire the context samples before examining them.
    let mut faults = read(DBG_MSG) & !causes;
    let stack_fault = limits::fault();
    let candidate = mode != Mode::Probe && faults == 0 && !stack_fault && reply == expected;
    let keep = candidate && context_ok();
    if keep {
        SAVED_VECTOR.store(vector, Relaxed);
        INITIAL_CAUSES.store(causes, Relaxed);
        LIVE_REPLY.store(expected, Release);
    } else {
        // SAFETY: Still in exclusive CPU0 startup with interrupts masked.
        unsafe { hold() };
        limits::restore();
    }

    // The ROM may have closed debug access. Reopen it before restoring
    // protected state, and clear only the new causes observed during boot.
    debug_access(1);
    allow_vectors(protection);
    faults |= read(DBG_MSG) & !causes;
    write(DBG_MSG_CLR, faults);
    write(SYS_DIV, divider);
    write(BOOT_PC, entry);
    if !keep {
        write(EXCEPTION, vector);
    }
    csync();
    write(C0_WR_LIMIT, protection);
    for (i, value) in pc.iter().enumerate() {
        write(PC_LIMIT.wrapping_add(i << 2), *value);
    }
    csync();
    debug_access(access);
    if mode != Mode::BoardWorker {
        write(T4_CON, 0x4000);
    }

    let result = if faults != 0 || stack_fault || (keep && !healthy()) {
        BootStatus::Fault
    } else {
        // A transient bad stack sample already forced a hold. A good
        // reread must never turn a stopped persistent worker into Passed.
        status(reply, expected, candidate && !keep)
    };
    if keep && result != BootStatus::Passed {
        // SAFETY: A late failure after publication still belongs to CPU0 boot.
        unsafe { stop() };
    }
    result
}

#[cfg(kani)]
mod proofs;

//! AC791N WND3 shot. CPU0 owns USB0 from the unacknowledged GO SETUP
//! through reset. Vector 1 can take over permanently at any instruction.
//! The comparator and fault bits follow WL82 asm/csfr.h and cpu/wl82/debug.c.
//! Whether the comparator suppresses writes is what the experiment measures.
//!
//! `run` and the non-returning exception handler share the bench contract
//! of `UsbPort::into_window_probe`. No Rust references into the DMA arena
//! or the retained record survive a handoff. Only CPU0 touches the record.
//! Its aligned words are outside the RAM region in fm1.ld. The next boot
//! can read them through `page` before accepting another GO.

use super::capture::{ARENA, HEADER, NONE, Trial, checksum};
use crate::{
    cpu1_hold::{C1_CON, DBG_MSG_CLR, DBG_WR_EN, HOLD, RUN, debug_access},
    registers::{bus_address, csync, read, ssync, write},
    time::{Timers, cycles},
    usb::{self, CON0, CON1, COUNT, CSR0, EP0_ADR, EP1_RX, INDEX, RXCSR},
};
use core::sync::atomic::{
    AtomicBool, AtomicU32,
    Ordering::{Acquire, Relaxed, Release},
};

// SAFETY: usb_window_entry.S supplies the terminal vector, whose address
// alone is used here. The IRQ functions follow the word ABI in shim.S.
#[link(name = "fm1_window", kind = "static")]
unsafe extern "C" {
    fn fm1_window_exception() -> !;
    fn fm1_irq_save() -> u32;
    fn fm1_set_icfg(value: u32);
}

const DBG: usize = 0x01ee_e000;
const MSG: usize = DBG + 4 * 0x91;
const SLOT: usize = 7;
const BIT: u32 = 1 << SLOT;
const HIGH: usize = DBG + 4 * (0xa0 + SLOT);
const LOW: usize = DBG + 4 * (0xb0 + SLOT);
const ID: usize = DBG + 4 * (0xc0 + SLOT);
const C0_LIM: usize = DBG + 4 * 0xd2;
const C1_LIM: usize = DBG + 4 * 0xd3;
const LIMIT: usize = DBG + 4 * 0xd4;
const ALLOW: usize = DBG + 4 * 0xd5;
const OUTERR: usize = DBG + 4 * 0xd6;
const FUSB: u32 = 0x81;
const RANGE_FAULT: u32 = 4;
const VECTOR: usize = 0x01c7_fe04;
const IRQ0: usize = 0x01ee_f100;
const IRQ7: usize = IRQ0 + 4 * 7;
const TIMER5_ENABLE: u32 = 1 << 28; // source 63, register word 7

// The CRT and stacks end before the retained record at 0x01c7_c000.
// Firmware and host agree on 32 little-endian words followed by 8 KiB.
const RECORD: usize = 0x01c7_c000;
const _: () = assert!(RECORD + HEADER + ARENA == 0x01c7_e080);
const MAGIC: u32 = u32::from_le_bytes(*b"WND3");

#[rustfmt::skip] // Eight words per row, two rows per USB page.
#[repr(usize)]
enum Field {
    Tag, Token, Case, Result, Dest, Cut, Fill, First,
    AtCut, Last, Cause, Slots, Master, Wid, Trapped, Emu,
    Low, High, Device, LimitMask, AllowMask, OutMask, DbgEnable, InitialMsg,
    Bus, Count, ArenaBase, Csr0, Rxcsr, StartedGo, Elapsed, Hash,
}
use Field::*;
const _: () = assert!((Hash as usize + 1) * 4 == HEADER);

impl Field {
    fn get(self) -> u32 {
        read(RECORD.wrapping_add((self as usize) << 2))
    }
    fn set(self, word: u32) {
        write(RECORD.wrapping_add((self as usize) << 2), word);
    }
}

#[repr(C, align(64))]
struct Arena([u8; ARENA]);
static mut DMA: Arena = Arena([0; ARENA]);

// A terminal interrupt has no access to locals in the interrupted frame.
// Publish each group before modifying the hardware it describes. Only
// CPU0 accesses this snapshot, which remains reserved until reset.
static START: AtomicU32 = AtomicU32::new(0);
static ACQUIRING: AtomicBool = AtomicBool::new(false);
static ACCESS: AtomicU32 = AtomicU32::new(0);
static HAVE_VECTOR: AtomicBool = AtomicBool::new(false);
static OLD_VECTOR: AtomicU32 = AtomicU32::new(0);
static HAVE_IRQS: AtomicBool = AtomicBool::new(false);
static OLD_IRQ0: AtomicU32 = AtomicU32::new(0);
static OLD_IRQ7: AtomicU32 = AtomicU32::new(0);
static CHANGED_SLOT: AtomicBool = AtomicBool::new(false);
static OLD_HIGH: AtomicU32 = AtomicU32::new(0);
static OLD_LOW: AtomicU32 = AtomicU32::new(0);
static OLD_ID: AtomicU32 = AtomicU32::new(0);

/// # Safety
/// CPU0 owns the retained record before GO and index is below PAGES.
pub(super) unsafe fn page(index: u16) -> [u8; 64] {
    let mut out = [0; 64];
    if Tag.get() == MAGIC {
        let start = RECORD.wrapping_add(usize::from(index) << 6);
        for (i, byte) in out.iter_mut().enumerate() {
            // SAFETY: All 64 bytes are within the requested page of retained
            // SRAM, outside Rust allocations. No capture can run concurrently.
            *byte = unsafe {
                core::ptr::without_provenance::<u8>(start.wrapping_add(i)).read_volatile()
            };
        }
    }
    out
}

fn vector(address: u32) {
    // The bootloader can protect the vector table with CPU0 slot 2.
    let old = read(C0_LIM);
    write(C0_LIM, old & !4);
    csync();
    write(VECTOR, address);
    csync();
    write(C0_LIM, old);
    csync();
}

// Keep the SIE transaction out of line (Felucca BSP issue 14). This
// terminal path must also bound each wait if TIMER4 stops counting.
#[inline(never)]
fn sie(command: u32) -> u32 {
    write(CON1, command);
    csync();
    let since = cycles();
    for _ in 0..50_000 {
        let v = read(CON1);
        if v & 0x8000 != 0 {
            return v & 255;
        }
        if cycles().wrapping_sub(since) >= Timers::CRYSTAL_HZ / 10_000 {
            break;
        }
    }
    NONE
}

fn rd(reg: u8) -> u32 {
    sie(0x4000 | u32::from(reg) << 8)
}

fn wr(reg: u8, value: u8) -> u32 {
    sie(u32::from(reg) << 8 | u32::from(value))
}

fn until(start: u32, span: u32) -> bool {
    (0..90_000_000).any(|_| cycles().wrapping_sub(start) >= span)
}

fn capture_cause() {
    Cause.set(read(MSG));
    Slots.set(read(DBG + 4 * 0xda));
    Master.set(read(DBG + 4 * 0xdb));
    Wid.set(read(DBG + 4 * 0xde));
    Emu.set(read(0x01ee_f0d4));
}

fn reboot() -> ! {
    // Clear the download request. The next boot displays the frozen record.
    for i in 0..4usize {
        write(0x01c7_fd80usize.wrapping_add(i << 2), 0);
    }
    crate::reset_cores()
}

fn restore() -> ! {
    if HAVE_VECTOR.load(Acquire) {
        debug_access(1);
    }
    if CHANGED_SLOT.load(Acquire) {
        write(LIMIT, read(LIMIT) & !BIT);
        csync();
        write(ALLOW, read(ALLOW) & !BIT);
        write(OUTERR, read(OUTERR) & !BIT);
        write(HIGH, OLD_HIGH.load(Relaxed));
        write(LOW, OLD_LOW.load(Relaxed));
        write(ID, OLD_ID.load(Relaxed));
        if read(MSG) & RANGE_FAULT != 0 {
            write(DBG_MSG_CLR, RANGE_FAULT);
        }
        csync();
    }
    if HAVE_IRQS.load(Acquire) {
        write(IRQ0, OLD_IRQ0.load(Relaxed));
        write(IRQ7, OLD_IRQ7.load(Relaxed));
        csync();
    }
    if HAVE_VECTOR.load(Acquire) {
        vector(OLD_VECTOR.load(Relaxed));
        debug_access(ACCESS.load(Relaxed));
    }
    reboot()
}

fn finish(mut result: u32) -> ! {
    // Even on a fault, leave the receiver alone until the common deadline.
    if ACQUIRING.load(Acquire) && !until(START.load(Relaxed), Timers::CRYSTAL_HZ) {
        result = 5;
    }
    // SAFETY: Both the original shot and its terminal vector own CPU0
    // through reset. Neither restores execution of the interrupted frame.
    unsafe { fm1_irq_save() };
    ACQUIRING.store(false, Release);
    Elapsed.set(cycles().wrapping_sub(START.load(Relaxed)));
    if Trapped.get() == 0 {
        capture_cause();
    }
    Low.set(read(LOW));
    High.set(read(HIGH));
    Device.set(read(ID));
    LimitMask.set(read(LIMIT));
    AllowMask.set(read(ALLOW));
    OutMask.set(read(OUTERR));
    DbgEnable.set(read(DBG + 4 * 0xd0));
    Bus.set(rd(6));
    let trial = Trial::new(Case.get().to_le_bytes()[0]);
    if result < 0x10 {
        if wr(INDEX, 0) != NONE {
            Csr0.set(rd(CSR0));
        }
        if trial.ep0 {
            Count.set(rd(COUNT));
        } else if wr(INDEX, 1) != NONE {
            Rxcsr.set(rd(RXCSR));
            let lo = rd(COUNT);
            let hi = rd(COUNT + 1);
            if lo != NONE && hi != NONE {
                Count.set(lo | hi << 8);
            }
        }
    }

    // Gate all endpoint DMA and detach. The isolated bench guarantees a
    // complete drain within 10 ms, independently of the comparator.
    write(CON0, read(CON0) | 0x1f << 19);
    csync();
    usb::detach();
    csync();
    let drained = until(cycles(), Timers::CRYSTAL_HZ / 100);
    if !drained {
        result = 5;
    }
    ssync();
    let (first, at_cut, last) = trial.freeze(
        drained,
        |i| {
            // SAFETY: freeze passes i in 0..ARENA only after the gate,
            // detach, bench-guaranteed drain, and SSYNC. These initialized
            // bytes belong to the permanent static. CPU0 has no aliases in
            // use, and USB0 stays detached through reset.
            unsafe {
                (&raw const DMA)
                    .cast::<u8>()
                    .wrapping_add(i)
                    .read_volatile()
            }
        },
        |i, byte| {
            // SAFETY: i is in 0..ARENA. The reserved record is disjoint
            // from the DMA allocation, and CPU0 is its only writer.
            unsafe {
                core::ptr::without_provenance_mut::<u8>(RECORD + HEADER)
                    .wrapping_add(i)
                    .write_volatile(byte)
            };
        },
    );
    First.set(first);
    AtCut.set(at_cut);
    Last.set(last);
    Result.set(result);
    Hash.set(checksum(|i| {
        // SAFETY: Only initialized header and frozen arena bytes inside
        // the reserved record are read, before publishing the tag.
        unsafe {
            core::ptr::without_provenance::<u8>(RECORD)
                .wrapping_add(i)
                .read_volatile()
        }
    }));
    csync();
    Tag.set(MAGIC);
    csync();
    restore()
}

fn checked(status: u32, reg: usize, expected: u32, mask: u32) {
    let actual = read(reg);
    if (actual ^ expected) & mask != 0 {
        // A failed readback has no stimulus. Keep the wire layout and
        // report address, requested word and observed word instead.
        Count.set(bus_address(core::ptr::without_provenance::<u32>(reg)));
        Csr0.set(expected);
        Rxcsr.set(actual);
        finish(status);
    }
}

fn install_exception() {
    debug_access(1);
    OLD_VECTOR.store(read(VECTOR), Relaxed);
    HAVE_VECTOR.store(true, Release);
    let handler = bus_address(fm1_window_exception as *const ());
    vector(handler);
    checked(0x10, VECTOR, handler, NONE);
    // Rearm only after the terminal handler is installed.
    write(DBG + 4 * 0xd1, read(DBG + 4 * 0xd1) | (1 << 17) | (1 << 18));
    csync();

    // TIMER5 is the only regular source. Request priority 7 for vector 1,
    // whose nibble can read zero on silicon. TIMER4 also ends the shot.
    let irq0 = read(IRQ0);
    let irq7 = read(IRQ7);
    OLD_IRQ0.store(irq0, Relaxed);
    OLD_IRQ7.store(irq7, Relaxed);
    HAVE_IRQS.store(true, Release);
    let tick = irq7 & !TIMER5_ENABLE;
    write(IRQ7, tick);
    write(IRQ0, irq0 | 0xf0);
    csync();
    checked(0x11, IRQ7, tick, TIMER5_ENABLE);
}

fn enable_slot(dest: u32, cut: u32) {
    OLD_HIGH.store(read(HIGH), Relaxed);
    OLD_LOW.store(read(LOW), Relaxed);
    OLD_ID.store(read(ID), Relaxed);
    CHANGED_SLOT.store(true, Release);
    // Test the hypothesis that HIGH names the last permitted byte.
    let high = dest.wrapping_add(cut).wrapping_sub(1);
    write(HIGH, high);
    write(LOW, dest);
    write(ID, FUSB);
    let allow = read(ALLOW) | BIT;
    let errors = read(OUTERR) | BIT;
    write(ALLOW, allow);
    write(OUTERR, errors);
    csync();
    let limits = read(LIMIT) | BIT;
    write(LIMIT, limits);
    csync();
    // Preserve within-beat rounding in the raw readback for the host.
    checked(0x15, LOW, dest, NONE);
    checked(0x16, HIGH, high, !7);
    checked(0x17, ID, FUSB, NONE);
    checked(0x18, ALLOW, allow, BIT);
    checked(0x19, OUTERR, errors, BIT);
    checked(0x1a, LIMIT, limits, BIT);
}

/// # Safety
/// Enter only through the CPU0 terminal vector installed by this shot.
/// The handler inherits the bench exclusions and must never resume the caller.
// SAFETY: usb_window_entry.S jumps here with interrupts masked on CPU0.
// This is its only definition, with no arguments or return value.
#[unsafe(no_mangle)]
unsafe extern "C" fn fm1_window_fault() -> ! {
    if Trapped.get() != 0 {
        // A nested exception leaves the evidence uncommitted.
        Tag.set(0);
        csync();
        reboot();
    }
    Trapped.set(1);
    capture_cause();
    finish(if ACQUIRING.load(Acquire) { 1 } else { 4 })
}

/// # Safety
/// The caller holds USB0 at the copied, unacknowledged GO SETUP on EP0.
/// The isolated fixture, CPU0, vector, timer, slot and DMA obligations of
/// `UsbPort::into_window_probe` apply until reset, including on faults.
pub(super) unsafe fn run(case: u8, token: u16) -> ! {
    // SAFETY: This shot takes over CPU0 through reset. TIMER4 does not
    // need IRQs, and the guarded path masks TIMER5 before reopening them.
    unsafe { fm1_irq_save() };
    for i in 0..HEADER / 4 {
        write(RECORD.wrapping_add(i << 2), 0);
    }
    let trial = Trial::new(case);
    let arena = (&raw mut DMA).cast::<u8>();
    let dest = bus_address(arena.wrapping_add(trial.prefix));
    Token.set(u32::from(token));
    Case.set(u32::from(case));
    Dest.set(dest);
    Cut.set(trial.cut);
    Fill.set(u32::from(trial.fill));
    ArenaBase.set(bus_address(arena));
    for field in [First, Last, Bus, Count, Csr0, Rxcsr] {
        field.set(NONE);
    }
    ACCESS.store(read(DBG_WR_EN) & 1, Relaxed);
    InitialMsg.set(read(MSG));
    START.store(cycles(), Relaxed);
    // Never steal a CPU, peripheral or pending slot, even for controls.
    if (read(C0_LIM) | read(C1_LIM) | read(LIMIT) | read(ALLOW) | read(OUTERR)) & BIT != 0 {
        finish(2);
    }
    if read(MSG) & RANGE_FAULT != 0 {
        finish(6);
    }
    if read(C1_CON) & (RUN | HOLD) == RUN {
        finish(7);
    }
    write(CON0, read(CON0) | (1 << 20));
    csync();
    for i in 0..ARENA {
        // SAFETY: This dedicated, aligned arena has not been advertised
        // for DMA in this boot. The sole CPU0 owner writes every byte.
        unsafe { arena.wrapping_add(i).write_volatile(trial.fill) };
    }
    csync();
    if trial.guarded {
        install_exception();
    }
    // EP1 is gated and EP0's GO has no OUT stage. The destination
    // registers are write-only. Delivery controls test the actual bytes.
    // Both prefixes leave at least 8064 bytes in this static. The bench
    // bounds all traffic including trailers to the remaining space.
    write(if trial.ep0 { EP0_ADR } else { EP1_RX }, dest);
    csync();
    if trial.guarded {
        enable_slot(dest, trial.cut);
    }
    if !trial.ep0 {
        write(CON0, read(CON0) & !(1 << 20));
    }
    csync();
    START.store(cycles(), Relaxed);
    ACQUIRING.store(true, Release);
    if trial.guarded {
        // SAFETY: TIMER5 is masked and only the terminal exception can
        // run. Its snapshot is published before the gates open.
        unsafe { fm1_set_icfg(0x300) };
    }
    // Release exactly one host transfer with GO's status IN.
    StartedGo.set(1);
    if wr(CSR0, 0x48) == NONE {
        finish(4);
    }
    finish(1)
}

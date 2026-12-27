//! SRAM-only SPI NOR transactions for AC791N. CPU0 borrows the flash pins
//! from SFC. Between disabling and restoring SFC, even an out-of-line Rust
//! helper or a lookup table in flash would stall the CPU. The firmware
//! checks inspect relocations and execute the linked code with XIP absent.

use super::{Op, PAGE, peer::Peer};
use crate::cpu1_hold::{C1_CON, HOLD, LIVE_REPLY, RUN};
use core::{
    arch::{asm, naked_asm},
    sync::atomic::{AtomicU32, Ordering::SeqCst, fence},
};

const SRAM: core::ops::Range<usize> = 0x01c0_0000..0x01c8_0000;
// The SRAM bank is a naturally aligned power of two. Clearing its 19
// offset bits gives the base for any address in the bank, including SP.
const BANK_MASK: usize = !(SRAM.end - SRAM.start - 1);
const _: () =
    assert!((SRAM.end - SRAM.start).is_power_of_two() && SRAM.start & BANK_MASK == SRAM.start);
const REQUEST: u32 = 0x5041_524b;
const ACK: u32 = 0x4143_4b31;

#[repr(C, align(32))]
struct Word(AtomicU32);

// SAFETY: Unique linked symbols for the flash rendezvous. The CRT zeroes
// these separate SRAM lines before CPU1 can observe them. CPU0 owns the
// request and CPU1 alone publishes acknowledgments while parked in SRAM.
#[unsafe(export_name = "fm1_storage_park_request")]
static REQUEST_WORD: Word = Word(AtomicU32::new(0));
// SAFETY: As above. Every access is a native aligned atomic word.
#[unsafe(export_name = "fm1_storage_park_ack")]
static ACK_WORD: Word = Word(AtomicU32::new(0));

#[inline(always)]
fn publish(word: &Word, value: u32) {
    word.0.store(value, SeqCst);
    // On pi32v2 this emits CSYNC. Order the store before the following
    // load even when CPU0 retries immediately after timing out.
    fence(SeqCst);
}

#[inline(always)]
fn drain() {
    // SAFETY: Both instructions only order memory and bus transactions.
    unsafe { asm!("ssync", "csync", options(nostack)) };
}

#[inline(always)]
fn restore(saved: u32) {
    // SAFETY: Called on the same core with the ICFG saved before masking.
    unsafe { asm!("icfg = {}", "csync", in(reg) saved, options(nostack)) };
}

// SAFETY: The sole C ABI checkpoint. The naked tail jump preserves RETS,
// SP, and r4-r15 on all paths, including large images beyond CALL range.
// The aligned word load is the relaxed hint. Only an exact token on CPU1
// with both SP and the park entry in the 512 KiB SRAM bank can proceed.
#[unsafe(export_name = "fm1_storage_cpu1_checkpoint")]
#[unsafe(naked)]
pub(super) extern "C" fn checkpoint() {
    naked_asm!(
        "r0 = {word}",
        "r0 = [r0+0]",
        "r1 = {request}",
        "if (r0 != r1) goto 2f",
        "r0 = cnum",
        "r0 = r0 - 1",
        "if (r0 != 0) goto 2f",
        "r0 = sp",
        "r1 = {mask}",
        "r2 = {base}",
        "r0 = r0 & r1",
        "if (r0 != r2) goto 2f",
        "r0 = {park}",
        "r1 = r0 & r1",
        "if (r1 != r2) goto 2f",
        "goto r0",
        "2: rts",
        word = sym REQUEST_WORD,
        request = const REQUEST,
        mask = const BANK_MASK,
        base = const SRAM.start,
        park = sym park_cpu1,
    )
}

// SAFETY: Unique tail target of checkpoint. The CRT copies this entire
// section into SRAM. The linked test checks every load, store, and fence.
#[unsafe(export_name = "fm1_storage_park_cpu1")]
#[unsafe(link_section = ".fm1_storage_ram")]
#[inline(never)]
extern "C" fn park_cpu1() {
    let saved: u32;
    // SAFETY: CPU1 saves its own ICFG and masks both interrupt gates
    // before it can tell CPU0 that XIP may be disabled.
    unsafe {
        asm!("{} = icfg", out(reg) saved, options(nostack));
        asm!("icfg = {}", in(reg) saved & !0x300, options(nostack));
    }
    drain();
    loop {
        // Materialize both constants at the point of use. Keeping either
        // across the retry loop can spill a worker pointer in r4. Some
        // units misread bit 21 when restoring a register from SRAM.
        let ack: u32;
        // SAFETY: A register-immediate move writes only its output.
        unsafe { asm!("{} = {}", out(reg) ack, const ACK, options(nostack, nomem)) };
        publish(&ACK_WORD, ack);
        // Wait for an exact idle word. A single bad bit in REQUEST cannot
        // release CPU1. CPU0 clears the request even if its wait timed out.
        while REQUEST_WORD.0.load(SeqCst) != 0 {
            core::hint::spin_loop();
        }
        let idle: u32;
        // SAFETY: Same as above. Only an exact zero releases the peer.
        unsafe { asm!("{} = 0", out(reg) idle, options(nostack, nomem)) };
        publish(&ACK_WORD, idle);
        // A timeout and retry can race withdrawal. Recheck in SRAM.
        if REQUEST_WORD.0.load(SeqCst) == 0 {
            break;
        }
    }
    restore(saved);
}

const OK: u32 = 0;
const BUSY: u32 = 1;
const UNSUPPORTED: u32 = 2;
const IO: u32 = 3;
const RANGE: u32 = 4;

/// # Safety
/// CPU0 exclusively owns the storage port, both flash controllers, and
/// their pins. The caller enforces the partition, DMA, and XIP exclusions
/// of StoragePort::open. CheckPeer only needs the exclusive CPU0 port.
pub(super) unsafe fn run(op: Op, address: usize, page: &mut [u8; PAGE], len: usize) -> u32 {
    let entry: unsafe extern "C" fn(Op, usize, &mut [u8; PAGE], usize) -> u32 = transfer;
    if !(SRAM.start..=SRAM.end - PAGE).contains(&page.as_ptr().addr())
        || !SRAM.contains(&(entry as usize))
    {
        return UNSUPPORTED;
    }
    // SAFETY: The local function pointer is aligned and initialized. Read
    // it indirectly to force an absolute call across the XIP/SRAM boundary.
    let in_ram = unsafe { core::ptr::read_volatile(&entry) };
    // SAFETY: The caller supplies the exclusions above, and the exclusive
    // page and entry are both in SRAM for this synchronous call.
    unsafe { in_ram(op, address, page, len) }
}

// AC791N SFC, cache, GPIO D0, SPI0, and the 24 MHz TIMER4 counter.
const SFC: usize = 0x40200;
const SFC_BASE: usize = 0x4020c;
const CACHE: usize = 0x01ee_e008;
const PIN_MUX: usize = 0x5101c;
const PD_OUT: usize = 0x500c0;
const PD_DIR: usize = 0x500c8;
const SPI: usize = 0x11c00;
const BAUD: usize = 0x11c04;
const BUF: usize = 0x11c08;
const TICKS: usize = 0x10804;
const RESET: usize = 0x10000;
// TIMER4 counts 24,000 ticks per millisecond. Use wrapping differences
// for the rendezvous and NOR deadlines, all below one wrap.
const TICKS_PER_MS: u32 = 24_000;
const PEER_TIMEOUT: u32 = 5 * TICKS_PER_MS;
const TRY_PEER_TIMEOUT: u32 = TICKS_PER_MS / 4;
const NOR_TIMEOUT: u32 = 2_000 * TICKS_PER_MS;

// These accessors must inline even when normal BSP helpers live in XIP.
#[inline(always)]
fn read(address: usize) -> u32 {
    // SAFETY: Only aligned, readable AC791N registers above, C1_CON,
    // and the chip reset register are used, outside Rust allocations.
    unsafe { core::ptr::read_volatile(address as *const u32) }
}

#[inline(always)]
fn write(address: usize, value: u32) {
    // SAFETY: CPU0 owns each aligned, writable device register for this
    // transaction. These addresses are outside Rust allocations.
    unsafe { core::ptr::write_volatile(address as *mut u32, value) }
}

#[inline(always)]
fn sync() {
    // SAFETY: CSYNC orders bus writes and touches no registers.
    unsafe { asm!("csync", options(nostack)) };
}

#[inline(always)]
fn acquire(timeout: u32) -> Peer {
    let mut start = 0;
    Peer::acquire(
        LIVE_REPLY.load(SeqCst),
        || read(C1_CON) & (RUN | HOLD) == RUN,
        #[inline(always)]
        |requested| {
            if !requested {
                start = read(TICKS);
            }
            let expected = if requested { ACK } else { 0 };
            // Share one deadline between draining and acknowledging.
            // The poll count also bounds refusal if TIMER4 has stopped.
            let mut remaining = 100_000u32;
            while remaining != 0 {
                if read(TICKS).wrapping_sub(start) >= timeout {
                    break;
                }
                if ACK_WORD.0.load(SeqCst) == expected {
                    return true;
                }
                remaining = remaining.wrapping_sub(1);
            }
            false
        },
        || publish(&REQUEST_WORD, REQUEST),
    )
}

/// # Safety
/// Uphold the exclusions of `run` and supply a page entirely in SRAM.
// SAFETY: This is the sole linked entry. It and every non-inlined callee
// run from the section copied into executable SRAM by the CRT.
#[unsafe(export_name = "fm1_storage_ram_transfer")]
#[unsafe(link_section = ".fm1_storage_ram")]
#[inline(never)]
unsafe extern "C" fn transfer(op: Op, address: usize, page: &mut [u8; PAGE], len: usize) -> u32 {
    // A deferred page can retry if CPU1 misses the 250 us rendezvous.
    // Once admitted, use the same NOR commands and completion deadline.
    let (op, timeout) = match op {
        Op::TryRead => (Op::Read, TRY_PEER_TIMEOUT),
        Op::TryProgram => (Op::Program, TRY_PEER_TIMEOUT),
        _ => (op, PEER_TIMEOUT),
    };
    let Some((data, _)) = page.split_at_mut_checked(len) else {
        return RANGE;
    };
    if len != 0 && !matches!(op, Op::Read | Op::Program) {
        return RANGE;
    }

    let (saved, core): (u32, u32);
    // SAFETY: Save the local mask before blocking interrupts. All paths
    // either restore it below or terminate in the ROM reset sequence.
    unsafe {
        asm!("{} = icfg", "{} = cnum", out(reg) saved, out(reg) core, options(nostack));
        asm!("icfg = {}", "csync", in(reg) saved & !0x300, options(nostack));
    }
    let mut result = BUSY;
    if core == 0 {
        let peer = acquire(timeout);
        #[cfg(feature = "cpu1-probe")]
        let check = op == Op::CheckPeer;
        #[cfg(not(feature = "cpu1-probe"))]
        let check = false;
        if check {
            result = peer as u32;
        } else if peer.ready() {
            if peer.requested() {
                drain();
            }
            result = transact(op, address, data);
        }
        if peer.requested() {
            // The mapping and pins must be live before CPU1 can resume.
            drain();
            publish(&REQUEST_WORD, 0);
        }
    }
    restore(saved);
    result
}

// SAFETY: All the helpers below are part of the same flash-off section.
#[unsafe(link_section = ".fm1_storage_ram")]
#[inline(never)]
fn select(active: bool) {
    let out = read(PD_OUT);
    write(PD_OUT, if active { out & !1 } else { out | 1 });
    sync();
    // Match the original ten volatile countdown iterations on both edges.
    let mut delay = 10u32;
    // SAFETY: The local is aligned, initialized, and never shared.
    unsafe {
        while core::ptr::read_volatile(&raw const delay) != 0 {
            let n = core::ptr::read_volatile(&raw const delay);
            core::ptr::write_volatile(&raw mut delay, n.wrapping_sub(1));
        }
    }
}

// SAFETY: Executed from the CRT copy even if the flash chip is still busy.
#[unsafe(link_section = ".fm1_storage_ram")]
#[inline(never)]
fn reset() -> ! {
    // A missing SPI completion leaves command framing uncertain. Keep
    // CPU1 parked and XIP disabled. Allow a sector erase to finish before
    // resetting into ROM, even when the last byte timed out.
    select(false);
    let start = read(TICKS);
    let mut remaining = 100_000_000u32;
    while remaining != 0 && read(TICKS).wrapping_sub(start) < NOR_TIMEOUT {
        remaining = remaining.wrapping_sub(1);
    }
    write(RESET, read(RESET) | 16);
    sync();
    loop {
        core::hint::spin_loop();
    }
}

// SAFETY: SRAM section, no calls back into XIP during a byte transfer.
#[unsafe(link_section = ".fm1_storage_ram")]
#[inline(never)]
fn byte(value: u8, receive: bool) -> u8 {
    write(SPI, (read(SPI) & !0x1000) | 8 | (u32::from(receive) << 12));
    write(BUF, u32::from(value));
    sync();
    let mut remaining = 100_000u32;
    while read(SPI) & 0x8000 == 0 {
        if remaining == 0 {
            reset();
        }
        remaining = remaining.wrapping_sub(1);
    }
    let result = if receive {
        read(BUF).to_le_bytes()[0]
    } else {
        0
    };
    write(SPI, (read(SPI) | 0x4000) & !8);
    result
}

#[inline(always)]
fn command(opcode: u8) {
    select(true);
    byte(opcode, false);
}

#[inline(always)]
fn receive() -> u8 {
    byte(0xff, true)
}

// SAFETY: Status polling must still work when flash cannot serve instructions.
#[unsafe(link_section = ".fm1_storage_ram")]
#[inline(never)]
fn status() -> u8 {
    command(5);
    let value = receive();
    select(false);
    value
}

#[inline(always)]
fn nor(op: Op, address: usize, mut data: &mut [u8]) -> u32 {
    if op == Op::Probe {
        command(0x9f);
        let id = [receive(), receive(), receive()];
        select(false);
        return if matches!(id, [0x85 | 0xb3, 0x60, 0x14]) {
            OK
        } else {
            UNSUPPORTED
        };
    }
    let reading = op == Op::Read;
    let mut result = OK;
    if !reading {
        command(6); // WREN
        select(false);
        if status() & 3 != 2 {
            result = IO;
        }
    }
    if result == OK {
        command(if reading {
            3
        } else if op == Op::Erase {
            0x20
        } else {
            2
        });
        // The two supported 1 MiB parts take a 24-bit address, MSB first.
        // The store and staging partitions both fit below that limit.
        let [lo, mid, hi, ..] = address.to_le_bytes();
        byte(hi, false);
        byte(mid, false);
        byte(lo, false);
        // At opt-level "z" a for loop can call IntoIterator in flash.
        while let [b, tail @ ..] = data {
            data = tail;
            if reading {
                *b = receive();
            } else {
                byte(*b, false);
            }
        }
        select(false);
    }
    if !reading {
        // Even a rejected WREN can have observed BUSY. Never restore XIP
        // until the part reports idle, then clear its write-enable latch.
        let start = read(TICKS);
        let mut polls = 0u32;
        while status() & 1 != 0 {
            if read(TICKS).wrapping_sub(start) >= NOR_TIMEOUT || polls == 2_000_000 {
                reset();
            }
            polls = polls.wrapping_add(1);
        }
        command(4);
        select(false);
    }
    result
}

#[inline(always)]
fn transact(op: Op, address: usize, data: &mut [u8]) -> u32 {
    // Require the bootloader mapping and output-read modes 0 through 3.
    // A part in continuous read could interpret an opcode as an address.
    let sfc = read(SFC);
    if sfc & 1 == 0 || (sfc >> 8) & 15 > 3 || read(SFC_BASE) != 0x4000 {
        return UNSUPPORTED;
    }
    let mut remaining = 100_000u32;
    while read(CACHE) & 0x4000 == 0 || read(SFC) & 0x8000_0000 != 0 {
        if remaining == 0 {
            return BUSY;
        }
        remaining = remaining.wrapping_sub(1);
    }
    let mux = read(PIN_MUX);
    let spi = read(SPI);
    let baud = read(BAUD);
    let out = read(PD_OUT);
    let dir = read(PD_DIR);
    // Change only PD0. Re-sample each port immediately before the write
    // so the saved pin state never replaces other pins' newer levels.
    write(PD_OUT, read(PD_OUT) | 1);
    write(PD_DIR, read(PD_DIR) & !1);
    sync();
    write(SFC, 0);
    write(PIN_MUX, mux & !0x20);
    write(SPI, 0);
    write(BAUD, 3); // 15 MHz with the bootloader's 60 MHz peripheral clock
    write(SPI, 0x5029);
    sync();

    let result = nor(op, address, data);

    write(SPI, 0);
    write(BAUD, baud);
    write(PIN_MUX, mux);
    write(SPI, spi);
    sync();
    write(SFC, sfc & !0x8000_0000);
    sync();
    write(PD_OUT, (read(PD_OUT) & !1) | (out & 1));
    write(PD_DIR, (read(PD_DIR) & !1) | (dir & 1));
    sync();
    result
}

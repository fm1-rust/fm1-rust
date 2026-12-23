// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Henri David. Adapted from Felucca's chip/fm1_cache_ram.h.
//! Extra SRAM taken from the data cache.
//!
//! The AC791N caches flash in eight 4 KiB data ways and eight instruction
//! ways. Up to seven data ways can serve as ordinary memory instead. The
//! instruction cache keeps all its ways.
//!
//! Constant data read from flash then shares fewer cache lines. Optimist's
//! author measured flash reads about 57 times slower on an FM-1 for tables
//! larger than 16 KiB with seven ways taken. Start with two, and measure the
//! application before taking more. Data in SRAM is not affected. Reads from
//! this memory take as long as reads from SRAM.
//!
//! Use this memory on CPU0 only. Keep CPU1 held for the rest of the boot
//! and keep DMA buffers in ordinary SRAM. The returned slice has the usual
//! Rust slice type. Its type alone cannot enforce these hardware restrictions.
//!
//! The register sequence comes from [felucca-bsp][source]. The [AC79 SDK][sdk]
//! maps the freed ways as one read/write region for data and BSS.
//!
//! [sdk]: https://github.com/amitv87/fw-AC79_AIoT_SDK/blob/ffbb2a8d925682ba6880d643a83a63ee0691ec09/cpu/wl82/sdk_ld_sfc.c#L26-L41
//!
//! [source]: https://github.com/hugelton/felucca-bsp/blob/1469240242ff4bd7a5d8b0fe4ea910cb3c894daa/chip/fm1_cache_ram.h
use crate::{Board, Token, registers};
use core::sync::atomic::{AtomicBool, Ordering};

const BASE: usize = 0x01f2_8000;
const C1_CON: usize = 0x01ee_e004;
const DCACHE_WAY: usize = 0x01ee_e00c;
const ICACHE_WAY: usize = 0x01ee_e010;
/// CPU1 is held in reset.
const C1_HOLD: u32 = 1 << 1;
const C1_RUN: u32 = 1 << 3;

/// Bytes in one data-cache way.
pub const WAY_SIZE: usize = 4096;
/// Most ways that can become memory. One always stays a cache.
pub const MAX_WAYS: u8 = 7;
const WAY_WORDS: usize = WAY_SIZE / size_of::<u32>();

/// The memory could not be taken from the cache.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Error {
    /// The number of ways is outside `1..=MAX_WAYS`.
    OutOfRange,
    /// CPU1 is live or its held state could not be confirmed.
    Cpu1Active,
    /// The 10 ms deadline or the independent poll limit expired.
    Busy,
    /// The way registers did not keep the requested value.
    Rejected,
    /// A word at this address failed the memory test.
    Faulty(usize),
    /// The memory was unusable and the cache did not get all its ways back.
    /// The application can go on with the smaller cache, but the port stays
    /// unavailable until the next reset.
    NotRestored,
}

/// The data cache, before any of it has become memory.
///
/// ```compile_fail,E0277
/// fn require_send<T: Send>() {}
/// require_send::<fm1::cache_ram::CacheRamPort>();
/// ```
#[derive(Debug)]
pub struct CacheRamPort(Token);

static CLAIMED: AtomicBool = AtomicBool::new(false);

impl Board {
    /// Claim the data cache. Returns `None` while another handle owns it, and
    /// for the rest of the boot once [`CacheRamPort::into_words`] succeeds or
    /// returns [`Error::NotRestored`].
    #[must_use]
    pub fn take_cache_ram(&self) -> Option<CacheRamPort> {
        CacheRamPort::take()
    }
}

impl Drop for CacheRamPort {
    fn drop(&mut self) {
        CLAIMED.store(false, Ordering::Release);
    }
}

impl CacheRamPort {
    // A post-Board CPU1 launch needs the same exclusion as a new mapping.
    // An existing slice or a failed rollback keeps this claim until reset.
    pub(crate) fn take() -> Option<Self> {
        (!CLAIMED.swap(true, Ordering::Acquire)).then(|| Self(Token::new()))
    }

    /// Turn `ways` data-cache ways into zeroed memory of [`WAY_SIZE`] bytes each.
    ///
    /// Every word is tested first. If the test or mask readback fails, the
    /// BSP tries to restore both original masks. A failed restore returns
    /// [`Error::NotRestored`] and keeps the port claimed until reset.
    /// CPU0 interrupts are masked while waiting for idle and switching ways.
    ///
    /// Call during startup, before starting time-sensitive work. The idle
    /// timeout excludes the subsequent tag clearing and memory test. Keep
    /// CPU1 held until reset and keep DMA buffers in ordinary SRAM.
    ///
    /// # Errors
    /// See [`Error`].
    ///
    /// ```no_run
    /// # fn example(board: &fm1::Board) -> Option<()> {
    /// let delay_line: &'static mut [u32] = board.take_cache_ram()?.into_words(2).ok()?;
    /// assert_eq!(delay_line.len(), 2048);
    /// # Some(())
    /// # }
    /// ```
    pub fn into_words(self, ways: u8) -> Result<&'static mut [u32], Error> {
        let words = self.reserve(ways)?;
        // SAFETY: We rely on the AC79 SDK memory map cited above. With all
        // instruction ways retained and the low data ways removed from all
        // three masks, their contiguous prefix is one ordinary RAM allocation
        // at BASE, separate from the BSP's linked SRAM and DMA buffers.
        // `prepare` verified the masks and zeroed 1..=7 aligned 4 KiB ways
        // (at most 28 KiB, ending before 0x01f2_f000). The token prevents a
        // second mapping or rollback until reset. CPU1 was confirmed held.
        // Early launches must precede Board startup. A later launch needs
        // the same claim that reserve retained. No BSP driver reuses these words.
        Ok(unsafe {
            core::slice::from_raw_parts_mut(core::ptr::with_exposed_provenance_mut(BASE), words)
        })
    }

    // Finish the claim before creating a reference. Host models exercise
    // this transition without forming a slice at a physical address.
    fn reserve(self, ways: u8) -> Result<usize, Error> {
        let result = prepare(ways);
        if matches!(result, Ok(_) | Err(Error::NotRestored)) {
            // A mapped region or an unverified rollback rules out a new
            // selection for the rest of this boot.
            core::mem::forget(self);
        }
        result
    }
}

/// Take the ways from the cache and test them. Returns the number of words.
fn prepare(ways: u8) -> Result<usize, Error> {
    if !(1..=MAX_WAYS).contains(&ways) {
        return Err(Error::OutOfRange);
    }
    // Match cpu1_hold::try_hold. A contradictory controller sample cannot
    // establish a hold, and even a held sample cannot override a live worker.
    #[cfg(fm1)]
    let reply = crate::cpu1_hold::LIVE_REPLY.load(Ordering::Acquire);
    #[cfg(all(not(fm1), test))]
    let reply = crate::test_board::with_chip(|chip| chip.cpu1_live_reply);
    #[cfg(not(any(fm1, test)))]
    let reply = 0;
    if reply != 0 || registers::read(C1_CON) & (C1_HOLD | C1_RUN) != C1_HOLD {
        return Err(Error::Cpu1Active);
    }

    let before = selected();
    let after = selection(before, ways);
    let words = usize::from(ways) * WAY_WORDS;
    if !select(after) {
        return Err(Error::Busy);
    }
    let result = if selected() == after {
        test(words).map_err(Error::Faulty)
    } else {
        Err(Error::Rejected)
    };
    if let Err(error) = result {
        // Nothing uses the memory yet, so its ways can go back to the cache.
        return Err(if select(before) && selected() == before {
            error
        } else {
            Error::NotRestored
        });
    }
    Ok(words)
}

/// The data and instruction way masks.
fn selected() -> (u32, u32) {
    (registers::read(DCACHE_WAY), registers::read(ICACHE_WAY))
}

/// A set bit keeps a way as a cache. `DCACHE_WAY` has three 8-bit masks and
/// `ICACHE_WAY` has two. Which requester uses which mask is unknown, so all
/// three data masks get the same value. Preserve the remaining bits.
fn selection((dcache, icache): (u32, u32), ways: u8) -> (u32, u32) {
    let keep = (0xff << ways) & 0xff;
    (
        (dcache & 0xff00_0000) | keep | (keep << 8) | (keep << 16),
        icache | 0xffff,
    )
}

/// Write each word's address, then its complement. Reading back only after a
/// complete pass also finds two ways that respond at the same address.
fn test(words: usize) -> Result<(), usize> {
    let word = |addr| registers::bus_address(core::ptr::without_provenance::<u32>(addr));
    let pattern = |addr: usize, flip: u32| word(addr) ^ 0x5ac3_a53c ^ flip;
    let addresses = || (BASE..).step_by(size_of::<u32>()).take(words);
    for flip in [0, u32::MAX] {
        for addr in addresses() {
            registers::write(addr, pattern(addr, flip));
        }
        // Match Felucca's FM1_CR_SYNC between the full write and read passes.
        registers::csync();
        registers::ssync();
        for addr in addresses() {
            if registers::read(addr) != pattern(addr, flip) {
                return Err(addr);
            }
        }
    }
    for addr in addresses() {
        registers::write(addr, 0);
    }
    registers::csync();
    Ok(())
}

#[cfg(fm1)]
fn select((dcache, icache): (u32, u32)) -> bool {
    type Select = unsafe extern "C" fn(u32, u32) -> u32;
    unsafe extern "C" {
        fn fm1_cache_select(dcache: u32, icache: u32) -> u32;
    }
    let function: Select = fm1_cache_select;
    // SAFETY: the routine runs from SRAM with interrupts masked, CPU1 is held,
    // and the port has exclusive use of the way registers. The volatile read
    // keeps the call indirect because SRAM can be out of direct call range.
    unsafe { core::ptr::read_volatile(&raw const function)(dcache, icache) != 0 }
}

#[cfg(not(fm1))]
fn select((dcache, icache): (u32, u32)) -> bool {
    if registers::read(0x01ee_e008) & (1 << 14) == 0 {
        return false;
    }
    registers::write(DCACHE_WAY, dcache);
    registers::write(ICACHE_WAY, icache);
    true
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

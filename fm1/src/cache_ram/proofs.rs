//! Model the single CPU0 owner with CPU1 held. Each selector can time out,
//! either mask write can be lost, and the memory test can report a fault.
//! The SRAM assembly and physical memory are outside this model.
#![allow(dead_code, reason = "Kani stubs have no ordinary Rust callers.")]

use super::*;
use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

static DATA: AtomicU32 = AtomicU32::new(0);
static INSTRUCTION: AtomicU32 = AtomicU32::new(0);

fn read(addr: usize) -> u32 {
    match addr {
        C1_CON => C1_HOLD,
        0x01ee_e008 => kani::any(),
        DCACHE_WAY => DATA.load(Relaxed),
        ICACHE_WAY => INSTRUCTION.load(Relaxed),
        _ => unreachable!(),
    }
}

fn write(addr: usize, value: u32) {
    let register = match addr {
        DCACHE_WAY => &DATA,
        ICACHE_WAY => &INSTRUCTION,
        _ => unreachable!(),
    };
    if kani::any() {
        register.store(value, Relaxed);
    }
}

fn memory_test(words: usize) -> Result<(), usize> {
    // Check the entire RAM extent before permitting even the first write.
    // Low ways are RAM. All other ways must still be enabled for every user.
    assert!(words.is_multiple_of(WAY_WORDS));
    let ways = words / WAY_WORDS;
    assert!((1..=7).contains(&ways));
    let keep = u32::from(u8::MAX << ways);
    assert_eq!(DATA.load(Relaxed) & 0x00ff_ffff, keep * 0x0001_0101);
    assert_eq!(INSTRUCTION.load(Relaxed) & 0xffff, 0xffff);
    if kani::any() { Ok(()) } else { Err(BASE) }
}

#[kani::proof]
#[kani::stub(crate::registers::read, read)]
#[kani::stub(crate::registers::write, write)]
#[kani::stub(super::test, memory_test)]
fn cache_ram_claim_and_recovery() {
    let before: (u32, u32) = kani::any();
    DATA.store(before.0, Relaxed);
    INSTRUCTION.store(before.1, Relaxed);
    CLAIMED.store(true, Relaxed);
    let ways: u8 = kani::any();
    let result = CacheRamPort(Token::new()).reserve(ways);
    let after = selected();

    assert_eq!(after.0 >> 24, before.0 >> 24);
    assert_eq!(after.1 >> 16, before.1 >> 16);
    match result {
        Ok(words) => {
            assert_eq!(words * size_of::<u32>(), usize::from(ways) * 4096);
            assert!(CLAIMED.load(Relaxed));
        }
        Err(Error::NotRestored) => assert!(CLAIMED.load(Relaxed)),
        Err(_) => {
            assert_eq!(after, before);
            assert!(!CLAIMED.load(Relaxed));
        }
    }
    kani::cover!(result.is_ok());
    kani::cover!(result == Err(Error::Faulty(BASE)));
    kani::cover!(result == Err(Error::NotRestored));
}

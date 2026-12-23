use super::*;
use crate::test_board::with_chip;

const CACHE_CON: usize = 0x01ee_e008;
const BOOT: (u32, u32) = (0xa5ff_ffff, 0x5a00_ffff);

fn boot() {
    with_chip(|chip| {
        chip.cpu1_live_reply = 0;
        chip.cache_way_writes = None;
        chip.cache_stuck = None;
    });
    registers::write(C1_CON, 0x0100_0002);
    registers::write(CACHE_CON, 1 << 14);
    registers::write(DCACHE_WAY, BOOT.0);
    registers::write(ICACHE_WAY, BOOT.1);
}

fn ways() -> (u32, u32) {
    (registers::read(DCACHE_WAY), registers::read(ICACHE_WAY))
}

#[test]
fn selected_ways_are_tested_and_zeroed() {
    for count in 1..=MAX_WAYS {
        boot();
        let words = usize::from(count) * WAY_WORDS;
        let dcache = BOOT.0 & !((1u32 << count) - 1).wrapping_mul(0x0001_0101);
        let end = BASE + words * 4;
        registers::write(BASE, 0xdead_beef);
        registers::write(end, 0xdead_beef);
        assert_eq!(prepare(count), Ok(words));
        assert_eq!(ways(), (dcache, BOOT.1));
        for addr in (BASE..end).step_by(4) {
            assert_eq!(registers::read(addr), 0);
        }
        // The next way still belongs to the cache.
        assert_eq!(registers::read(end), 0xdead_beef);
    }
}

#[test]
fn refused_requests_leave_the_cache_alone() {
    boot();
    assert_eq!(prepare(0), Err(Error::OutOfRange));
    assert_eq!(prepare(8), Err(Error::OutOfRange));
    registers::write(C1_CON, 0x0100_0000);
    assert_eq!(prepare(2), Err(Error::Cpu1Active));
    boot();
    registers::write(CACHE_CON, 0);
    assert_eq!(prepare(2), Err(Error::Busy));
    assert_eq!(ways(), BOOT);
    assert_eq!(registers::read(BASE), 0);

    boot();
    with_chip(|chip| chip.cache_way_writes = Some(0));
    assert_eq!(prepare(2), Err(Error::Rejected));
    assert_eq!(ways(), BOOT);
}

#[test]
fn any_faulty_word_returns_every_way_to_the_cache() {
    for addr in [BASE, BASE + WAY_SIZE, BASE + 2 * WAY_SIZE - 4] {
        boot();
        with_chip(|chip| chip.cache_stuck = Some((addr, 1 << 9)));
        assert_eq!(prepare(2), Err(Error::Faulty(addr)));
        assert_eq!(ways(), BOOT);
    }
}

#[test]
fn claim_lasts_until_drop_recovery_or_reset() {
    // Only this test uses the process-wide claim. The other tests work
    // directly on their thread-local register models.
    let board = Board::init();
    let port = || board.take_cache_ram();
    #[cfg(feature = "cpu1-probe")]
    let launch = || {
        // SAFETY: The host has no worker. Exercise the cache claim before
        // the host would report an unavailable CPU1.
        unsafe { crate::cpu1::start_with_timers(&board.timers) }
    };
    boot();
    let unused = port().expect("first claim");
    assert!(port().is_none());
    #[cfg(feature = "cpu1-probe")]
    assert_eq!(launch(), crate::cpu1::BootStatus::CacheRamInUse);
    drop(unused);
    #[cfg(feature = "cpu1-probe")]
    assert_eq!(launch(), crate::cpu1::BootStatus::Unavailable);
    assert_eq!(port().expect("released").reserve(0), Err(Error::OutOfRange));

    // A recovered cache frees the port for another attempt.
    boot();
    with_chip(|chip| chip.cache_stuck = Some((BASE, 1)));
    let result = port().expect("retry").reserve(2);
    assert_eq!(result, Err(Error::Faulty(BASE)));
    assert_eq!(ways(), BOOT);

    // Taking the ways uses two register writes. Lose the next two, which
    // restore them, or only the last one, which restores the instruction mask.
    for left in [2, 3] {
        CLAIMED.store(false, Ordering::Release);
        boot();
        registers::write(ICACHE_WAY, 0x5a00_fffe);
        with_chip(|chip| {
            chip.cache_stuck = Some((BASE, 1));
            chip.cache_way_writes = Some(left);
        });
        let result = port().expect("claim").reserve(2);
        assert_eq!(result, Err(Error::NotRestored));
        assert!(port().is_none());
        #[cfg(feature = "cpu1-probe")]
        assert_eq!(launch(), crate::cpu1::BootStatus::CacheRamInUse);
    }
    CLAIMED.store(false, Ordering::Release);
    boot();
    assert_eq!(port().expect("new boot").reserve(2), Ok(2 * WAY_WORDS));
    assert!(port().is_none());
    #[cfg(feature = "cpu1-probe")]
    assert_eq!(launch(), crate::cpu1::BootStatus::CacheRamInUse);
    CLAIMED.store(false, Ordering::Release);
}

#[test]
fn cache_rejects_hold_with_run_still_set() {
    // Match the BSP's verified hold check, including a stuck RUN bit.
    const RUN: u32 = 1 << 3;
    boot();
    registers::write(C1_CON, 0x0100_0000 | C1_HOLD | RUN);
    with_chip(|chip| chip.cache_way_writes = Some(2));
    assert_eq!(prepare(2), Err(Error::Cpu1Active));
    with_chip(|chip| assert_eq!(chip.cache_way_writes, Some(2)));
    assert_eq!(ways(), BOOT);
}

#[test]
fn a_live_worker_overrides_a_held_controller_sample() {
    boot();
    with_chip(|chip| {
        chip.cpu1_live_reply = 0x8000_0001;
        chip.cache_way_writes = Some(2);
    });
    assert_eq!(prepare(2), Err(Error::Cpu1Active));
    with_chip(|chip| assert_eq!(chip.cache_way_writes, Some(2)));
    assert_eq!(ways(), BOOT);
}

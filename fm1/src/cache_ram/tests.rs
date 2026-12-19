use super::*;
use crate::test_board::with_chip;

const CACHE_CON: usize = 0x01ee_e008;
const BOOT: (u32, u32) = (0xa5ff_ffff, 0x5a00_ffff);

fn boot() {
    with_chip(|chip| {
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
    for (count, dcache) in [(1, 0xa5fe_fefe), (2, 0xa5fc_fcfc), (7, 0xa580_8080)] {
        boot();
        let words = usize::from(count) * WAY_WORDS;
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
fn a_failed_recovery_keeps_the_port_until_reset() {
    let board = Board::init();
    let port = || board.take_cache_ram();

    // A recovered cache frees the port for another attempt.
    boot();
    with_chip(|chip| chip.cache_stuck = Some((BASE, 1)));
    let result = port().expect("first claim").into_words(2);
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
        let result = port().expect("claim").into_words(2);
        assert_eq!(result, Err(Error::NotRestored));
        assert!(port().is_none());
    }
    CLAIMED.store(false, Ordering::Release);
}

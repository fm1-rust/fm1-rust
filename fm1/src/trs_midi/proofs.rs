//! Model the CPU0 UART1 write sequence, including CSYNC calls. Physical
//! bus ordering, pin routing, and DMA activity are outside this model.
#![expect(dead_code, reason = "Kani selects the hardware stubs by name.")]

use super::*;
use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

static STEP: AtomicU32 = AtomicU32::new(0);
const START: u32 = 0x01c4_f000;
const CSYNC: (usize, u32) = (0, 0);

fn ring_address<T>(_: *const T) -> u32 {
    assert_eq!(size_of::<T>(), 256);
    assert_eq!(align_of::<T>(), 16);
    START
}

fn read(addr: usize) -> u32 {
    // Leave P33 busy so Board::init needs no modeled settling delays.
    u32::from(addr == 0x13e08)
}

fn write(addr: usize, value: u32) {
    if (0x12100..0x12140).contains(&addr) {
        observe((addr, value));
    }
}

fn barrier() {
    observe(CSYNC);
}

fn observe(event: (usize, u32)) {
    // Hold the claim from the first disable through the final barrier.
    assert!(CLAIMED.load(Relaxed));
    let expected = match STEP.fetch_add(1, Relaxed) {
        0 => (0x12100, 0x3400),
        1 => (0x12104, 0),
        2 => (0x12108, 383),
        3 => (0x12110, 60_000),
        // Every restart rewrites both ends of the ring before enabling.
        4 => (0x12100, 0x3400),
        5 => CSYNC,
        6 => (0x1211c, START),
        7 => (0x12120, START + 256),
        8 => (0x12124, 8),
        9 => (0x12100, 0x14c0),
        10 => CSYNC,
        11 => (0x12100, 0x41),
        // Drop stops reception before relinquishing the claim.
        12 => (0x12100, 0x3400),
        13 => CSYNC,
        _ => panic!("unexpected UART1 event"),
    };
    assert_eq!(event, expected);
}

// Distinct clock samples identify the last event before the snapshot.
fn now() -> Stamp {
    let cycles = STEP.load(Relaxed);
    Stamp {
        cycles,
        ticks: !cycles,
    }
}

fn assert_ready(board: &Board, rx: &TrsMidiRx) {
    assert_eq!((rx.cursor, rx.available), (0, 0));
    assert_eq!((rx.checked.cycles, rx.checked.ticks), (12, !12));
    assert!(board.take_trs_midi().is_none());
    assert_eq!(STEP.load(Relaxed), 12);
}

#[kani::proof]
#[kani::unwind(17)] // Board::init shifts 16 panel bits.
#[kani::stub(crate::registers::read, read)]
#[kani::stub(crate::registers::write, write)]
#[kani::stub(crate::registers::csync, barrier)]
#[kani::stub(crate::registers::bus_address, ring_address)]
#[kani::stub(super::Stamp::now, now)]
fn uart_startup_and_restart() {
    let board = Board::init();
    let mut rx = board.take_trs_midi().expect("idle UART1");
    assert_ready(&board, &rx);

    rx.cursor = kani::any();
    rx.available = kani::any();
    rx.checked.cycles = kani::any();
    rx.checked.ticks = kani::any();
    STEP.store(4, Relaxed); // Replay only the DMA sequence.
    rx.restart();
    assert_ready(&board, &rx);

    if kani::any() {
        core::mem::forget(rx);
        assert!(board.take_trs_midi().is_none());
        assert_eq!(STEP.load(Relaxed), 12);
    } else {
        drop(rx);
        assert_eq!(STEP.load(Relaxed), 14);
        assert!(!CLAIMED.load(Relaxed));
    }
}

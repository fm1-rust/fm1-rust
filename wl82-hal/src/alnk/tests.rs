extern crate alloc;
extern crate std;

use super::{Alnk0, Setup, Tx};
use alloc::{format, vec::Vec};
use core::{
    cell::{Cell, RefCell},
    mem::ManuallyDrop,
    num::NonZeroU16,
};

const CONTROL: usize = 0x12e00;
const STATUS: usize = 0x12e08;

#[derive(Debug, PartialEq)]
enum Event {
    Read(usize),
    Write(usize, u32),
    Board(Setup),
    Csync,
    Timestamp,
}
use Event::{Board, Csync, Read, Timestamp, Write};

std::thread_local! {
    static TRACE: RefCell<Vec<Event>> = const { RefCell::new(Vec::new()) };
    static CON0: Cell<u32> = const { Cell::new(0) };
    static CON2: Cell<u32> = const { Cell::new(0) };
    // Number of DMA boundaries during preemption just after sampling CON0.
    static PREEMPT: Cell<u8> = const { Cell::new(0) };
}

fn record(event: Event) {
    TRACE.with_borrow_mut(|trace| trace.push(event));
}

fn check(expected: &[Event]) {
    TRACE.with_borrow_mut(|trace| {
        assert_eq!(trace, expected);
        trace.clear();
    });
}

fn read(addr: usize) -> u32 {
    record(Read(addr));
    match addr {
        CONTROL => {
            let sampled = CON0.get();
            for _ in 0..PREEMPT.replace(0) {
                CON0.set(CON0.get() ^ 0x8000);
                CON2.set(CON2.get() | 0x80);
            }
            sampled
        }
        STATUS => CON2.get(),
        _ => unreachable!("unexpected ALNK0 read"),
    }
}

fn write(addr: usize, value: u32) {
    record(Write(addr, value));
    match addr {
        CONTROL => CON0.set(value),
        // Each low acknowledgement bit clears its high pending bit.
        STATUS => CON2.set(CON2.get() & !(value << 4)),
        _ => {}
    }
}

fn start() -> Tx {
    CON0.set(0);
    CON2.set(0xf0);
    let port = Alnk0::simulated(read, write);
    let words = NonZeroU16::new(256).expect("128 stereo frames");
    // SAFETY: The simulated controller records the address and length
    // without actually reading SRAM or enabling a physical DMA engine.
    let tx = unsafe {
        port.into_tx(
            0x01c4_0000,
            words,
            |step| record(Board(step)),
            || record(Csync),
        )
    };
    check(&[
        Write(CONTROL, 0),
        Write(0x12e04, 0),
        Write(STATUS, 0),
        Write(0x12e0c, 0),
        Board(Setup::Route),
        Write(0x12e0c, 3),
        Board(Setup::MasterClock),
        Write(CONTROL, 0x100),
        Board(Setup::SerialClocks),
        Write(CONTROL, 0x180),
        Write(0x12e20, 256),
        Board(Setup::ClockSource),
        Write(0x12e0c, 0x83),
        Write(0x12e04, 0x5000),
        Write(0x12e1c, 0x01c4_0000),
        Board(Setup::Data),
        Write(STATUS, 0x0f),
        Csync,
        Write(CONTROL, 0x980),
    ]);
    assert_eq!(CON2.get(), 0);
    tx
}

#[test]
fn retained_state_survives_claim_debug_and_idle_drop() {
    CON0.set(0x8980);
    CON2.set(0x80);
    {
        let port = Alnk0::simulated(read, write);
        let _ = format!("{port:?}");
        assert!(port.is_running());
    }
    check(&[Read(CONTROL)]);
    assert_eq!(CON2.get(), 0x80);
}

#[test]
fn stop_clears_run_before_acknowledging_and_preserves_other_bits() {
    let mut tx = start();
    CON0.set(0x8980);
    CON2.set(0x90);
    tx.request_stop(|| record(Csync));
    check(&[
        Read(CONTROL),
        Write(CONTROL, 0x8180),
        Csync,
        Write(STATUS, 0x0f),
    ]);
    assert_eq!(CON2.get(), 0);
}

#[test]
fn a_forgotten_transmitter_leaves_dma_running() {
    {
        let tx = ManuallyDrop::new(start());
        let _ = format!("{tx:?}");
    }
    check(&[]);
    assert_eq!(CON0.get(), 0x980);
}

#[test]
fn only_channel_three_releases_a_half_and_a_full_turn_stays_pending() {
    let mut tx = start();
    let timestamp = || {
        record(Timestamp);
        42
    };
    assert_eq!(tx.take_boundary(timestamp), None);
    check(&[Read(STATUS)]);

    CON2.set(0x21);
    assert_eq!(tx.take_boundary(timestamp), None);
    check(&[Read(STATUS), Write(STATUS, 2), Timestamp, Read(CONTROL)]);

    CON2.set(0x9f);
    let (time, half) = tx.take_boundary(timestamp).expect("channel 3");
    check(&[Read(STATUS), Write(STATUS, 9), Timestamp, Read(CONTROL)]);
    assert_eq!((time, half.active(), half.inactive()), (42, 0, 1));
    assert!(!tx.advanced(half));
    CON0.set(0x8980);
    assert!(tx.advanced(half));
    check(&[Read(CONTROL), Read(STATUS), Read(CONTROL)]);

    // The selector has wrapped back. Only the sticky flag distinguishes
    // this state from the original release. Polling must not clear it.
    CON0.set(0x980);
    CON2.set(0x80);
    assert!(tx.advanced(half));
    check(&[Read(CONTROL), Read(STATUS)]);
    assert!(tx.take_boundary(timestamp).is_some());
    check(&[Read(STATUS), Write(STATUS, 8), Timestamp, Read(CONTROL)]);
    assert_eq!(CON2.get(), 0);
}

#[test]
fn release_immediately_after_selector_sample_stays_pending() {
    for transitions in [1, 2] {
        let mut tx = start();
        CON2.set(0x80);
        PREEMPT.set(transitions);
        let (_, half) = tx.take_boundary(|| ()).expect("initial release");
        assert_eq!(half.active(), 0);
        // After two releases the selector is back to zero. Only the
        // pending bit proves the original observation is stale.
        assert!(tx.advanced(half));
        let (_, next) = tx.take_boundary(|| ()).expect("coalesced release");
        assert_eq!(next.active(), u16::from(transitions % 2));
        assert!(!tx.advanced(next));
        assert!(tx.take_boundary(|| ()).is_none());
        tx.request_stop(|| {});
        TRACE.with_borrow_mut(Vec::clear);
    }
}

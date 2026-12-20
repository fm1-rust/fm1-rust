extern crate alloc;
extern crate std;

use super::{Batch, RxSync, Uart1};
use alloc::{format, vec::Vec};
use core::cell::{Cell, RefCell};

const CON: usize = 0x12100;
const COUNT: usize = 0x12128;

#[derive(Debug, PartialEq)]
enum Event {
    Read(usize),
    Write(usize, u32),
    Csync,
    Mask,
    Restore,
}
use Event::{Csync, Mask, Read, Restore, Write};

std::thread_local! {
    static TRACE: RefCell<Vec<Event>> = const { RefCell::new(Vec::new()) };
    static FLAGS: Cell<(u32, u32)> = const { Cell::new((0, 0)) };
    static LATCHED: Cell<u32> = const { Cell::new(0) };
}

fn record(event: Event) {
    TRACE.with_borrow_mut(|trace| trace.push(event));
}

fn read(address: usize) -> u32 {
    record(Read(address));
    match address {
        CON => {
            let (first, second) = FLAGS.get();
            FLAGS.set((second, 0));
            first
        }
        COUNT => LATCHED.get(),
        _ => unreachable!("unexpected UART1 read"),
    }
}

fn write(address: usize, value: u32) {
    record(Write(address, value));
}

#[derive(Debug)]
struct Local;
impl RxSync for Local {
    fn csync() {
        record(Csync);
    }

    fn with_interrupts_masked<T>(f: impl FnOnce() -> T) -> T {
        record(Mask);
        let result = f();
        record(Restore);
        result
    }
}

fn check(expected: &[Event]) {
    TRACE.with_borrow_mut(|trace| {
        assert_eq!(trace, expected);
        trace.clear();
    });
}

const START: &[Event] = &[
    Write(CON, 0x3400),
    Write(0x12104, 0),
    Write(0x12108, 383),
    Write(0x12110, 60_000),
    // Every restart repeats the following sequence.
    Write(CON, 0x3400),
    Csync,
    Write(0x1211c, 0x01c4_f000),
    Write(0x12120, 0x01c4_f100),
    Write(0x12124, 8),
    Write(CON, 0x14c0),
    Csync,
    Write(CON, 0x41),
];

#[test]
fn idle_claim_and_debug_leave_retained_events_alone() {
    FLAGS.set((u32::MAX, u32::MAX));
    {
        let idle = Uart1::simulated(read, write);
        let _ = format!("{idle:?}");
    }
    check(&[]);
}

#[test]
fn aligned_words_preserve_adjacent_registers_and_clear_upper_bits() {
    // Exercise the same volatile operations as the device with an
    // aligned RAM fixture instead of invoking the trace callbacks.
    const OLD: u32 = 0xaaaa_0012;
    let mut words = [OLD; 12];
    let mut uart = Uart1 {
        base: words.as_mut_ptr().cast(),
        model: None,
    };
    uart.prepare();
    // SAFETY: Only the local fixture receives register stores. No DMA
    // engine sees the address and the array outlives the receiver.
    let mut rx = unsafe { uart.into_rx::<Local>(383, 60_000, 0x01c4_f000..0x01c4_f100, 8) };
    rx.port.write(super::Register::Control, 0xffff_4841);
    assert_eq!(
        rx.capture(),
        Some(Batch {
            bytes: 18,
            watermark: true
        })
    );
    assert_eq!(rx.port.read(super::Register::Control), 0x1441);
    drop(rx);
    assert_eq!(
        words,
        [
            0x3400,
            0,
            383,
            OLD,
            60_000,
            OLD,
            OLD,
            0x01c4_f000,
            0x01c4_f100,
            8,
            OLD,
            OLD
        ]
    );
    check(&[Csync, Csync, Mask, Csync, Restore, Csync]);
}

#[test]
fn restart_rewinds_the_ring_and_drop_stops_reception() {
    let mut uart = Uart1::simulated(read, write);
    uart.prepare();
    // SAFETY: The model records the aligned ring boundaries without
    // dereferencing the addresses or starting physical DMA.
    let mut rx = unsafe { uart.into_rx::<Local>(383, 60_000, 0x01c4_f000..0x01c4_f100, 8) };
    check(START);
    let _ = format!("{rx:?}");
    check(&[]);
    rx.restart();
    check(&START[4..]);
    drop(rx);
    check(&[Write(CON, 0x3400), Csync]);
}

#[test]
fn capture_requires_a_pending_event_under_the_mask() {
    let mut uart = Uart1::simulated(read, write);
    uart.prepare();
    // SAFETY: This simulated ring never receives real DMA writes, even
    // when the receiver is forgotten at the end of the test.
    let mut rx = unsafe { uart.into_rx::<Local>(383, 60_000, 0x01c4_f000..0x01c4_f100, 8) };
    check(START);

    FLAGS.set((0x8041, 0)); // TX pending alone.
    assert_eq!(rx.capture(), None);
    check(&[Read(CON)]);
    FLAGS.set((0x0841, 0x41)); // Timeout disappeared before masking.
    assert_eq!(rx.capture(), None);
    check(&[Read(CON), Mask, Read(CON), Restore]);

    // Use the rechecked watermark flag and only the low 16 count bits.
    for (first, second, count, bytes, watermark) in [
        (0x0841, 0x0841, 0xffff_0003, 3, false),
        (0x0841, 0x4841, 0x1234_0008, 8, true),
        (0x4041, 0x4041, 0x0001_0000, 0, true),
    ] {
        FLAGS.set((first, second));
        LATCHED.set(count);
        assert_eq!(rx.capture(), Some(Batch { bytes, watermark }));
        check(&[
            Read(CON),
            Mask,
            Read(CON),
            Write(CON, 0xc1),
            Csync,
            Write(CON, 0x1441),
            Read(COUNT),
            Restore,
        ]);
    }
    core::mem::forget(rx);
    check(&[]);
}

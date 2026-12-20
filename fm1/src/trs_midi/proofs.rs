//! Model UART1 startup and a reader preempted while staging bytes.
//! Physical bus ordering, flag behavior, and clock progress are assumptions.
#![expect(dead_code, reason = "Kani selects the hardware stubs by name.")]

use super::*;
use crate::Board;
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
        // Drop requests a stop without returning the permanent ring.
        12 => (0x12100, 0x3400),
        13 => CSYNC,
        _ => panic!("unexpected UART1 event"),
    };
    assert_eq!(event, expected);
}

// The snapshot must precede enable. Otherwise a preemption between
// enable and the snapshot can hide a complete turn of HRXCNT.
fn now() -> Stamp {
    let cycles = STEP.load(Relaxed);
    Stamp {
        cycles,
        ticks: !cycles,
    }
}

fn assert_ready(rx: &TrsMidiRx, before_arm: u32) {
    assert_eq!((rx.cursor, rx.available), (0, 0));
    assert_eq!(
        (rx.checked.cycles, rx.checked.ticks),
        (before_arm, !before_arm)
    );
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
    assert_eq!(STEP.load(Relaxed), 0);
    let mut rx = board.trs_midi.into_rx();
    assert_ready(&rx, 2);

    rx.cursor = kani::any();
    rx.available = kani::any();
    rx.checked.cycles = kani::any();
    rx.checked.ticks = kani::any();
    STEP.store(4, Relaxed); // Replay only the DMA sequence.
    rx.restart();
    assert_ready(&rx, 4);

    if kani::any() {
        core::mem::forget(rx);
        assert_eq!(STEP.load(Relaxed), 12);
    } else {
        drop(rx);
        assert_eq!(STEP.load(Relaxed), 14);
    }
}

mod staging {
    use super::*;
    use core::sync::atomic::AtomicBool;

    static STAGED: AtomicBool = AtomicBool::new(false);
    static ARRIVED: AtomicU32 = AtomicU32::new(0);
    static CYCLES: AtomicU32 = AtomicU32::new(0);
    static TICKS: AtomicU32 = AtomicU32::new(0);
    static PROBE: AtomicU32 = AtomicU32::new(0);

    fn status(address: usize) -> u32 {
        if !STAGED.load(Relaxed) {
            return 0;
        }
        // The watermark stays pending even if the count wraps. A short
        // batch is reported by timeout. Unreported bytes are bounded
        // separately below. Feed the high bits into the actual HAL read.
        let count = ARRIVED.load(Relaxed);
        match address {
            0x12100 if count >= 8 => 1 << 14,
            0x12100 if count != 0 => 1 << 11,
            0x12128 => count,
            _ => 0,
        }
    }

    fn ignore_write(_: usize, _: u32) {}

    fn clock() -> Stamp {
        // Start just before wrap to exercise wrapping subtraction.
        let elapsed = |counter: &AtomicU32| {
            if STAGED.load(Relaxed) {
                counter.load(Relaxed)
            } else {
                0
            }
        };
        Stamp {
            cycles: u32::MAX.wrapping_add(elapsed(&CYCLES)),
            ticks: u32::MAX.wrapping_add(elapsed(&TICKS)),
        }
    }

    fn interrupted_copy(_: u8, stage: &mut [u8]) {
        // A lapped copy may contain arbitrary data. Mark one symbolic
        // byte to detect any premature publication to the caller.
        if let Some(byte) = stage.get_mut(PROBE.load(Relaxed) as usize) {
            *byte = 0xcc;
        }
        assert!(!STAGED.swap(true, Relaxed));
    }

    #[kani::proof]
    #[kani::stub(crate::registers::read, status)]
    #[kani::stub(crate::registers::write, ignore_write)]
    #[kani::stub(crate::registers::bus_address, ring_address)]
    #[kani::stub(super::super::Stamp::now, clock)]
    #[kani::stub(super::super::hw::copy, interrupted_copy)]
    fn uart_preempted_copy() {
        // Start with any valid nonempty backlog. Model the actual number
        // of bytes behind the next latch, including whole turns of HRXCNT.
        let queued: u32 = kani::any();
        let arrived: u32 = kani::any();
        let hidden: u32 = kani::any();
        kani::assume((1..=249).contains(&queued) && hidden < 8);
        ARRIVED.store(arrived, Relaxed);

        // With at least one tracking clock, a short interval cannot
        // contain more than 16 * 3,125 bytes plus seven already hidden.
        let cycles: u32 = kani::any();
        let ticks: u32 = kani::any();
        let delayed = cycles >= 16 * 24_000_000 || ticks >= 16 * 100;
        kani::assume(delayed || arrived <= 50_007);
        CYCLES.store(cycles, Relaxed);
        TICKS.store(ticks, Relaxed);

        let mut rx = TrsMidiPort::new().into_rx();
        let cursor: u8 = kani::any();
        rx.cursor = cursor;
        rx.available = queued;
        let mut out = [0xaa; 40];
        let len: usize = kani::any();
        let probe: u32 = kani::any();
        kani::assume((1..=out.len()).contains(&len) && (probe as usize) < out.len());
        PROBE.store(probe, Relaxed);
        let result = rx.try_read(&mut out[..len]);
        assert!(STAGED.load(Relaxed));

        // Test the actual backlog at the original cursor. No bytes
        // from this copy can be deducted until validation succeeds.
        let total = u64::from(queued) + u64::from(arrived);
        if total > 249 || (arrived >= 8 && delayed) {
            assert!(
                result == Err(RxError::Overrun),
                "report a possible lap before returning staged bytes"
            );
            assert!(
                out[probe as usize] == 0xaa,
                "leave the destination unchanged"
            );
            assert!(rx.cursor == 0 && rx.available == 0, "rewind after a gap");
        } else {
            assert!(total + u64::from(hidden) <= 256);
            let n = len.min(32).min(queued as usize);
            assert_eq!(result, Ok(n));
            assert_eq!(
                out[probe as usize],
                if (probe as usize) < n { 0xcc } else { 0xaa }
            );
            assert_eq!(rx.cursor, cursor.wrapping_add(n as u8));
            assert!(
                u64::from(rx.available) + n as u64 == total,
                "retain arrivals during the copy for the next read"
            );
        }
        kani::cover!(total == 249 && hidden == 7 && result.is_ok());
        kani::cover!(arrived == 65_544 && result.is_err());
    }
}

//! Model one capture on an armed UART1. Hardware can change the pending
//! flags between the initial poll and the interrupt-masked recheck.

use super::{Rx, RxSync, Uart1};
use core::{
    marker::PhantomData,
    mem::ManuallyDrop,
    sync::atomic::{AtomicU32, Ordering::Relaxed},
};

static STEP: AtomicU32 = AtomicU32::new(0);
static FIRST: AtomicU32 = AtomicU32::new(0);
static SECOND: AtomicU32 = AtomicU32::new(0);
static COUNT: AtomicU32 = AtomicU32::new(0);

fn read(address: usize) -> u32 {
    match (STEP.fetch_add(1, Relaxed), address) {
        (0, 0x12100) => FIRST.load(Relaxed),
        (2, 0x12100) => SECOND.load(Relaxed),
        (6, 0x12128) => COUNT.load(Relaxed),
        _ => unreachable!("unexpected UART1 read"),
    }
}

fn write(address: usize, value: u32) {
    assert_eq!(address, 0x12100);
    assert!(matches!(
        (STEP.fetch_add(1, Relaxed), value),
        (3, 0x00c1) | (5, 0x1441)
    ));
}

struct Local;
impl RxSync for Local {
    fn csync() {
        assert_eq!(STEP.fetch_add(1, Relaxed), 4);
    }

    fn with_interrupts_masked<T>(f: impl FnOnce() -> T) -> T {
        assert_eq!(STEP.fetch_add(1, Relaxed), 1);
        let result = f();
        // Restore the mask immediately after a disappearing event or
        // after the count read that closes the handshake.
        assert!(matches!(STEP.fetch_add(1, Relaxed), 3 | 7));
        result
    }
}

#[kani::proof]
fn capture_rechecks_flags_and_acknowledges_before_reading_count() {
    let (first, second, word) = kani::any::<(u32, u32, u32)>();
    FIRST.store(first, Relaxed);
    SECOND.store(second, Relaxed);
    COUNT.store(word, Relaxed);

    // Exclude unrelated setup and shutdown traffic from this trace.
    let mut rx = ManuallyDrop::new(Rx::<Local> {
        port: Uart1::simulated(read, write),
        ring: 0x01c4_f000..0x01c4_f100,
        watermark: 8,
        sync: PhantomData,
    });
    let result = rx.capture();
    let steps = STEP.load(Relaxed);
    if first & 0x4800 == 0 {
        assert!(result.is_none() && steps == 1);
    } else if second & 0x4800 == 0 {
        assert!(result.is_none() && steps == 4);
    } else {
        assert_eq!(steps, 8);
        let batch = result.expect("pending threshold or timeout");
        assert_eq!(u32::from(batch.bytes), word & 0xffff);
        assert_eq!(batch.watermark, second & 0x4000 != 0);
    }
}

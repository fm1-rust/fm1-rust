//! Single-core TIMER5 model. Each proof starts with an empty MMIO trace.
#![expect(dead_code, reason = "Kani selects the hardware stubs by name.")]

use super::*;
use crate::registers::*;

static STEP: AtomicU32 = AtomicU32::new(0);
static CON: AtomicU32 = AtomicU32::new(0);

fn timer_read(addr: usize) -> u32 {
    assert!(STEP.fetch_add(1, Relaxed) == 0);
    assert!(addr == 0x10900);
    CON.load(Relaxed)
}

fn timer_write(addr: usize, value: u32) {
    assert!(STEP.fetch_add(1, Relaxed) == 1);
    assert!(addr == 0x10900);
    assert!(value == CON.load(Relaxed) | (1 << 14));
}

// One interrupt acknowledges TIMER5 exactly once. Advance every interrupt
// in normal mode or once per 10,000 / 100 = 100 interrupts in scan mode.
#[kani::proof]
#[kani::stub(crate::registers::read, timer_read)]
#[kani::stub(crate::registers::write, timer_write)]
fn timer5_ack_and_tick() {
    let ticks = kani::any::<u32>();
    let left = kani::any::<u32>();
    CON.store(kani::any(), Relaxed);
    TICKS.store(ticks, Relaxed);
    SUBTICKS.store(left, Relaxed);

    tick();

    assert!(STEP.load(Relaxed) == 2);
    assert!(TICKS.load(Relaxed) == ticks.wrapping_add(u32::from(left <= 1)));
    let next = if left == 1 {
        100
    } else {
        left.saturating_sub(1)
    };
    assert!(SUBTICKS.load(Relaxed) == next);
    kani::cover!(left == 1 && ticks == u32::MAX);
}

// Check the BSP's actual divider handoff, including the point at which
// TIMER5 can issue its first interrupt after each start.
fn clock_write(addr: usize, value: u32) {
    let expected = match STEP.fetch_add(1, Relaxed) {
        0 => (0x10800, 0),
        1 => (0x10808, u32::MAX),
        2 => (0x10804, 0),
        3 => (0x10800, 0x4009),
        4 | 8 => (0x10900, 0x4000),
        5 | 9 => (0x10904, 0),
        6 => (0x10908, 59_999),
        7 => {
            assert_eq!(SUBTICKS.load(Relaxed), 0);
            (0x10900, 0x4019)
        }
        10 => (0x10908, 599),
        11 => {
            assert_eq!(SUBTICKS.load(Relaxed), 100);
            (0x10900, 0x4019)
        }
        13 => (0x10900, CON.load(Relaxed) | 0x4000),
        _ => panic!("unexpected clock write"),
    };
    assert_eq!((addr, value), expected);
}

fn clock_read(addr: usize) -> u32 {
    assert_eq!(STEP.fetch_add(1, Relaxed), 12);
    assert_eq!(addr, 0x10900);
    CON.load(Relaxed)
}

#[kani::proof]
#[kani::stub(crate::registers::read, clock_read)]
#[kani::stub(crate::registers::write, clock_write)]
fn panel_timer_handoff() {
    SUBTICKS.store(kani::any(), Relaxed);
    let mut timers = Timers::start().with_panel_scan_rate();
    assert_eq!(STEP.load(Relaxed), 12);

    // At any point in a scan period, the owner must report exactly
    // the interrupt that advances the clock, including u32 rollover.
    let ticks = kani::any::<u32>();
    let left = kani::any::<u32>();
    kani::assume(left <= 100);
    TICKS.store(ticks, Relaxed);
    SUBTICKS.store(left, Relaxed);
    CON.store(kani::any(), Relaxed);
    let elapsed = timers.on_interrupt();
    assert_eq!(STEP.load(Relaxed), 14);
    assert_eq!(elapsed, left <= 1);
    assert_eq!(timers.ticks(), ticks.wrapping_add(u32::from(elapsed)));
    assert_eq!(
        SUBTICKS.load(Relaxed),
        if left == 1 {
            100
        } else {
            left.saturating_sub(1)
        }
    );
    kani::cover!(left == 1 && ticks == u32::MAX && elapsed);
}

// Clear the 32 configuration words and the interrupt latch before
// activating IRQ 63. It occupies vector slot 63 and the top nibble of
// priority word 7, with eight four-bit fields per word.
fn install_write(addr: usize, value: u32) {
    match STEP.fetch_add(1, Relaxed) {
        i @ 0..32 => assert!(addr == 0x01ee_f100 + 4 * i as usize && value == 0),
        32 => assert!(addr == 0x01ee_f1a4 && value == 0xff),
        33 => {
            assert!(addr == 0x01c7_fe00 + 4 * 63);
            assert!(value == bus_address(fm1_timer5_isr as *const ()));
        }
        34 => assert!(addr == 0x01ee_f11c && value == 3 << 28),
        _ => panic!("unexpected interrupt controller write"),
    }
}

fn enable(value: u32) {
    assert!(STEP.fetch_add(1, Relaxed) == 35);
    assert!(value == 0x300);
}

#[kani::proof]
#[kani::unwind(33)]
#[kani::stub(crate::registers::write, install_write)]
#[kani::stub(fm1_set_icfg, enable)]
fn timer5_enabled_last() {
    install_tick_interrupt();
    assert!(STEP.load(Relaxed) == 36);
}

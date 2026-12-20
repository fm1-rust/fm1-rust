use super::{Timer2, Timer4, Timer5};
use core::num::NonZeroU32;
use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

// Check each command at the board-model boundary. No hardware
// progress, interrupt delivery, or MMIO readback is assumed.
static STEP: AtomicU32 = AtomicU32::new(0);
static DELAY: AtomicU32 = AtomicU32::new(0);

fn observe(address: usize, value: u32) {
    let command = (address, value);
    match STEP.fetch_add(1, Relaxed) {
        0 | 1 | 5 | 6 => assert_eq!(command, (0x10600, 0x4000)),
        2 => assert_eq!(command, (0x10604, 0)),
        3 => {
            let cycles = DELAY.load(Relaxed);
            assert_eq!(command, (0x10608, if cycles == 0 { 1 } else { cycles }));
        }
        4 => assert_eq!(command, (0x10600, 9)),
        _ => unreachable!("unexpected TIMER2 write"),
    }
}

#[kani::proof]
fn timer2_alarm_sequence() {
    let cycles = kani::any::<u32>();
    DELAY.store(cycles, Relaxed);
    let timer = Timer2::simulated(observe);
    assert_eq!(STEP.load(Relaxed), 0);
    let mut alarm = timer.into_alarm();
    assert_eq!(STEP.load(Relaxed), 1);
    alarm.arm_after(cycles);
    assert_eq!(STEP.load(Relaxed), 5);
    alarm.cancel();
    assert_eq!(STEP.load(Relaxed), 6);
    drop(alarm);
    assert_eq!(STEP.load(Relaxed), 7);
}

static SAMPLE: AtomicU32 = AtomicU32::new(0);

fn counter_write(address: usize, value: u32) {
    let expected = match STEP.fetch_add(1, Relaxed) {
        0 => (0x10800, 0),
        1 => (0x10808, u32::MAX),
        2 => (0x10804, 0),
        3 => (0x10800, 0x4009),
        _ => unreachable!("unexpected TIMER4 write"),
    };
    assert_eq!((address, value), expected);
}

fn counter_read(address: usize) -> u32 {
    assert_eq!(STEP.fetch_add(1, Relaxed), 4);
    assert_eq!(address, 0x10804);
    SAMPLE.load(Relaxed)
}

#[kani::proof]
fn timer4_counter_sequence() {
    let cycles = kani::any();
    SAMPLE.store(cycles, Relaxed);
    {
        let clock = Timer4::simulated(counter_read, counter_write);
        assert_eq!(STEP.load(Relaxed), 4);
        assert_eq!(clock.cycles(), cycles);
    }
    assert_eq!(STEP.load(Relaxed), 5);
}

fn periodic_write(address: usize, value: u32) {
    let expected = match STEP.fetch_add(1, Relaxed) {
        0 | 6 => (0x10900, 0x4000),
        1 => (0x10904, 0),
        2 => (0x10908, DELAY.load(Relaxed) - 1),
        3 => (0x10900, 0x4019),
        5 => (0x10900, SAMPLE.load(Relaxed) | 0x4000),
        _ => unreachable!("unexpected TIMER5 write"),
    };
    assert_eq!((address, value), expected);
}

fn periodic_read(address: usize) -> u32 {
    assert_eq!(STEP.fetch_add(1, Relaxed), 4);
    assert_eq!(address, 0x10900);
    SAMPLE.load(Relaxed)
}

#[kani::proof]
fn timer5_periodic_sequence() {
    let Some(counts) = NonZeroU32::new(kani::any()) else {
        return;
    };
    DELAY.store(counts.get(), Relaxed);
    SAMPLE.store(kani::any(), Relaxed);
    let mut timer = Timer5::simulated(periodic_read, periodic_write);
    assert_eq!(STEP.load(Relaxed), 0);
    let ready = timer.prepare_periodic(counts);
    assert_eq!(STEP.load(Relaxed), 3);
    ready.start();
    assert_eq!(STEP.load(Relaxed), 4);
    timer.acknowledge();
    assert_eq!(STEP.load(Relaxed), 6);
    timer.stop();
    assert_eq!(STEP.load(Relaxed), 7);
}

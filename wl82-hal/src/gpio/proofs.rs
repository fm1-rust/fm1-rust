//! Check the port trace against the PA register layout, including the
//! boundaries where the BSP must exclude other writers.

use super::{InterruptMask, Pins, pac};
use core::sync::atomic::{AtomicU32, Ordering::Relaxed};
use embedded_hal::digital::{InputPin, OutputPin, StatefulOutputPin};

static STEP: AtomicU32 = AtomicU32::new(0);
static OUT: AtomicU32 = AtomicU32::new(0);
static INPUT: AtomicU32 = AtomicU32::new(0);

struct Mask;
impl InterruptMask for Mask {
    fn with(update: impl FnOnce()) {
        assert_eq!(STEP.fetch_add(1, Relaxed), 0);
        update();
        assert_eq!(STEP.fetch_add(1, Relaxed), 3);
    }
}

fn read_latch(address: usize) -> u32 {
    assert_eq!(STEP.fetch_add(1, Relaxed), 1);
    assert_eq!(address, 0x50000);
    OUT.load(Relaxed)
}

fn write_latch(address: usize, word: u32) {
    assert_eq!(STEP.fetch_add(1, Relaxed), 2);
    assert_eq!(address, 0x50000);
    OUT.store(word, Relaxed);
}

#[kani::proof]
fn one_masked_update_preserves_other_bits() {
    let before = kani::any::<u32>();
    OUT.store(before, Relaxed);
    let high = {
        let pins = Pins::<pac::Pa, Mask>::simulated(read_latch, write_latch);
        let mut data = pins.p4.into_existing_output();
        assert_eq!(STEP.load(Relaxed), 0);

        let requested = match kani::any::<u8>() {
            0 => {
                let Ok(()) = data.set_low();
                false
            }
            1 => {
                let Ok(()) = data.set_high();
                true
            }
            2 => {
                let Ok(()) = data.toggle();
                before & (1 << 4) == 0
            }
            _ => {
                let high = kani::any::<bool>();
                let Ok(()) = data.set_state(high.into());
                high
            }
        };
        assert_eq!(STEP.load(Relaxed), 4);
        requested
    };
    assert_eq!(STEP.load(Relaxed), 4);
    let after = OUT.load(Relaxed);
    assert_eq!(after & (1 << 4) != 0, high);
    assert_eq!(after & !(1 << 4), before & !(1 << 4));
}

fn sample(address: usize) -> u32 {
    match STEP.fetch_add(1, Relaxed) {
        0 | 1 => {
            assert_eq!(address, 0x50004);
            INPUT.load(Relaxed)
        }
        2 | 3 => {
            assert_eq!(address, 0x50000);
            OUT.load(Relaxed)
        }
        _ => unreachable!("unexpected GPIO sample"),
    }
}

#[kani::proof]
fn input_and_latch_are_independent() {
    let input = kani::any::<u32>();
    let latch = kani::any::<u32>();
    INPUT.store(input, Relaxed);
    OUT.store(latch, Relaxed);
    {
        let pins = Pins::<pac::Pa, Mask>::simulated(sample, |_, _| unreachable!());
        let mut row = pins.p5.into_existing_input();
        let mut data = pins.p4.into_existing_output();
        assert_eq!(STEP.load(Relaxed), 0);
        let Ok(high) = row.is_high();
        assert_eq!(high, input & (1 << 5) != 0);
        let Ok(low) = row.is_low();
        assert_eq!(low, input & (1 << 5) == 0);
        let Ok(high) = data.is_set_high();
        assert_eq!(high, latch & (1 << 4) != 0);
        let Ok(low) = data.is_set_low();
        assert_eq!(low, latch & (1 << 4) == 0);
    }
    assert_eq!(STEP.load(Relaxed), 4);
}

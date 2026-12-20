extern crate alloc;
extern crate std;

use super::{InterruptMask, Pins};
use alloc::{format, vec::Vec};
use core::cell::{Cell, RefCell};
use embedded_hal::digital::{InputPin, OutputPin, PinState, StatefulOutputPin};
use wl82_pac::{Pa, Pb, Ph};

#[derive(Debug, PartialEq)]
enum Event {
    Enter,
    Read,
    Write(u32),
    Restore(bool),
}

std::thread_local! {
    static MASKED: Cell<bool> = const { Cell::new(false) };
    static LATCH: Cell<u32> = const { Cell::new(0xabcd_8000) };
    static TRACE: RefCell<Vec<Event>> = const { RefCell::new(Vec::new()) };
}

#[derive(Debug)]
struct Mask;

impl InterruptMask for Mask {
    fn with(update: impl FnOnce()) {
        let previous = MASKED.replace(true);
        TRACE.with_borrow_mut(|events| events.push(Event::Enter));
        update();
        assert!(MASKED.replace(previous));
        TRACE.with_borrow_mut(|events| events.push(Event::Restore(previous)));
    }
}

#[test]
fn volatile_access_uses_aligned_words_and_preserves_adjacent_registers() {
    // Exercise the device path under Miri. Only this test can construct
    // this bank. Its storage has the same alignment as OUT, IN, and DIR.
    static mut WORDS: [u32; 3] = [0xaaaa_5555, 0x5555_aaaa, 0x1357_2468];
    struct Fixture;
    impl super::private::Sealed for Fixture {}
    impl super::Bank for Fixture {
        const BASE: *const u8 = (&raw mut WORDS).cast();
    }

    let pins = Pins::<_, Mask>::new(Fixture);
    let mut out = pins.p0.into_existing_output();
    let mut input = pins.p1.into_existing_input();
    assert_eq!(input.is_high(), Ok(true));
    assert_eq!(out.is_set_high(), Ok(true));
    assert_eq!(out.toggle(), Ok(()));
    assert_eq!(out.is_set_low(), Ok(true));
    // SAFETY: The fixture is private to this test. No other code can
    // access WORDS, and the pins retain no references into it.
    let words = unsafe { WORDS };
    assert_eq!(words, [0xaaaa_5554, 0x5555_aaaa, 0x1357_2468]);
}

#[test]
fn splitting_assigning_formatting_and_dropping_do_not_access_registers() {
    let pins = Pins::<Pa, Mask>::simulated(|_| unreachable!(), |_, _| unreachable!());
    let _ = format!("{pins:?}");
    let input = pins.p6.into_existing_input();
    let output = pins.p4.into_existing_output();
    let _ = format!("{input:?} {output:?}");
}

#[test]
fn input_samples_the_pad_and_output_reads_the_latch() {
    let pins = Pins::<Pb, Mask>::simulated(
        |address| match address {
            0x50040 => (1 << 5) | (1 << 8),
            0x50044 => (1 << 6) | (1 << 7),
            _ => unreachable!(),
        },
        |_, _| unreachable!(),
    );
    let mut input = pins.p5.into_existing_input();
    let mut output = pins.p6.into_existing_output();
    assert_eq!(input.level(), PinState::Low);
    assert_eq!(input.is_high(), Ok(false));
    assert_eq!(input.is_low(), Ok(true));
    assert_eq!(output.is_set_high(), Ok(false));
    assert_eq!(output.is_set_low(), Ok(true));
    assert_eq!(pins.p7.into_existing_input().is_high(), Ok(true));
    assert_eq!(pins.p8.into_existing_output().is_set_high(), Ok(true));
}

#[test]
fn each_latch_update_masks_one_read_and_write_even_when_nested() {
    use Event::{Enter, Read, Restore, Write};

    let pins = Pins::<Ph, Mask>::simulated(
        |address| {
            assert!(MASKED.get());
            assert_eq!(address, 0x501c0);
            TRACE.with_borrow_mut(|events| events.push(Read));
            LATCH.get()
        },
        |address, value| {
            assert!(MASKED.get());
            assert_eq!(address, 0x501c0);
            LATCH.set(value);
            TRACE.with_borrow_mut(|events| events.push(Write(value)));
        },
    );
    let mut first = pins.p0.into_existing_output();
    let mut last = pins.p15.into_existing_output();
    let check = |expected: &[Event]| {
        TRACE.with_borrow_mut(|events| {
            assert_eq!(events.as_slice(), expected);
            events.clear();
        });
    };

    assert_eq!(first.set_state(PinState::High), Ok(()));
    check(&[Enter, Read, Write(0xabcd_8001), Restore(false)]);
    Mask::with(|| {
        assert_eq!(last.toggle(), Ok(()));
        assert!(MASKED.get());
    });
    check(&[
        Enter,
        Enter,
        Read,
        Write(0xabcd_0001),
        Restore(true),
        Restore(false),
    ]);
    assert_eq!(first.set_low(), Ok(()));
    check(&[Enter, Read, Write(0xabcd_0000), Restore(false)]);
    assert!(!MASKED.get());
}

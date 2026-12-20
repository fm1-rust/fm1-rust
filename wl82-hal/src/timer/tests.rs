extern crate alloc;
extern crate std;

use super::{Alarm, Timer2, Timer4, Timer5};
use alloc::vec::Vec;
use core::{cell::RefCell, num::NonZeroU32};

#[test]
fn handles_can_move_into_the_interrupt_queue() {
    fn require_send<T: Send>() {}
    require_send::<Timer2>();
    require_send::<Alarm>();
    require_send::<Timer4>();
    require_send::<Timer5>();
}

std::thread_local! {
    static WRITES: RefCell<Vec<(usize, u32)>> = const { RefCell::new(Vec::new()) };
}

fn write(address: usize, value: u32) {
    WRITES.with_borrow_mut(|writes| writes.push((address, value)));
}

fn check(expected: &[(usize, u32)]) {
    WRITES.with_borrow_mut(|writes| {
        assert_eq!(writes, expected);
        writes.clear();
    });
}

#[test]
fn counter_reads_cnt_and_keeps_running_after_drop() {
    {
        let clock = Timer4::simulated(
            |addr| {
                assert_eq!(addr, 0x10804);
                u32::MAX
            },
            write,
        );
        check(&[
            (0x10800, 0),
            (0x10808, u32::MAX),
            (0x10804, 0),
            (0x10800, 0x4009),
        ]);
        assert_eq!(clock.cycles(), u32::MAX);
    }
    check(&[]);
}

#[test]
fn interrupted_setup_stays_stopped_and_can_be_retried() {
    let mut timer = Timer5::simulated(
        |addr| {
            assert_eq!(addr, 0x10900);
            0x8019
        },
        write,
    );
    check(&[]);
    {
        let _stopped = timer.prepare_periodic(NonZeroU32::MIN);
    }
    check(&[(0x10900, 0x4000), (0x10904, 0), (0x10908, 0)]);
    let ready = timer.prepare_periodic(NonZeroU32::MAX);
    check(&[(0x10900, 0x4000), (0x10904, 0), (0x10908, u32::MAX - 1)]);
    ready.start();
    timer.acknowledge();
    timer.stop();
    check(&[(0x10900, 0x4019), (0x10900, 0xc019), (0x10900, 0x4000)]);
}

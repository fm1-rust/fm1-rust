//! Run Embassy's USB timers on the RTICX panel clock. TIMER4 timestamps
//! each request at 24 MHz. TIMER5 checks deadlines every 100 us, so a
//! short delay such as the 2 ms after SET_ADDRESS never rounds down to
//! an earlier panel tick. The browser is the only Embassy timer client.

#![forbid(unsafe_code)]

use core::{cell::RefCell, task::Waker};
use critical_section::Mutex;
use embassy_time_driver::Driver;
use embassy_time_queue_utils::queue_generic::ConstGenericQueue;
use fm1::time::{Timers, cycles};

const _: () = assert!(embassy_time_driver::TICK_HZ == Timers::CRYSTAL_HZ as u64);

struct Clock(Mutex<RefCell<State>>);

struct State {
    previous: u32,
    elapsed: u64,
    // RTICX gives every future in the browser task the same waker.
    // Embassy keeps its earliest deadline and wakes the task to repoll.
    queue: ConstGenericQueue<1>,
}

embassy_time_driver::time_driver_impl!(static CLOCK: Clock = Clock(Mutex::new(RefCell::new(State {
    previous: 0,
    elapsed: 0,
    queue: ConstGenericQueue::new(),
}))));

impl State {
    fn sample(&mut self) -> u64 {
        // TIMER4 wraps every 2^32 / 24 MHz, about 179 seconds. The panel
        // interrupt keeps sampling even while the browser is paused, so
        // unsigned subtraction recovers the full interval across rollover.
        let current = cycles();
        let delta = current.wrapping_sub(self.previous);
        self.previous = current;
        self.elapsed = self.elapsed.wrapping_add(u64::from(delta));
        self.elapsed
    }
}

impl Driver for Clock {
    fn now(&self) -> u64 {
        critical_section::with(|cs| self.0.borrow_ref_mut(cs).sample())
    }

    fn schedule_wake(&self, at: u64, waker: &Waker) {
        // TIMER5 is periodic, including when a deadline is already due.
        critical_section::with(|cs| {
            self.0.borrow_ref_mut(cs).queue.schedule_wake(at, waker);
        });
    }
}

/// Service deadlines after RTICX acknowledges the TIMER5 interrupt.
pub(super) fn on_interrupt() {
    critical_section::with(|cs| {
        let mut state = CLOCK.0.borrow_ref_mut(cs);
        let now = state.sample();
        // The RTICX waker only pends the lower-priority dispatcher.
        state.queue.next_expiration(now);
    });
}

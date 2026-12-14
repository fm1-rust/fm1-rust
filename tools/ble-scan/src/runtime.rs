// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! CPU0-only critical sections and time for the standalone scan monitor.

use core::{cell::Cell, task::Waker};
use critical_section::Mutex;
use embassy_time_driver::{Driver, TICK_HZ};
use fm1::time::{Timers, ticks};

unsafe extern "C" {
    fn fm1_ble_irq_save() -> u32;
    fn fm1_set_icfg(saved: u32);
}

struct Cpu0;
critical_section::set_impl!(Cpu0);

// SAFETY: This application runs solely on CPU0 and never starts CPU1.
// The BSP shims mask all local interrupts and restore the saved ICFG
// register, including the already-disabled case for nested sections.
unsafe impl critical_section::Impl for Cpu0 {
    unsafe fn acquire() -> u32 {
        // SAFETY: This returns the previous ICFG and masks CPU0 interrupts.
        unsafe { fm1_ble_irq_save() }
    }

    unsafe fn release(saved: u32) {
        // SAFETY: Each release restores its matching acquire in LIFO order.
        unsafe { fm1_set_icfg(saved) };
    }
}

struct Clock {
    time: Mutex<Cell<(u32, u64)>>,
    alarm: Mutex<Cell<Option<(u64, Waker)>>>,
}

embassy_time_driver::time_driver_impl!(static CLOCK: Clock = Clock {
    time: Mutex::new(Cell::new((0, 0))),
    alarm: Mutex::new(Cell::new(None)),
});

impl Driver for Clock {
    fn now(&self) -> u64 {
        critical_section::with(|cs| self.time.borrow(cs).get().1)
    }

    fn schedule_wake(&self, at: u64, waker: &Waker) {
        // Both futures share a single foreground task. Waking it at the
        // earliest deadline causes it to poll all outstanding timers.
        let wake = waker.clone();
        drop(critical_section::with(|cs| {
            let alarm = self.alarm.borrow(cs);
            let old = alarm.replace(Some((at, wake)));
            if old.as_ref().is_some_and(|(deadline, _)| *deadline < at) {
                alarm.replace(old)
            } else {
                old
            }
        }));
    }
}

/// Extend the wrapping 100 Hz TIMER5 count and service the timer before
/// each poll. The host needs microsecond units for 625 us scan slots.
pub(super) fn advance() {
    const SCALE: u64 = TICK_HZ / Timers::TICK_HZ as u64;
    let wake = critical_section::with(|cs| {
        let time = CLOCK.time.borrow(cs);
        let (previous, now) = time.get();
        let current = ticks();
        let next = now + u64::from(current.wrapping_sub(previous)) * SCALE;
        time.set((current, next));
        let alarm = CLOCK.alarm.borrow(cs);
        let (at, wake) = alarm.take()?;
        if at > next {
            alarm.set(Some((at, wake)));
            return None;
        }
        Some(wake)
    });
    if let Some(waker) = wake {
        waker.wake();
    }
}

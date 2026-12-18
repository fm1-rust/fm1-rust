// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Drive Embassy time from the BSP's TIMER5 clock on CPU0.
//!
//! All Embassy timers belong to the one task polling the TrouBLE runner
//! and the application. A single alarm at their earliest deadline suffices
//! because that task polls all pending futures again when woken. Cancelling
//! the earliest timer can cause one harmless early wake. Other tasks use
//! the independent RTICX delay queue.

use core::{
    cell::Cell,
    sync::atomic::{AtomicU32, Ordering},
    task::Waker,
};
use critical_section::Mutex;
use embassy_time_driver::{Driver, TICK_HZ};
use fm1::time::Timers;

// Keep the microsecond units TrouBLE uses for 625 us BLE slots. Each
// 10 ms BSP tick advances the clock by TICK_HZ / 100 of those units.
const SCALE: u64 = TICK_HZ / Timers::TICK_HZ as u64;
const _: () = assert!(SCALE > 0 && TICK_HZ.is_multiple_of(Timers::TICK_HZ as u64));

struct Clock {
    last: AtomicU32,
    now: Mutex<Cell<u64>>,
    alarm: Mutex<Cell<Option<(u64, Waker)>>>,
}

embassy_time_driver::time_driver_impl!(static CLOCK: Clock = Clock::new());

impl Clock {
    const fn new() -> Self {
        Self {
            last: AtomicU32::new(0),
            now: Mutex::new(Cell::new(0)),
            alarm: Mutex::new(Cell::new(None)),
        }
    }

    // A single caller advances time in each binary. Skip the critical
    // section on the 99 out of 100 column scans between ticks.
    fn advance(&self, tick: u32) {
        let elapsed = tick.wrapping_sub(self.last.load(Ordering::Relaxed));
        if elapsed == 0 {
            return;
        }
        self.last.store(tick, Ordering::Relaxed);
        let delta = u64::from(elapsed) * SCALE;
        let due = critical_section::with(|cs| {
            let clock = self.now.borrow(cs);
            let now = clock.get() + delta;
            clock.set(now);
            let alarm = self.alarm.borrow(cs);
            let (at, wake) = alarm.take()?;
            if now < at {
                alarm.set(Some((at, wake)));
                return None;
            }
            Some(wake)
        });
        if let Some(waker) = due {
            waker.wake();
        }
    }
}

impl Driver for Clock {
    fn now(&self) -> u64 {
        critical_section::with(|cs| self.now.borrow(cs).get())
    }

    fn schedule_wake(&self, at: u64, waker: &Waker) {
        // A tick could arrive between polling the timer and registering
        // its waker. Check the deadline under the same mask as advance().
        // Run executor callbacks (including clone and drop) outside it.
        let replacement = waker.clone();
        let result = critical_section::with(|cs| {
            if at <= self.now.borrow(cs).get() {
                return Err(replacement);
            }
            let alarm = self.alarm.borrow(cs);
            let old = alarm.take();
            let first = old.as_ref().map_or(at, |(prior, _)| at.min(*prior));
            alarm.set(Some((first, replacement)));
            Ok(old)
        });
        if let Err(due) = result {
            due.wake();
        }
    }
}

/// Call from the foreground loop or after RTICX acknowledges TIMER5.
#[cfg(target_os = "none")]
pub(super) fn advance() {
    CLOCK.advance(fm1::time::ticks());
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::{pin::pin, task::Context};
    use embassy_time::Timer;
    use std::{sync::Arc, task::Wake};

    #[derive(Default)]
    struct Count(AtomicU32);

    impl Wake for Count {
        fn wake(self: Arc<Self>) {
            self.0.fetch_add(1, Ordering::Relaxed);
        }
    }

    // Embassy installs one clock per binary. Serialize tests which use
    // the real driver and cancel any alarm left by the previous test.
    fn reset() -> std::sync::MutexGuard<'static, ()> {
        static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let guard = LOCK.lock().unwrap();
        CLOCK.last.store(0, Ordering::Relaxed);
        critical_section::with(|cs| {
            CLOCK.now.borrow(cs).set(0);
            CLOCK.alarm.borrow(cs).take()
        });
        guard
    }

    #[test]
    fn wrapping_tick_and_overdue_registration() {
        let clock = Clock::new();
        let count = Arc::new(Count::default());
        let wake = Waker::from(count.clone());
        clock.advance(u32::MAX);
        let start = clock.now();
        clock.schedule_wake(start + 2 * SCALE, &wake);
        clock.advance(0);
        clock.advance(0);
        assert_eq!(clock.now(), start + SCALE);
        assert_eq!(count.0.load(Ordering::Relaxed), 0);
        clock.advance(1);
        assert_eq!(count.0.load(Ordering::Relaxed), 1);
        // Another timer was polled just before that tick.
        clock.schedule_wake(start + 2 * SCALE, &wake);
        assert_eq!(count.0.load(Ordering::Relaxed), 2);
        clock.advance(2);
        assert_eq!(count.0.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn cancelled_timer_wakes_latest_task_and_remaining_timers_rearm() {
        let _guard = reset();
        let stale = Arc::new(Count::default());
        let live = Arc::new(Count::default());
        {
            let mut first = pin!(Timer::after_millis(10));
            let waker = Waker::from(stale.clone());
            assert!(
                first
                    .as_mut()
                    .poll(&mut Context::from_waker(&waker))
                    .is_pending()
            );
        }
        let mut later = pin!(Timer::after_millis(30));
        let mut sooner = pin!(Timer::after_millis(20));
        let waker = Waker::from(live.clone());
        let mut cx = Context::from_waker(&waker);
        assert!(later.as_mut().poll(&mut cx).is_pending());
        assert!(sooner.as_mut().poll(&mut cx).is_pending());
        CLOCK.advance(1);
        assert_eq!(stale.0.load(Ordering::Relaxed), 0);
        assert_eq!(live.0.load(Ordering::Relaxed), 1);

        // The shorter live timer must take precedence even when polled last.
        assert!(later.as_mut().poll(&mut cx).is_pending());
        assert!(sooner.as_mut().poll(&mut cx).is_pending());
        CLOCK.advance(2);
        assert_eq!(live.0.load(Ordering::Relaxed), 2);
        assert!(later.as_mut().poll(&mut cx).is_pending());
        assert!(sooner.as_mut().poll(&mut cx).is_ready());
        CLOCK.advance(3);
        assert_eq!(live.0.load(Ordering::Relaxed), 3);
        assert!(later.as_mut().poll(&mut cx).is_ready());
    }

    #[test]
    fn host_scans_connects_times_out_and_retries_only_on_wakes() {
        use fm1_bluetooth::hci::{Controller, SimulatedRadio};
        let _guard = reset();
        let radio = &*Box::leak(Box::new(SimulatedRadio::new()));
        let link = Cell::new(None);
        let retry = Cell::new(false);
        let mut monitor = pin!(crate::run(
            Controller::simulated(radio).unwrap(),
            |update| link.set(Some(update)),
            || retry.replace(false),
        ));
        let pending = Arc::new(Count(AtomicU32::new(1)));
        let waker = Waker::from(pending.clone());
        let mut service = || {
            // A dispatcher can coalesce wakes, and a poll can wake itself.
            // Bound the work so a stalled host or busy loop fails this test.
            for _ in 0..64 {
                if pending.0.swap(0, Ordering::Relaxed) == 0 {
                    return link.get().unwrap();
                }
                assert!(
                    monitor
                        .as_mut()
                        .poll(&mut Context::from_waker(&waker))
                        .is_pending()
                );
            }
            panic!("host did not go idle");
        };
        assert_eq!(service().status.0, "SCANNING");
        assert!(crate::startup::published());
        crate::startup::Stage::Visible.mark();
        let mut leds = fm1::panel::Leds::default();
        crate::startup::Indicator::default().show(&mut leds, 0);
        let (first, phase) = crate::startup::activity();
        assert!(first > 0);
        assert_eq!(phase, "WAIT");
        assert_eq!(leds, fm1::panel::Leds::default());
        assert!(radio.scanning());

        // A legacy scan response with the complete Hercules name. The
        // radio IRQ must wake the runner before any new timer tick.
        radio.advertisement(
            b"\x44\x1b\x31\x94\x48\x0e\x4c\xd0\x14\x09DJControl Mix Ultra",
            80,
        );
        assert_eq!(service().seen, 1);
        CLOCK.advance(1);
        assert_eq!(service().status.0, "CONNECTING");
        assert!(!service().encrypted);

        // Leave the peer silent until the 12-second attempt is cancelled.
        // A PLAY tap should restart the same host, with fresh counters.
        CLOCK.advance(1201);
        service();
        CLOCK.advance(1302);
        assert_eq!(service().status.0, "CONN TIMEOUT");
        retry.set(true);
        CLOCK.advance(1308);
        let next = service();
        assert_eq!(next.status.0, "SCANNING");
        assert_eq!(next.round, 2);
        assert_eq!(next.seen, 0);
        assert!(!crate::startup::published());
        assert!(crate::startup::activity().0 > first);
        assert!(radio.scanning());
    }
}

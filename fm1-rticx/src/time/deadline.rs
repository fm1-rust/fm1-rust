//! The free-running TIMER4 counter supplies timestamps. TIMER2 wakes the queue.
use super::{
    TimerSlot,
    queue::{self, Hardware, Queue},
};
use core::cell::RefCell;
use critical_section::Mutex;
use fm1::time::{Alarm, Timers, cycles, ns_to_cycles};
use rtic_time::{
    Timebase,
    embedded_hal_async::delay::DelayNs,
    fugit::{Duration, WrappingInstant},
};
use static_cell::ConstStaticCell;

const HZ: u64 = Timers::CRYSTAL_HZ as u64;

/// A wrapping TIMER4 timestamp in 24 MHz crystal cycles.
pub type DeadlineInstant = WrappingInstant<u32, 1, HZ>;
/// A duration in 24 MHz crystal cycles.
pub type DeadlineDuration = Duration<u32, 1, HZ>;

static QUEUE: Queue<DeadlineClock> = Queue::new();
struct Compare {
    alarm: Alarm,
    at: Option<u32>,
}

static COMPARE: Mutex<RefCell<Option<Compare>>> = Mutex::new(RefCell::new(None));

/// An interrupt-driven clock independent of TIMER5 and the panel scan.
///
/// Import [`super::Timebase`] for `now`, `delay_until`, `delay` and timeouts.
/// Keep deadlines less than 2³¹ cycles (about 89 seconds) ahead. Absolute
/// periodic deadlines can continue across any number of counter rollovers.
///
/// Both start methods return a copyable [`DelayNs`] handle. Each driver can
/// own a copy while the queue retains exclusive access to TIMER2.
///
/// A new pending wait panics on poll if all slots are occupied. A slot becomes
/// available when its wait completes or is dropped. See [`Self::start_with_slots`].
#[derive(Clone, Copy, Debug)]
pub struct DeadlineClock(());

impl DeadlineClock {
    /// Start the queue during RTICX initialization. `PRIORITY` is the TIMER2
    /// interrupt priority (1–8). Waiting tasks resume at their own priorities.
    /// The driver installs its vector and stops TIMER2 when the queue is empty.
    /// Provides 16 timer slots.
    ///
    /// # Panics
    /// Panics if this clock has already started.
    pub fn start<const PRIORITY: u8>(alarm: Alarm) -> Self {
        static SLOTS: ConstStaticCell<[TimerSlot; 16]> =
            ConstStaticCell::new([const { TimerSlot::EMPTY }; 16]);
        Self::start_with_slots::<PRIORITY>(alarm, SLOTS.take())
    }

    /// Start TIMER2 with one caller-supplied slot per outstanding delay or timeout.
    /// Cancel any previously armed alarm and clear its pending flag before enabling IRQ 6.
    ///
    /// # Panics
    /// Panics if the storage is empty or this clock has already started.
    pub fn start_with_slots<const PRIORITY: u8>(
        mut alarm: Alarm,
        slots: &'static mut [TimerSlot],
    ) -> Self {
        const {
            assert!(
                PRIORITY >= 1 && PRIORITY <= 8,
                "RTICX priority must be 1..=8"
            )
        };
        critical_section::with(|cs| {
            QUEUE.initialize(slots);
            // The caller may have armed TIMER2. Stop it before caching None
            // because program(None) skips an unchanged deadline.
            alarm.cancel();
            *COMPARE.borrow_ref_mut(cs) = Some(Compare { alarm, at: None });
            #[cfg(target_os = "none")]
            // SAFETY: Board startup hands out one alarm. Interrupts are masked
            // here and the handler and queue are ready before the vector is enabled.
            unsafe {
                rticx_pi32v2::export::install_timer2(u16::from(PRIORITY))
            };
        });
        Self(())
    }
}

queue::impl_timebase!(DeadlineClock, DeadlineInstant, DeadlineDuration, QUEUE);

impl DelayNs for DeadlineClock {
    // The trait's default microsecond and millisecond delays split long
    // waits into u32 nanosecond chunks. Each spans at most 4.3 seconds,
    // well inside TIMER4's 89-second comparison horizon.
    async fn delay_ns(&mut self, ns: u32) {
        // Round up once. Timebase::delay already adds a tick for the
        // unknown counter phase on each nonzero wait.
        Self::delay(DeadlineDuration::from_ticks(ns_to_cycles(ns))).await;
    }
}

// Positive differences in the wrapping half range are future deadlines.
// An already due deadline needs only the minimum nonzero hardware period.
fn period(now: u32, deadline: u32) -> u32 {
    let delta = deadline.wrapping_sub(now);
    if delta > i32::MAX as u32 {
        1
    } else {
        delta.max(1)
    }
}

impl Hardware for DeadlineClock {
    fn now() -> u32 {
        cycles()
    }

    fn program(deadline: Option<u32>) {
        critical_section::with(|cs| {
            if let Some(compare) = COMPARE.borrow_ref_mut(cs).as_mut()
                && compare.at != deadline
            {
                // A later registration must not restart an already armed compare.
                compare.at = deadline;
                match deadline {
                    Some(at) => compare.alarm.arm_after(period(cycles(), at)),
                    None => compare.alarm.cancel(),
                }
            }
        });
    }
}

/// # Safety
/// Call from the TIMER2 trampoline after queue initialization, with same-priority
/// reentry excluded.
#[cfg(target_os = "none")]
#[unsafe(export_name = "__fm1_rticx_deadline_irq")]
unsafe extern "C" fn interrupt() {
    // Acknowledge the interrupt before processing expired timers.
    DeadlineClock::program(None);
    QUEUE.service();
}

#[cfg(test)]
mod tests {
    use super::{ConstStaticCell, DeadlineClock, DelayNs, Hardware, QUEUE, TimerSlot, period};
    use core::{
        future::Future,
        pin::pin,
        sync::atomic::{AtomicU32, Ordering::Relaxed},
        task::{Context, Waker},
    };
    use fm1::time::Timer2;

    #[test]
    fn deadline_clock_disarms_on_handoff_and_after_the_last_wait() {
        // Observe TIMER2 control writes, including the write-one-to-clear bit.
        static CONTROL: AtomicU32 = AtomicU32::new(0);
        const RUN: u32 = 0x0009;
        const STOP_AND_ACK: u32 = 0x4000;
        let mut alarm = Timer2::simulated(|address, value| {
            if address == 0x10600 {
                CONTROL.store(value, Relaxed);
            }
        })
        .into_alarm();
        alarm.arm_after(1);
        assert_eq!(CONTROL.load(Relaxed), RUN);

        static SLOT: ConstStaticCell<[TimerSlot; 1]> = ConstStaticCell::new([TimerSlot::EMPTY]);
        let mut clock = DeadlineClock::start_with_slots::<3>(alarm, SLOT.take());
        let initial = CONTROL.load(Relaxed);
        // Service an empty queue as the TIMER2 interrupt handler would.
        DeadlineClock::program(None);
        QUEUE.service();
        assert_eq!(
            (initial, CONTROL.load(Relaxed)),
            (STOP_AND_ACK, STOP_AND_ACK)
        );

        // Host TIMER4 stays at zero. Check rounding and reuse the only
        // slot after each pending delay is dropped.
        let mut cx = Context::from_waker(Waker::noop());
        assert!(pin!(clock.delay_ns(0)).poll(&mut cx).is_ready());

        fn scheduled(delay: impl Future<Output = ()>) -> u32 {
            let mut delay = pin!(delay);
            assert!(
                delay
                    .as_mut()
                    .poll(&mut Context::from_waker(Waker::noop()))
                    .is_pending()
            );
            assert_eq!(CONTROL.load(Relaxed), RUN);
            QUEUE.next_deadline().expect("delay armed")
        }

        // At 24 MHz the final value is ceil((2^32 - 1) * 3 / 125) + 1.
        for (ns, ticks) in [(1, 2), (41, 2), (42, 3), (125, 4), (u32::MAX, 103_079_217)] {
            assert_eq!(scheduled(clock.delay_ns(ns)), ticks);
            assert_eq!(QUEUE.next_deadline(), None);
            assert_eq!(CONTROL.load(Relaxed), STOP_AND_ACK);
        }

        // Each of these waits exceeds the half-range of the hardware counter.
        // The first chunk must still fit in the delay_ns input range.
        assert!((1..=103_079_217).contains(&scheduled(clock.delay_us(u32::MAX))));
        assert!((1..=103_079_217).contains(&scheduled(clock.delay_ms(u32::MAX))));
    }

    #[test]
    fn alarm_period_crosses_wrap_and_handles_an_elapsed_deadline() {
        assert_eq!(period(u32::MAX - 23, 24), 48);
        assert_eq!(period(24, u32::MAX - 23), 1);
        assert_eq!(period(42, 42), 1);
        assert_eq!(period(42, 43), 1);
        assert_eq!(period(0, i32::MAX as u32), i32::MAX as u32);
    }
}

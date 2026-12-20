//! Polling policy shared by SPI1 and the USB copy engine. Each driver
//! decides which status retires its transfer, orders memory accesses, and
//! keeps its storage reserved when retirement is uncertain.
#![forbid(unsafe_code)]

#[derive(Debug, Eq, PartialEq)]
pub(crate) enum Decision {
    Pending,
    Complete,
    Expired,
}

/// Relative timeout in TIMER4 crystal ticks. The timer must keep running
/// and the wait must finish before a full counter revolution (about 179 s).
pub(crate) struct Budget {
    start: u32,
    duration: u32,
}

impl Budget {
    pub(crate) fn new(start: u32, duration: u32) -> Self {
        Self { start, duration }
    }

    pub(crate) fn remaining(&self, now: u32) -> u32 {
        self.duration.saturating_sub(now.wrapping_sub(self.start))
    }

    /// Sample status once, after the caller samples TIMER4. An interrupt
    /// can delay the caller past the deadline while the device finishes.
    /// Honor a device error first, then completion, then the timeout.
    #[inline]
    pub(crate) fn poll<E>(
        &self,
        now: u32,
        status: impl FnOnce() -> Result<bool, E>,
    ) -> Result<Decision, E> {
        let expired = self.remaining(now) == 0;
        Ok(if status()? {
            Decision::Complete
        } else if expired {
            Decision::Expired
        } else {
            Decision::Pending
        })
    }
}

#[cfg(test)]
#[test]
fn completion_at_a_wrapped_deadline_wins_unless_the_device_failed() {
    let budget = Budget::new(u32::MAX - 1, 4);
    assert_eq!(budget.remaining(1), 1);
    assert_eq!(budget.remaining(2), 0);
    assert_eq!(budget.remaining(3), 0);
    let poll = |now, status: Result<bool, u32>| budget.poll(now, || status);
    assert_eq!(poll(1, Ok(false)), Ok(Decision::Pending));
    assert_eq!(poll(2, Ok(false)), Ok(Decision::Expired));
    assert_eq!(poll(2, Ok(true)), Ok(Decision::Complete));
    assert_eq!(poll(3, Err(0xa0)), Err(0xa0));
}

#[cfg(kani)]
#[kani::proof]
fn dma_poll_order_and_deadline() {
    use core::cell::Cell;

    let start = kani::any::<u32>();
    let elapsed = kani::any::<u32>();
    let duration = kani::any::<u32>();
    let sample = if kani::any() {
        Err(kani::any::<u32>())
    } else {
        Ok(kani::any::<bool>())
    };
    let budget = Budget::new(start, duration);
    let now = start.wrapping_add(elapsed);
    assert_eq!(budget.remaining(now), duration.saturating_sub(elapsed));

    let clock_read = Cell::new(false);
    let clock = || {
        clock_read.set(true);
        now
    };
    let result = budget.poll(clock(), || {
        assert!(clock_read.replace(false));
        sample
    });
    assert!(!clock_read.get());
    let expected = match sample {
        Err(error) => Err(error),
        Ok(true) => Ok(Decision::Complete),
        Ok(false) if elapsed >= duration => Ok(Decision::Expired),
        Ok(false) => Ok(Decision::Pending),
    };
    assert!(result == expected);
}

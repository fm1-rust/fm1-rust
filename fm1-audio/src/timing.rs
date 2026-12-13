use crate::BLOCK_TICKS;

/// Timing of a single serviced DMA half, in 24 MHz TIMER4 ticks.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DeadlineReport {
    /// Total service time including preemption and post-refill work.
    pub elapsed_ticks: u32,
    /// Time since the previous serviced entry, absent at startup and after a pause.
    pub gap_ticks: Option<u32>,
    /// Time to a successful refill, if the caller sampled it.
    pub commit_ticks: Option<u32>,
    /// The DMA refill itself was late.
    pub late: bool,
}

/// Primary reason for a missed audio deadline.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MissCause {
    /// A late refill or a missed or uncertain DMA interval.
    Dma,
    /// The DAC received filler because the worker had no current block.
    Worker,
    /// Service exhausted its budget or started at least two periods after the last call.
    Service,
}

impl DeadlineReport {
    /// Whether this service contributed to [`crate::Stats::overruns`].
    #[must_use]
    pub fn overrun(self) -> bool {
        self.late
            || self.elapsed_ticks >= BLOCK_TICKS
            || self.gap_ticks.is_some_and(|gap| gap >= 2 * BLOCK_TICKS)
    }

    /// Pass `dma_gap` for a skipped or uncertain interval, and `current` when
    /// the worker supplied the intended block, even if it contains silence.
    /// A DMA miss takes precedence over a missing block or slow service.
    #[must_use]
    pub fn miss_cause(self, dma_gap: bool, current: bool) -> Option<MissCause> {
        if self.late || dma_gap {
            Some(MissCause::Dma)
        } else if !current {
            Some(MissCause::Worker)
        } else {
            self.overrun().then_some(MissCause::Service)
        }
    }
}

/// Tracks uninterrupted gaps in delivery of current PCM to the DAC.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum OutputHealth {
    /// No outstanding gap.
    #[default]
    Current,
    /// Timestamp of the first missed block.
    Gap(u32),
    /// The gap reached the timeout. Stays latched until recovery or reset.
    Starved,
}

impl OutputHealth {
    /// Observe one serviced block. Return `(first_miss, starved)`.
    ///
    /// Use a wrapping clock and a timeout in the same units. Set `accepted`
    /// only for a successful write of current PCM. A filler block counts as
    /// a miss. Skip polls with no released DMA half.
    pub fn update(&mut self, now: u32, accepted: bool, timeout: u32) -> (bool, bool) {
        if accepted {
            self.reset();
            return (false, false);
        }
        let first = *self == Self::Current;
        if first {
            *self = Self::Gap(now);
        }
        if let Self::Gap(start) = *self
            && now.wrapping_sub(start) >= timeout
        {
            *self = Self::Starved;
        }
        (first, *self == Self::Starved)
    }

    /// Discard an outstanding gap when intentionally pausing the stream.
    pub fn reset(&mut self) {
        *self = Self::Current;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Refill, Stats};

    #[test]
    fn deadline_causes_preserve_service_accounting_and_priority() {
        let mut stats = Stats::default();
        let report = stats
            .record_detailed(u32::MAX - 2, Some(1), 2, Refill::Written)
            .expect("serviced");
        assert_eq!(report.gap_ticks, None);
        assert_eq!(report.commit_ticks, Some(4));
        assert_eq!(report.elapsed_ticks, 5);
        assert_eq!(report.miss_cause(false, true), None);
        assert_eq!(report.miss_cause(false, false), Some(MissCause::Worker));
        assert_eq!(report.miss_cause(true, false), Some(MissCause::Dma));
        assert_eq!(stats.overruns, 0);
        let late = stats
            .record_detailed(3, Some(4), 5, Refill::Late)
            .expect("serviced");
        assert_eq!(late.gap_ticks, Some(6));
        assert_eq!(late.commit_ticks, None);
        assert_eq!(late.miss_cause(false, false), Some(MissCause::Dma));
        let slow = stats
            .record_detailed(6, None, 6 + BLOCK_TICKS, Refill::Written)
            .expect("serviced");
        assert_eq!(slow.miss_cause(false, true), Some(MissCause::Service));
        assert_eq!(stats.overruns, 2);
        stats.reset_interval();
        assert_eq!(stats.record_detailed(7, None, 8, Refill::WouldBlock), None);
        let first = stats
            .record_detailed(999_000, None, 999_001, Refill::Written)
            .expect("resumed");
        assert_eq!(first.gap_ticks, None);
        assert!(!first.overrun());
        assert_eq!(
            (
                stats.overruns,
                stats.peak_ticks,
                stats.peak_gap_ticks,
                stats.peak_commit_ticks
            ),
            (2, BLOCK_TICKS, 6, 4)
        );
    }

    #[test]
    fn starvation_latches_until_recovery_or_an_intentional_pause() {
        let mut health = OutputHealth::default();
        let start = u32::MAX - 4;
        assert_eq!(health.update(start, false, 10), (true, false));
        assert_eq!(health.update(4, false, 10), (false, false));
        assert_eq!(health.update(5, false, 10), (false, true));
        assert_eq!(health.update(start, false, 10), (false, true));
        assert_eq!(health.update(1, true, 10), (false, false));
        assert_eq!(health.update(2, false, 0), (true, true));
        health.reset();
        assert_eq!(health.update(100, false, 10), (true, false));
    }
}

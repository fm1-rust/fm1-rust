//! TIMER2 counts the crystal to PRD, raises IRQ 6, and restarts from zero.
use super::Timer;

const CLEAR_PENDING: u32 = 1 << 14;
const COUNT_CRYSTAL: u32 = (2 << 2) | 1;

/// Exclusive handle to TIMER2's counter and period registers.
///
/// Use [`super::Timers::take_alarm`] to acquire it. The interrupt controller
/// determines which core services the alarm. All programming requires unique access.
#[derive(Debug)]
pub struct Alarm {
    timer: Timer<wl82_pac::Timer2>,
}

impl Alarm {
    pub(super) fn new(timer: Timer<wl82_pac::Timer2>) -> Self {
        let mut alarm = Self { timer };
        alarm.cancel();
        alarm
    }

    /// Restart TIMER2 to request an interrupt after the given number of 24 MHz
    /// cycles. Zero requests the earliest interrupt. The flag remains pending
    /// until acknowledged. Call [`Self::cancel`] in the handler for a one-shot.
    pub fn arm_after(&mut self, cycles: u32) {
        self.cancel();
        self.timer.clear_count();
        self.timer.period(cycles.max(1));
        self.timer.control(COUNT_CRYSTAL);
    }

    /// Stop TIMER2 and clear its pending interrupt.
    pub fn cancel(&mut self) {
        self.timer.control(CLEAR_PENDING);
    }
}

impl Drop for Alarm {
    fn drop(&mut self) {
        self.cancel();
    }
}

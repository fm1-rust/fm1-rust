//! TIMER2 counts the crystal to PRD, raises IRQ 6, and restarts from zero.

use wl82_pac as pac;

const CLEAR_PENDING: u32 = 1 << 14;
const COUNT_CRYSTAL: u32 = (2 << 2) | 1;

/// Exclusive TIMER2 ownership before the caller selects a mode.
///
/// Acquiring or dropping this handle leaves the hardware untouched.
/// Moving it into an alarm prevents a second configuration.
///
/// ```compile_fail,E0382
/// fn duplicate(timer: wl82_hal::timer::Timer2) {
///     let first = timer.into_alarm();
///     let second = timer.into_alarm();
/// }
/// ```
#[derive(Debug)]
pub struct Timer2(Backend);

#[derive(Debug)]
enum Backend {
    Hardware(pac::Timer2),
    #[cfg(not(target_arch = "pi32v2"))]
    Model(fn(usize, u32)),
}

enum Register {
    Control,
    Count,
    Period,
}

impl Timer2 {
    /// Move the PAC handle into the driver without accessing the registers.
    #[must_use]
    pub fn new(timer: pac::Timer2) -> Self {
        Self(Backend::Hardware(timer))
    }

    /// Route writes to a host board model. The callback receives an absolute
    /// byte address and one 32-bit word. This constructor is absent on pi32v2.
    #[cfg(not(target_arch = "pi32v2"))]
    #[must_use]
    pub fn simulated(write: fn(usize, u32)) -> Self {
        Self(Backend::Model(write))
    }

    /// Stop any previous count and acknowledge a retained interrupt.
    #[must_use]
    pub fn into_alarm(self) -> Alarm {
        let mut alarm = Alarm(self);
        alarm.cancel();
        alarm
    }

    fn write(&mut self, register: Register, value: u32) {
        match &mut self.0 {
            Backend::Hardware(timer) => {
                // SAFETY: The PAC selects aligned, writable 32-bit TIMER2
                // registers. The alarm owns the block and writes complete
                // control words. CNT and PRD change only while stopped.
                unsafe {
                    match register {
                        Register::Control => timer.con().write_with_zero(|w| w.bits(value)),
                        Register::Count => timer.cnt().write_with_zero(|w| w.bits(value)),
                        Register::Period => timer.prd().write_with_zero(|w| w.bits(value)),
                    };
                }
            }
            #[cfg(not(target_arch = "pi32v2"))]
            Backend::Model(write) => {
                let offset = match register {
                    Register::Control => 0,
                    Register::Count => 4,
                    Register::Period => 8,
                };
                write(pac::Timer2::ptr().addr().wrapping_add(offset), value);
            }
        }
    }
}

/// A crystal-clocked TIMER2 alarm. The caller routes and masks IRQ 6.
///
/// Programming requires exclusive access. Dropping the alarm stops the
/// counter and clears the pending flag. The PAC claim lasts until reset.
///
/// ```compile_fail,E0277
/// fn require_sync<T: Sync>() {}
/// require_sync::<wl82_hal::timer::Alarm>();
/// ```
#[derive(Debug)]
pub struct Alarm(Timer2);

impl Alarm {
    /// Restart the count for a relative delay in crystal cycles.
    ///
    /// Zero requests the earliest interrupt. TIMER2 reloads automatically.
    /// For a one-shot, call [`Self::cancel`] in the interrupt handler.
    pub fn arm_after(&mut self, cycles: u32) {
        self.cancel();
        self.0.write(Register::Count, 0);
        self.0.write(Register::Period, cycles.max(1));
        self.0.write(Register::Control, COUNT_CRYSTAL);
    }

    /// Stop TIMER2 and acknowledge any pending interrupt in a single write.
    pub fn cancel(&mut self) {
        self.0.write(Register::Control, CLEAR_PENDING);
    }
}

impl Drop for Alarm {
    fn drop(&mut self) {
        self.cancel();
    }
}

#[cfg(test)]
mod tests {
    use super::{Alarm, Timer2};

    #[test]
    fn handles_can_move_into_the_interrupt_queue() {
        fn require_send<T: Send>() {}
        require_send::<Timer2>();
        require_send::<Alarm>();
    }
}

#[cfg(kani)]
mod proofs {
    use super::Timer2;
    use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

    // Check each command at the board-model boundary. No hardware
    // progress, interrupt delivery, or MMIO readback is assumed.
    static STEP: AtomicU32 = AtomicU32::new(0);
    static DELAY: AtomicU32 = AtomicU32::new(0);

    fn observe(address: usize, value: u32) {
        let command = (address, value);
        match STEP.fetch_add(1, Relaxed) {
            0 | 1 | 5 | 6 => assert_eq!(command, (0x10600, 0x4000)),
            2 => assert_eq!(command, (0x10604, 0)),
            3 => {
                let cycles = DELAY.load(Relaxed);
                assert_eq!(command, (0x10608, if cycles == 0 { 1 } else { cycles }));
            }
            4 => assert_eq!(command, (0x10600, 9)),
            _ => unreachable!("unexpected TIMER2 write"),
        }
    }

    #[kani::proof]
    fn timer2_alarm_sequence() {
        let cycles = kani::any::<u32>();
        DELAY.store(cycles, Relaxed);
        let timer = Timer2::simulated(observe);
        assert_eq!(STEP.load(Relaxed), 0);
        let mut alarm = timer.into_alarm();
        assert_eq!(STEP.load(Relaxed), 1);
        alarm.arm_after(cycles);
        assert_eq!(STEP.load(Relaxed), 5);
        alarm.cancel();
        assert_eq!(STEP.load(Relaxed), 6);
        drop(alarm);
        assert_eq!(STEP.load(Relaxed), 7);
    }
}

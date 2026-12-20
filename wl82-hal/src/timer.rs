//! Crystal-clocked timers. The board supplies the crystal frequency, routes
//! interrupts, and serializes access between tasks and interrupt handlers.

use core::{num::NonZeroU32, ops::Deref};
use wl82_pac::{self as pac, Periph, PeripheralSpec, timer0::RegisterBlock};

const CLEAR_PENDING: u32 = 1 << 14;
const COUNT_CRYSTAL: u32 = (2 << 2) | 1;
// The WL82 divider selector is non-linear. Code 1 selects crystal / 4.
const DIVIDE_BY_FOUR: u32 = 1 << 4;

#[derive(Debug)]
enum Backend<T> {
    Hardware(T),
    #[cfg(not(target_arch = "pi32v2"))]
    Model {
        read: fn(usize) -> u32,
        write: fn(usize, u32),
    },
}

enum Register {
    Control,
    Count,
    Period,
}

// Only the concrete timer drivers below can issue register writes. The
// shared PAC layout does not make the timers interchangeable at the API.
impl<P: PeripheralSpec<RB = RegisterBlock>> Backend<Periph<P>>
where
    Periph<P>: Deref<Target = RegisterBlock>,
{
    fn write(&mut self, register: Register, value: u32) {
        match self {
            Self::Hardware(timer) => {
                // SAFETY: The PAC selects aligned, writable 32-bit registers
                // in the owned timer. Each driver supplies complete control
                // words and updates CNT and PRD only while stopped.
                unsafe {
                    match register {
                        Register::Control => timer.con().write_with_zero(|w| w.bits(value)),
                        Register::Count => timer.cnt().write_with_zero(|w| w.bits(value)),
                        Register::Period => timer.prd().write_with_zero(|w| w.bits(value)),
                    };
                }
            }
            #[cfg(not(target_arch = "pi32v2"))]
            Self::Model { write, .. } => {
                let offset = match register {
                    Register::Control => 0,
                    Register::Count => 4,
                    Register::Period => 8,
                };
                write(P::ADDRESS.wrapping_add(offset), value);
            }
        }
    }
}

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
pub struct Timer2(Backend<pac::Timer2>);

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
        Self(Backend::Model { read: |_| 0, write })
    }

    /// Stop any previous count and acknowledge a retained interrupt.
    #[must_use]
    pub fn into_alarm(self) -> Alarm {
        let mut alarm = Alarm(self.0);
        alarm.cancel();
        alarm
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
pub struct Alarm(Backend<pac::Timer2>);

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

/// A free-running TIMER4 counter with one count per crystal cycle.
///
/// Startup resets the phase. Dropping the handle leaves the clock running
/// for board services which share its read-only count.
#[derive(Debug)]
pub struct Timer4(Backend<pac::Timer4>);

impl Timer4 {
    /// Start at zero and wrap after the full 32-bit count.
    #[must_use]
    pub fn start(timer: pac::Timer4) -> Self {
        Self::start_on(Backend::Hardware(timer))
    }

    /// Start on a host register model using absolute byte addresses.
    #[cfg(not(target_arch = "pi32v2"))]
    #[must_use]
    pub fn simulated(read: fn(usize) -> u32, write: fn(usize, u32)) -> Self {
        Self::start_on(Backend::Model { read, write })
    }

    fn start_on(mut timer: Backend<pac::Timer4>) -> Self {
        // Match the FM-1 startup order. Install the full range before
        // clearing the count, then clear any retained IRQ as counting starts.
        timer.write(Register::Control, 0);
        timer.write(Register::Period, u32::MAX);
        timer.write(Register::Count, 0);
        timer.write(Register::Control, CLEAR_PENDING | COUNT_CRYSTAL);
        Self(timer)
    }

    /// Sample the counter. Use `wrapping_sub` for intervals shorter than a wrap.
    #[must_use]
    pub fn cycles(&self) -> u32 {
        match &self.0 {
            Backend::Hardware(timer) => timer.cnt().read().bits(),
            #[cfg(not(target_arch = "pi32v2"))]
            Backend::Model { read, .. } => read(pac::Timer4::ptr().addr().wrapping_add(4)),
        }
    }
}

/// Periodic TIMER5 interrupts (IRQ 63) at one count per four crystal cycles.
///
/// Mask the interrupt while changing the period. Dropping this handle
/// leaves the timer alone, including when the board owns the interrupt.
#[derive(Debug)]
pub struct Timer5(Backend<pac::Timer5>);

impl Timer5 {
    /// Crystal cycles per count in periodic mode.
    pub const DIVISOR: u32 = 4;

    /// Take ownership without disturbing the current configuration.
    #[must_use]
    pub fn new(timer: pac::Timer5) -> Self {
        Self(Backend::Hardware(timer))
    }

    /// Use a host register model with absolute byte addresses.
    #[cfg(not(target_arch = "pi32v2"))]
    #[must_use]
    pub fn simulated(read: fn(usize) -> u32, write: fn(usize, u32)) -> Self {
        Self(Backend::Model { read, write })
    }

    /// Stop the counter and clear any pending interrupt.
    pub fn stop(&mut self) {
        self.0.write(Register::Control, CLEAR_PENDING);
    }

    /// Stop, acknowledge, and set the period in crystal / 4 counts.
    ///
    /// The timer remains stopped until [`Prepared::start`]. This gives the
    /// caller time to initialize the state used by the interrupt handler.
    pub fn prepare_periodic(&mut self, counts: NonZeroU32) -> Prepared<'_> {
        self.stop();
        self.0.write(Register::Count, 0);
        // TIMER5 counts from zero through PRD inclusive. NonZeroU32
        // guarantees that subtracting one cannot underflow.
        self.0.write(Register::Period, counts.get().wrapping_sub(1));
        Prepared(&mut self.0)
    }

    /// Clear the pending bit while preserving the running configuration.
    /// The caller must serialize this update with other uses of TIMER5.
    pub fn acknowledge(&mut self) {
        match &mut self.0 {
            Backend::Hardware(timer) => {
                // SAFETY: Only the owner updates this aligned TIMER5 control
                // register. Setting CLEAR_PENDING preserves the clock and mode.
                unsafe { timer.con().modify(|_, w| w.clear_pending().set_bit()) };
            }
            #[cfg(not(target_arch = "pi32v2"))]
            Backend::Model { read, write } => {
                let address = pac::Timer5::ptr().addr();
                write(address, read(address) | CLEAR_PENDING);
            }
        }
    }
}

/// A configured TIMER5 held stopped by an exclusive borrow.
///
/// Dropping this value without starting leaves TIMER5 stopped.
///
/// ```compile_fail,E0499
/// fn reconfigure(timer: &mut wl82_hal::timer::Timer5) {
///     let ready = timer.prepare_periodic(core::num::NonZeroU32::MIN);
///     timer.stop();
///     ready.start();
/// }
/// ```
#[derive(Debug)]
#[must_use = "TIMER5 remains stopped until start is called"]
pub struct Prepared<'a>(&'a mut Backend<pac::Timer5>);

impl Prepared<'_> {
    /// Clear any pending event and start the periodic counter.
    pub fn start(self) {
        self.0.write(
            Register::Control,
            CLEAR_PENDING | DIVIDE_BY_FOUR | COUNT_CRYSTAL,
        );
    }
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

// The host register model must cost no storage on the device.
#[cfg(target_arch = "pi32v2")]
const _: () = {
    assert!(size_of::<Timer2>() == 0);
    assert!(size_of::<Alarm>() == 0);
    assert!(size_of::<Timer4>() == 0);
    assert!(size_of::<Timer5>() == 0);
};

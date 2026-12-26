// SPDX-FileCopyrightText: 2026 Julius Vitkauskas
// SPDX-License-Identifier: MIT-0
//! AC791N timers referenced to the 24 MHz crystal.

pub use wl82_hal::timer::{Alarm, Timer2};

use crate::{Token, panel::Controls, registers::write};
use core::{
    num::NonZeroU32,
    sync::atomic::{AtomicU32, Ordering::Relaxed},
};
use embedded_hal::delay::DelayNs;
use wl82_hal::timer::{Timer4, Timer5};

const ICFG_WORDS: usize = 0x01ee_f100;
const SOURCE: usize = wl82_pac::Interrupt::TIMER5 as usize;
static TICKS: AtomicU32 = AtomicU32::new(0);
// Zero selects the ordinary 100 Hz interrupt. Otherwise count down scan interrupts.
static SUBTICKS: AtomicU32 = AtomicU32::new(0);
const SCANS_PER_TICK: u32 = Controls::SCAN_HZ / Timers::TICK_HZ;

unsafe extern "C" {
    fn fm1_timer5_isr();
    fn fm1_set_icfg(value: u32);
}

/// Called by the TIMER5 assembly entry (Rust has no pi32v2 interrupt ABI).
#[cfg(any(fm1, test))]
#[cfg_attr(fm1, unsafe(no_mangle))]
pub(crate) extern "C" fn rust_timer5_tick() {
    tick();
}

#[cfg(any(fm1, test, kani))]
fn tick() {
    // The interrupt trampoline has no Timers borrow. Acknowledge only
    // the pending flag, with the BSP's interrupt-masked update of CON.
    crate::registers::set(wl82_pac::Timer5::ptr().addr(), 0x4000);
    advance_tick();
}

fn advance_tick() -> bool {
    match SUBTICKS.load(Relaxed) {
        0 => {}
        1 => SUBTICKS.store(SCANS_PER_TICK, Relaxed),
        n => {
            SUBTICKS.store(n.wrapping_sub(1), Relaxed);
            return false;
        }
    }
    TICKS.store(TICKS.load(Relaxed).wrapping_add(1), Relaxed);
    true
}

/// Clock frequencies are fixed for this boot configuration.
#[derive(Debug)]
pub struct Timers {
    _core: Token,
    clock: Timer4,
    tick: Timer5,
}
impl Timers {
    /// TIMER4 crystal counts per second.
    pub const CRYSTAL_HZ: u32 = 24_000_000;
    /// Logical clock ticks per second, including in panel scan mode.
    pub const TICK_HZ: u32 = 100;

    // TIMER5 divides the crystal before counting. At 6 MHz each 10 ms
    // tick spans 60,000 counts and each 100 us panel scan spans 600.
    const COUNT_HZ: u32 = Self::CRYSTAL_HZ / Timer5::DIVISOR;
    const TICK_COUNTS: NonZeroU32 =
        NonZeroU32::new(Self::COUNT_HZ / Self::TICK_HZ).expect("a tick spans at least one count");
    const SCAN_COUNTS: NonZeroU32 = NonZeroU32::new(Self::COUNT_HZ / Controls::SCAN_HZ)
        .expect("a panel scan spans at least one count");

    pub(crate) fn start(
        #[cfg(fm1)] clock: wl82_pac::Timer4,
        #[cfg(fm1)] tick: wl82_pac::Timer5,
    ) -> Self {
        #[cfg(fm1)]
        let clock = Timer4::start(clock);
        #[cfg(not(fm1))]
        let clock = Timer4::simulated(crate::registers::read, write);
        SUBTICKS.store(0, Relaxed);
        #[cfg(fm1)]
        let mut tick = Timer5::new(tick);
        #[cfg(not(fm1))]
        let mut tick = Timer5::simulated(crate::registers::read, write);
        tick.prepare_periodic(Self::TICK_COUNTS).start();
        Self {
            _core: Token::new(),
            clock,
            tick,
        }
    }

    /// Acknowledge TIMER5 once when the application owns its vector.
    ///
    /// Returns true exactly when the 100 Hz clock advances, even at rollover.
    /// Scan one column on every panel interrupt, including those returning false.
    pub fn on_interrupt(&mut self) -> bool {
        crate::registers::with_interrupts_masked(|| self.tick.acknowledge());
        advance_tick()
    }

    /// Configure TIMER5 to interrupt once per panel column (100 µs). Call during
    /// setup while the TIMER5 vector is masked. The public clock keeps its 10 ms unit.
    #[must_use]
    pub fn with_panel_scan_rate(mut self) -> Self {
        let ready = self.tick.prepare_periodic(Self::SCAN_COUNTS);
        // The first scan interrupt must see the new software divider.
        SUBTICKS.store(SCANS_PER_TICK, Relaxed);
        ready.start();
        self
    }

    /// Free-running 24 MHz count. Use `wrapping_sub` across rollover.
    #[must_use]
    pub fn cycles(&self) -> u32 {
        self.clock.cycles()
    }
    /// Wrapping interrupt count, in 10 ms units.
    #[must_use]
    pub fn ticks(&self) -> u32 {
        ticks()
    }
}

/// Read the wrapping 100 Hz tick count from any task on CPU0.
#[must_use]
pub fn ticks() -> u32 {
    TICKS.load(Relaxed)
}

pub(crate) fn install_tick_interrupt() {
    // crt0 left global interrupts masked. Initialize the controller once,
    // before user code can install other handlers.
    #[allow(
        clippy::arithmetic_side_effects,
        reason = "There are 32 aligned interrupt configuration words."
    )]
    for i in 0..32 {
        write(ICFG_WORDS + 4 * i, 0);
    }
    write(0x01ee_f1a4, 0xff);
    write(
        0x01c7_fe00 + 4 * SOURCE,
        crate::registers::bus_address(fm1_timer5_isr as *const ()),
    );
    write(ICFG_WORDS + 4 * (SOURCE / 8), 3 << (4 * (SOURCE % 8)));
    // SAFETY: CPU0 entered with IRQs masked. The TIMER5 vector and its priority
    // are installed, and the other sources have been disabled above.
    unsafe { fm1_set_icfg(0x300) };
}

/// Read the free-running TIMER4 crystal counter after board startup.
/// CPU1 may also read CNT after CPU0 has signaled that initialization is complete.
/// Neither core may reconfigure TIMER4 while the other is sampling it.
/// The counter wraps every 2³² cycles (about 179 seconds). A host has no running counter.
#[inline(always)] // Keep the CPU1 audio worker entirely in SRAM.
#[must_use]
pub fn cycles() -> u32 {
    #[cfg(any(fm1, test))]
    {
        // TIMER4 runs continuously. Both cores and interrupt handlers share
        // only read access to CNT after the owner starts it.
        crate::registers::read(wl82_pac::Timer4::ptr().addr().wrapping_add(4))
    }
    #[cfg(not(any(fm1, test)))]
    {
        0
    }
}
pub(crate) fn wait_cycles(span: u32) {
    // The host timer can advance by a full millisecond per read. Record
    // the requested ticks before that rounding hides short settling delays.
    #[cfg(all(test, feature = "bluetooth"))]
    crate::test_board::record_wait(span);
    let start = cycles();
    while cycles().wrapping_sub(start) < span {}
}

/// Convert nanoseconds to whole 24 MHz crystal cycles, rounding up.
/// A relative wait that samples a running counter must also allow one
/// cycle for uncertainty about when the next tick will occur.
#[must_use]
#[allow(
    clippy::arithmetic_side_effects,
    reason = "The result is at most ceil(u32::MAX * 3 / 125)."
)]
pub const fn ns_to_cycles(ns: u32) -> u32 {
    // 24 MHz = 3 cycles per 125 ns. Split before multiplying to fit a u32.
    (ns / 125) * 3 + ((ns % 125) * 3).div_ceil(125)
}
impl DelayNs for Timers {
    #[allow(
        clippy::arithmetic_side_effects,
        reason = "The maximum converted duration leaves room for the extra tick."
    )]
    fn delay_ns(&mut self, ns: u32) {
        // An extra tick covers starting immediately before a counter transition.
        wait_cycles(ns_to_cycles(ns) + 1);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn delay_rounds_up_without_overflow() {
        for ns in [0, 1, 41, 42, 124, 125, 126, u32::MAX] {
            assert_eq!(
                u64::from(super::ns_to_cycles(ns)),
                (u64::from(ns) * 3).div_ceil(125)
            );
        }
    }
}

#[cfg(kani)]
mod proofs;

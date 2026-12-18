// SPDX-FileCopyrightText: 2026 Julius Vitkauskas
// SPDX-License-Identifier: MIT-0
//! AC791N timers referenced to the 24 MHz crystal.

mod alarm;
pub use alarm::Alarm;

use crate::{Token, panel::Controls, registers::write};
use core::sync::atomic::{AtomicU32, Ordering::Relaxed};
use embedded_hal::delay::DelayNs;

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

/// Called exclusively by the C interrupt trampoline (Rust has no pi32v2 interrupt ABI).
#[cfg(any(fm1, test))]
#[cfg_attr(fm1, unsafe(no_mangle))]
pub(crate) extern "C" fn rust_timer5_tick() {
    tick();
}

fn tick() {
    // The interrupt trampoline has no Timers borrow. Acknowledge only
    // the pending flag, with the BSP's interrupt-masked update of CON.
    crate::registers::set(wl82_pac::Timer5::ptr().addr(), 0x4000);
    match SUBTICKS.load(Relaxed) {
        0 => {}
        1 => SUBTICKS.store(SCANS_PER_TICK, Relaxed),
        n => {
            SUBTICKS.store(n.wrapping_sub(1), Relaxed);
            return;
        }
    }
    TICKS.store(TICKS.load(Relaxed).wrapping_add(1), Relaxed);
}

// A real timer owns its PAC handle. The host fixture uses the same type
// and base address, but routes writes to the simulated register file.
#[derive(Debug)]
struct Timer<P> {
    #[cfg(fm1)]
    raw: P,
    #[cfg(not(fm1))]
    mock: core::marker::PhantomData<P>,
}

impl<P> Timer<P> {
    fn new(#[cfg(fm1)] raw: P) -> Self {
        Self {
            #[cfg(fm1)]
            raw,
            #[cfg(not(fm1))]
            mock: core::marker::PhantomData,
        }
    }
}

impl<const BASE: usize> Timer<wl82_pac::Periph<wl82_pac::timer0::RegisterBlock, BASE>> {
    fn control(&mut self, value: u32) {
        #[cfg(fm1)]
        // SAFETY: The driver writes a complete control word to its own
        // timer, including an explicit pending-bit acknowledgement.
        unsafe {
            self.raw.con().write_with_zero(|w| w.bits(value));
        }
        #[cfg(not(fm1))]
        write(BASE, value);
    }

    fn clear_count(&mut self) {
        #[cfg(fm1)]
        // SAFETY: The counter is stopped before resetting its phase.
        unsafe {
            self.raw.cnt().write_with_zero(|w| w.bits(0));
        }
        #[cfg(not(fm1))]
        write(BASE.wrapping_add(4), 0);
    }

    fn period(&mut self, value: u32) {
        #[cfg(fm1)]
        // SAFETY: Each caller stops the counter before replacing PRD.
        unsafe {
            self.raw.prd().write_with_zero(|w| w.bits(value));
        }
        #[cfg(not(fm1))]
        write(BASE.wrapping_add(8), value);
    }
}

/// Clock frequencies are fixed for this boot configuration.
#[derive(Debug)]
pub struct Timers {
    _core: Token,
    alarm: Option<Timer<wl82_pac::Timer2>>,
    _clock: Timer<wl82_pac::Timer4>,
    tick: Timer<wl82_pac::Timer5>,
}
impl Timers {
    /// TIMER4 crystal counts per second.
    pub const CRYSTAL_HZ: u32 = 24_000_000;
    /// Logical clock ticks per second, including in panel scan mode.
    pub const TICK_HZ: u32 = 100;

    pub(crate) fn start(
        #[cfg(fm1)] alarm: wl82_pac::Timer2,
        #[cfg(fm1)] clock: wl82_pac::Timer4,
        #[cfg(fm1)] tick: wl82_pac::Timer5,
    ) -> Self {
        let mut clock: Timer<wl82_pac::Timer4> = Timer::new(
            #[cfg(fm1)]
            clock,
        );
        clock.control(0);
        clock.period(u32::MAX);
        clock.clear_count();
        clock.control(0x4009);
        SUBTICKS.store(0, Relaxed);
        let mut timers = Self {
            _core: Token::new(),
            alarm: Some(Timer::new(
                #[cfg(fm1)]
                alarm,
            )),
            _clock: clock,
            tick: Timer::new(
                #[cfg(fm1)]
                tick,
            ),
        };
        timers.tick.control(0x4000);
        timers.tick.clear_count();
        timers.tick.period(Self::CRYSTAL_HZ / 4 / Self::TICK_HZ - 1);
        timers.tick.control(0x4019);
        timers
    }

    /// Take the independent TIMER2 alarm once. TIMER4 and TIMER5 keep running.
    #[must_use]
    pub fn take_alarm(&mut self) -> Option<Alarm> {
        self.alarm.take().map(Alarm::new)
    }

    /// Acknowledge TIMER5 and advance the 100 Hz clock when due. Call once per interrupt
    /// when the application owns the vector.
    pub fn on_interrupt(&mut self) {
        tick();
    }

    /// Configure TIMER5 to interrupt once per panel column (100 µs). Call during
    /// setup while the TIMER5 vector is masked. The public clock keeps its 10 ms unit.
    #[must_use]
    pub fn with_panel_scan_rate(mut self) -> Self {
        self.tick.control(0x4000);
        self.tick.clear_count();
        self.tick
            .period(Self::CRYSTAL_HZ / 4 / Controls::SCAN_HZ - 1);
        SUBTICKS.store(SCANS_PER_TICK, Relaxed);
        self.tick.control(0x4019);
        self
    }

    /// Free-running 24 MHz count. Use `wrapping_sub` across rollover.
    #[must_use]
    pub fn cycles(&self) -> u32 {
        cycles()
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

/// Read the free-running TIMER4 crystal counter from any CPU0 task after board startup.
/// The counter wraps every 2³² cycles (about 179 seconds). A host has no running counter.
#[must_use]
pub fn cycles() -> u32 {
    #[cfg(any(fm1, test))]
    {
        // TIMER4 runs continuously. Tasks and interrupt handlers share
        // only read access to CNT after the owner starts it.
        crate::registers::read(wl82_pac::Timer4::ptr().addr().wrapping_add(4))
    }
    #[cfg(not(any(fm1, test)))]
    {
        0
    }
}
pub(crate) fn wait_cycles(span: u32) {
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

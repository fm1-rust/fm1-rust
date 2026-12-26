//! Wait for a USB0 peer without advertising a device or starting a host session.
//!
//! USB 2.0 sections 7.1.5.1 and 7.1.7.3 describe speed identification
//! and connection debounce. A peripheral pulls one data line high. A
//! downstream host port pulls both low, just like the FM-1's own bias
//! on an empty cable. The WL82 can separately test for an external
//! pull-down on D+. Only enumeration confirms the peer's role.

use super::{CON0, Detach, IO, Timers, UsbPort, csync, cycles, detach, read, write};
use crate::registers::with_interrupts_masked;

#[cfg(kani)]
mod proofs;

// AC79 SDK, chip/wl82/AC79_AIoT_SDK, include_lib/driver/cpu/wl82/asm/usb.h
// and cpu/wl82/liba/cpu.a, usb_hotplug_enable(0, 3) and usb_hotplug_detect
// with config_otg_slave_detect_method_2 = 0.
// https://github.com/tuya/TuyaOpen-JieLi/tree/8521d32608e3723b4016b1bf5a5e93c5de5674bc/chip/wl82/AC79_AIoT_SDK
//
// USB_IO_CON0 selects input direction, both digital input paths, and
// both pull-downs. Leave the pads on USB0 with both pull-ups disabled.
const INPUT: u32 = (1 << 3) | (1 << 2);
const PULL_DOWN: u32 = (1 << 5) | (1 << 4);
const DIGITAL: u32 = (1 << 10) | (1 << 9);
const DIGITAL_HIGH: u32 = (1 << 14) | (1 << 13);

// USB_CON0 lets the PHY observe the bus while the serial interface
// engine (SIE) stays in reset. CHKDPO is active low.
const PHY_ON: u32 = 1;
const USB_NRST: u32 = 1 << 2;
const PDCHKDP: u32 = 1 << 9;
const CLR_SOF_PND: u32 = 1 << 12;
const CHKDPO: u32 = 1 << 15;
const DM_SE: u32 = 1 << 16;
const DP_SE: u32 = 1 << 17;

// TIMER4 counts crystal cycles. Match the drivers' 25 ms detach time,
// then require 100 ms of agreeing samples for each new candidate.
const MS: u32 = Timers::CRYSTAL_HZ / 1000;
const SETTLE: u32 = 25 * MS;
const DEBOUNCE: u32 = 100 * MS;
const MAX_GAP: u32 = 5 * MS;

/// A debounced electrical observation. It establishes neither a device
/// class nor safe DMA bounds.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Attachment {
    /// A previously occupied socket now has no detectable peer.
    Detached,
    /// D+ alone was high. Full-speed and high-speed devices start this way.
    FullSpeed,
    /// D- alone was high. The full-speed storage host cannot use this peer.
    LowSpeed,
    /// Both lines were low and the PHY detected an external D+ pull-down.
    /// Try device mode. A charger can mimic a host, so require configuration
    /// and resume probing if the attempt times out.
    HostPullDown,
    /// Both lines were high, the detector lost its configuration, or TIMER4
    /// stalled. This does not establish that the last peer disconnected.
    Unstable,
}

/// One snapshot of the WL82 USB0 line and pull-down detectors.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct LineState {
    /// The single-ended D+ input is high.
    pub dp: bool,
    /// The single-ended D- input is high.
    pub dm: bool,
    /// The active-low CHKDPO bit is clear. Interpret only with both lines low.
    pub pull_down: bool,
}

impl LineState {
    fn attachment(self) -> Attachment {
        // Pull-ups take precedence. The pull-down detector alone cannot
        // distinguish an idle host from a peripheral asserting D+.
        match (self.dp, self.dm) {
            (true, false) => Attachment::FullSpeed,
            (false, true) => Attachment::LowSpeed,
            (false, false) if self.pull_down => Attachment::HostPullDown,
            (false, false) => Attachment::Detached,
            (true, true) => Attachment::Unstable,
        }
    }
}

/// Nonblocking USB0 attachment detection on CPU0. Drop to cancel, or
/// use [`Self::into_port`] to select a driver without releasing ownership.
#[derive(Debug)]
#[must_use]
pub struct UsbProbe {
    _detach: Detach,
    port: UsbPort,
    started: u32,
    last: u32,
    stalled: u16,
    lines: Option<LineState>,
    candidate: Option<(Attachment, u32)>,
    previous: Attachment,
    unstable: bool,
}

impl UsbPort {
    /// Wait for either a host or a peripheral. Keep TIMER4 running and
    /// poll on CPU0 at least once every 5 ms. This experimental detector
    /// never releases the SIE from reset, arms DMA, or supplies power.
    ///
    /// A fixed-role application can skip this step. An application offering
    /// a manual override can recover the idle port at any point.
    ///
    /// ```compile_fail,E0382
    /// fn duplicate(port: fm1::usb::UsbPort) {
    ///     let probe = port.probe();
    ///     let again = port.probe();
    /// }
    /// ```
    pub fn probe(self) -> UsbProbe {
        self.probe_after(Attachment::Detached)
    }

    /// Watch for a change from the last observed peer. After a one-shot
    /// drive read, use `host.into_port().probe_after(Attachment::FullSpeed)`
    /// to avoid mounting the same stick again. A direct change to a computer
    /// qualifies even if the empty interval was too short to observe.
    pub fn probe_after(self, previous: Attachment) -> UsbProbe {
        // Remove a retained loader pull-up before enabling the PHY.
        // Clear any pending frame and establish the bias before enabling
        // the pull-down test. USB_NRST stays clear throughout.
        detach();
        // Select the same 48 MHz PLL as both drivers before powering the
        // PHY. A cold start cannot rely on a preceding USB session.
        crate::registers::clear(super::CLOCK, 3);
        write(CON0, PHY_ON | CLR_SOF_PND);
        write(IO, DIGITAL_HIGH | DIGITAL | PULL_DOWN | INPUT);
        write(CON0, PHY_ON | PDCHKDP);
        csync();
        let started = cycles();
        UsbProbe {
            _detach: Detach,
            port: self,
            started,
            last: started,
            stalled: 0,
            lines: None,
            candidate: None,
            previous,
            unstable: previous == Attachment::Unstable,
        }
    }
}

impl UsbProbe {
    /// Take one sample. Report each debounced change once, including
    /// [`Attachment::Detached`] after removal. An unchanged port stays
    /// pending indefinitely. A gap over 5 ms restarts debounce. A swap
    /// between peers with identical electrical signatures needs a
    /// detectable open interval or a fresh probe.
    ///
    /// A fault reports [`Attachment::Unstable`] once. If the same peer
    /// returns, [`Self::is_unstable`] clears without a new attachment event.
    pub fn poll(&mut self) -> Option<Attachment> {
        // A long interrupt between reads could give an old sample a
        // new timestamp. Only these two loads need to stay together.
        let (pins, now) = with_interrupts_masked(|| (read(CON0), cycles()));
        let current = self.observe(pins, now)?;
        self.candidate = None;

        // Losing the detector tells us nothing about removal. Remember
        // the last physical attachment across the fault so that a drive
        // which never left cannot trigger a second mount on recovery.
        if current == Attachment::Unstable {
            let first = !self.unstable;
            self.unstable = true;
            return first.then_some(current);
        }
        self.unstable = false;
        if self.previous == current {
            return None;
        }
        self.previous = current;
        Some(current)
    }

    fn observe(&mut self, pins: u32, now: u32) -> Option<Attachment> {
        // A running 24 MHz clock cannot repeat one count for 1024 polls.
        // Use the startup timestamp only until the first settled sample.
        // Later TIMER4 wraps during a long idle wait have no special meaning.
        let gap = now.wrapping_sub(self.last);
        if gap == 0 {
            self.stalled = self.stalled.saturating_add(1);
            return (self.stalled >= 1024).then_some(Attachment::Unstable);
        }
        self.stalled = 0;
        self.last = now;
        if self.lines.is_none() && now.wrapping_sub(self.started) < SETTLE {
            return None;
        }

        // A disabled controller can read as all zeroes. That must never
        // count as a host just because CHKDPO is active low.
        if pins & (PHY_ON | USB_NRST | PDCHKDP) != (PHY_ON | PDCHKDP) {
            self.lines = None;
            return Some(Attachment::Unstable);
        }
        let lines = LineState {
            dp: pins & DP_SE != 0,
            dm: pins & DM_SE != 0,
            pull_down: pins & CHKDPO == 0,
        };
        self.lines = Some(lines);

        // A return to the last reported state cancels even a nearly
        // complete run. After a fault require 100 ms of valid samples
        // before clearing it, even for the same physical attachment.
        let current = lines.attachment();
        let reported = if self.unstable {
            Attachment::Unstable
        } else {
            self.previous
        };
        if current == reported {
            self.candidate = None;
            return None;
        }
        let (previous, since) = self.candidate.get_or_insert((current, now));
        if *previous != current || gap > MAX_GAP {
            (*previous, *since) = (current, now);
        }
        (now.wrapping_sub(*since) >= DEBOUNCE).then_some(current)
    }

    /// Whether the last reported fault still awaits 100 ms of stable readings.
    #[must_use]
    pub fn is_unstable(&self) -> bool {
        self.unstable
    }

    /// Most recent settled sample, without reading the hardware again.
    #[must_use]
    pub fn lines(&self) -> Option<LineState> {
        self.lines
    }

    /// Stop detection and return the same, still claimed USB0 port.
    /// The chosen driver performs its own normal detach and startup sequence.
    #[must_use]
    pub fn into_port(self) -> UsbPort {
        self.port
    }
}

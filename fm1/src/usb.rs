// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Leo Kuroshita (@kurogedelic), Hügelton Instruments
//! Exclusive ownership of the AC791N full-speed USB0 port.
//!
//! Claim the idle port with [`Board::take_usb`]. Device and host mode share
//! the pads, DMA address registers, and indexed serial interface engine (SIE).
//! Only the selected driver's CPU0 task and its bound handler may access them.

use crate::{
    Board, Token,
    registers::{csync, read, write},
    time::{Timers, cycles},
};
use core::sync::atomic::{AtomicBool, Ordering};

#[cfg(feature = "usb-host")]
mod probe;
#[cfg(feature = "usb-host")]
pub use probe::{Attachment, LineState, UsbProbe};
#[cfg(all(kani, feature = "usb-host"))]
mod proofs;

/// Idle USB0 port. Consume it to select the controller's role.
#[derive(Debug)]
pub struct UsbPort(Token);

static CLAIMED: AtomicBool = AtomicBool::new(false);

// Single-owner Kani fixture. Model the claim after board startup.
#[cfg(all(kani, feature = "usb-command-bench"))]
pub(crate) fn fd_claim() -> UsbPort {
    assert!(!CLAIMED.swap(true, Ordering::Acquire));
    UsbPort(Token::new())
}

impl Board {
    /// Acquire the USB0 port before moving other board fields into tasks.
    /// Returns `None` while an existing port or driver owns the controller.
    /// Acquiring the port leaves the USB pads alone.
    #[must_use]
    pub fn take_usb(&self) -> Option<UsbPort> {
        (!CLAIMED.swap(true, Ordering::Acquire)).then(|| UsbPort(Token::new()))
    }
}

impl Drop for UsbPort {
    fn drop(&mut self) {
        CLAIMED.store(false, Ordering::Release);
    }
}

/// Drop guard before the port field of a detector or host. Fields drop in declaration order,
/// so both cancellation and moving the port out stop USB0 before another
/// owner can use it. DMA retirement still requires the driver's contract.
#[cfg(feature = "usb-host")]
#[derive(Debug)]
pub(crate) struct Detach;

#[cfg(feature = "usb-host")]
impl Drop for Detach {
    fn drop(&mut self) {
        detach();
        csync();
    }
}

/// Indexed serial interface engine (SIE) register access that timed out.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RegisterTimeout {
    /// The controller did not complete a read of this register number.
    Read(u8),
    /// The controller did not complete a write to this register number.
    Write(u8),
}

pub(crate) const CLOCK: usize = 0x10010;
pub(crate) const IO: usize = 0x51000;
pub(crate) const CON0: usize = 0x11800;
pub(crate) const CON1: usize = 0x11804;
pub(crate) const EP0_CNT: usize = 0x11808;
pub(crate) const EP1_CNT: usize = 0x1180c;
pub(crate) const EP0_ADR: usize = 0x11818;
pub(crate) const EP1_TX: usize = 0x1181c;
pub(crate) const EP1_RX: usize = 0x11820;
pub(crate) const RX_ADDRESSES: [usize; 4] = [EP1_RX, 0x11828, 0x11830, 0x1183c];

// Byte registers on the SIE. Offset 17 is CSR0 at index zero and TXCSR
// at every other endpoint. Several status and command bits depend on role.
pub(crate) const FADDR: u8 = 0;
pub(crate) const POWER: u8 = 1;
pub(crate) const TX_ENABLE: u8 = 7;
pub(crate) const RX_ENABLE: u8 = 9;
pub(crate) const USB_ENABLE: u8 = 11;
const FRAME: u8 = 12;
pub(crate) const INDEX: u8 = 14;
pub(crate) const TX_MAX: u8 = 16;
pub(crate) const CSR0: u8 = 17;
pub(crate) const TXCSR: u8 = 17;
pub(crate) const RX_MAX: u8 = 19;
pub(crate) const RXCSR: u8 = 20;
pub(crate) const COUNT: u8 = 22;
pub(crate) const MAX_PACKET: usize = 64;

pub(crate) fn detach() {
    write(CON0, 0);
    write(CON1, 0);
    write(IO, 0x0c);
}

// Keep this transaction out of line. A powered FM-1 without an active bus
// can leave DONE clear indefinitely. Bound one transaction, then back off.
#[inline(never)]
fn transaction(command: u32) -> Option<u8> {
    write(CON1, command);
    csync();
    let start = cycles();
    // Backstop the ISR if the crystal timer is stopped accidentally. At
    // 24 MHz a live TIMER4 normally expires long before this poll limit.
    #[cfg(feature = "usb-host-irq")]
    let mut polls = 4096u16;
    loop {
        // The audio ISR can preempt a poll for longer than the timeout. Read DONE
        // after sampling the deadline so a completed transfer always wins.
        let expired = cycles().wrapping_sub(start) >= Timers::CRYSTAL_HZ / 10_000;
        let value = read(CON1);
        if value & 0x8000 != 0 {
            return Some(value.to_le_bytes()[0]);
        }
        if expired {
            return None;
        }
        #[cfg(feature = "usb-host-irq")]
        {
            polls = polls.checked_sub(1)?;
        }
    }
}

pub(crate) fn rd(reg: u8) -> Result<u8, RegisterTimeout> {
    transaction((u32::from(reg) << 8) | 0x4000).ok_or(RegisterTimeout::Read(reg))
}

pub(crate) fn frame_number() -> Result<u16, RegisterTimeout> {
    Ok(u16::from_le_bytes([rd(FRAME)?, rd(FRAME + 1)? & 7]))
}

pub(crate) fn wr(reg: u8, val: u8) -> Result<(), RegisterTimeout> {
    transaction((u32::from(reg) << 8) | u32::from(val))
        .map(|_| ())
        .ok_or(RegisterTimeout::Write(reg))
}

#[cfg(test)]
pub(crate) mod tests {
    extern crate std;

    use super::*;

    // The host MMIO fixture is thread-local. The port claim and DMA buffers are shared.
    pub(crate) static USB: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn a_completed_sie_read_wins_after_preemption() {
        crate::test_board::complete_usb_on_timer_read(42);
        assert_eq!(rd(INDEX), Ok(42));
        assert_eq!(rd(INDEX), Err(RegisterTimeout::Read(INDEX)));
        assert_eq!(wr(INDEX, 1), Err(RegisterTimeout::Write(INDEX)));
    }
}

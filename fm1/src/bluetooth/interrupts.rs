// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! CPU0 radio interrupt dispatch. Both vectors run at the same priority.
//! A handler may restart the radio while the interrupt is in progress.

use super::adapter::{Device, Radio};
use super::baseband::BB;
use super::registers::{IrqMask, install_irqs};
use super::{Mode, advertising, compiler_barrier, connection, dma, initiating, scanning};
use crate::bluetooth::Handler;
use crate::time::cycles;
use core::ptr::read_volatile;

unsafe extern "C" {
    static isr_ble_event: u8;
    static isr_ble_rx: u8;
}

/// # Safety
/// Enter only from the CPU0 BLE event vector in `ble_entry.S` with the
/// interrupted context saved and both BLE vectors unable to nest.
#[cfg(fm1)]
// SAFETY: This is the unique event entry point called by ble_entry.S.
#[unsafe(no_mangle)]
unsafe extern "C" fn ble_wl82_event_irq() {
    // SAFETY: The event vector runs only after startup publishes ACTIVE.
    // Both vectors are masked while the foreground borrows the radio.
    unsafe { super::adapter::dispatch(false) }
}

/// # Safety
/// Enter only from the CPU0 BLE RX vector in `ble_entry.S` with the
/// interrupted context saved and both BLE vectors unable to nest.
#[cfg(fm1)]
// SAFETY: This is the unique RX entry point called by ble_entry.S.
#[unsafe(no_mangle)]
unsafe extern "C" fn ble_wl82_rx_irq() {
    // SAFETY: The RX vector runs only after startup publishes ACTIVE.
    // Both vectors are masked while the foreground borrows the radio.
    unsafe { super::adapter::dispatch(true) }
}

/// # Safety
/// CPU0 must have checked that both vectors are unused and kept
/// interrupts disabled since the check.
pub(super) unsafe fn attach() {
    // SAFETY: Startup has checked both vectors with interrupts disabled.
    // ble_entry.S supplies the CPU0 handlers. Keep them masked until
    // startup finishes initializing the radio and publishes its storage.
    unsafe {
        install_irqs(&raw const isr_ble_event, &raw const isr_ble_rx);
        IrqMask::MASKED.replace();
    }
}

fn begin(radio: &mut Radio) -> u32 {
    // Both BLE vectors are non-nesting. A handler can reopen link zero.
    radio.state.in_ble_irq = true;
    radio.state.reconfigured = false;
    let start = cycles();
    radio.trace.interrupt();
    start
}

fn finish(radio: &mut Radio, start: u32) {
    radio.state.in_ble_irq = false;
    let duration = cycles().wrapping_sub(start);
    radio.stats.isr_max_ticks = radio.stats.isr_max_ticks.max(duration);
}

/// # Safety
/// Enter from the CPU0 RX vector with the installed radio and device.
/// Exclude both BLE vectors and foreground access until return. For an
/// active role, its DMA slots must still follow that role's ownership
/// protocol. A late interrupt alone does not grant access to a slot.
pub(super) unsafe fn receive(radio: &mut Radio, device: &mut Device<impl Handler>) {
    let start = begin(radio);
    let mode = radio.state.mode;
    // SAFETY: Dispatch holds the sole device borrow on CPU0. Acknowledge
    // before looking at the DMA descriptors for the interrupted mode.
    unsafe {
        radio.link.ack_rx();
        match mode {
            Mode::Scanning => {
                compiler_barrier();
                scanning::receive(radio, device);
            }
            Mode::Initiating => {
                compiler_barrier();
                initiating::receive(radio);
            }
            Mode::Advertising => {
                compiler_barrier();
                advertising::receive(radio, device, start);
            }
            // A late vector can still require acknowledgement after stop.
            Mode::Off | Mode::StopFailed => {}
            Mode::Connected => {
                // Preserve both descriptor probes. A missing next slot
                // triggers a read of the other slot before servicing RX.
                let next = usize::from(radio.state.rx_next);
                if read_volatile(&raw const BB.block.cb.rxbufcntl[next]) & 1 == 0 {
                    let _ = read_volatile(&raw const BB.block.cb.rxbufcntl[next ^ 1]);
                }
                dma::receive(radio, device);
                if !radio.state.reconfigured {
                    dma::transmit(radio, device);
                }
            }
        }
    }
    finish(radio, start);
}

/// # Safety
/// Enter once per CPU0 event interrupt with the installed radio and
/// device. Exclude concurrent dispatch and foreground access through
/// event retirement. Leave any pending RX for this handler to acknowledge
/// and service against the current role's DMA descriptors.
pub(super) unsafe fn event(radio: &mut Radio, device: &mut Device<impl Handler>) {
    let start = begin(radio);
    // SAFETY: Dispatch owns the radio and both IRQs are non-nesting.
    // A pending RX belongs to this event. Acknowledge and service it
    // before advancing the corresponding mode, then retire the event once.
    unsafe {
        radio.link.ack_event();
        let pending = radio.link.rx_pending();
        if pending {
            radio.link.ack_rx();
        }
        match radio.state.mode {
            Mode::Scanning => {
                // An earlier RX interrupt may have acknowledged the source
                // before the buffer flag appeared. Check again at event end.
                compiler_barrier();
                scanning::receive(radio, device);
                if !radio.state.reconfigured {
                    scanning::event(radio);
                }
            }
            Mode::Initiating => {
                // Catch late publication before deciding whether we matched.
                compiler_barrier();
                initiating::receive(radio);
                initiating::event(radio, device);
            }
            Mode::Off | Mode::StopFailed => {}
            Mode::Advertising | Mode::Connected => {
                if pending {
                    dma::receive(radio, device);
                } else if radio.state.mode == Mode::Advertising {
                    advertising::receive_late(radio, device);
                } else if read_volatile(
                    &raw const BB.block.cb.rxbufcntl[usize::from(radio.state.rx_next)],
                ) & 1
                    != 0
                {
                    dma::receive(radio, device);
                }
                // RX may have accepted a connection. Check the live mode
                // inside the scheduler even if we entered while advertising.
                connection::event(radio, device);
            }
        }
        radio.link.finish_event();
    }
    finish(radio, start);
}

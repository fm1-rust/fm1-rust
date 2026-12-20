// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! CPU0 radio interrupt dispatch. Both vectors run at the same priority.
//! A handler may restart the radio while the interrupt is in progress.

use super::adapter::{Device, Radio};
use super::baseband::BB;
use super::registers::{
    IrqMask, fm1_ble_event_ack, fm1_ble_event_tail, fm1_ble_rx_ack, fm1_ble_rx_pending,
    install_irqs,
};
use super::{Mode, advertising, connection, dma, fm1_ble_compiler_barrier, initiating, scanning};
use crate::bluetooth::Handler;
use crate::time::cycles;
use core::ptr::read_volatile;

/// # Safety
/// CPU0 must have checked that both vectors are unused and kept
/// interrupts disabled since the check.
pub(super) unsafe fn attach() {
    // SAFETY: Startup has checked both vectors with interrupts disabled.
    // ble_entry.S supplies the CPU0 handlers. Keep them masked until
    // startup finishes initializing the radio and publishes its storage.
    unsafe {
        install_irqs(
            &raw const super::isr_ble_event,
            &raw const super::isr_ble_rx,
        );
        IrqMask::MASKED.replace();
    }
}

fn begin(radio: &mut Radio) -> u32 {
    // Both BLE vectors are non-nesting. A handler can reopen link zero.
    radio.state.in_ble_irq = true;
    radio.state.reconfigured = false;
    let start = cycles();
    radio.timing.isr_t0 = start;
    radio.rf.interrupt();
    start
}

fn finish(radio: &mut Radio, start: u32) {
    radio.state.in_ble_irq = false;
    let duration = cycles().wrapping_sub(start);
    radio.stats.isr_max_ticks = radio.stats.isr_max_ticks.max(duration);
}

pub(super) unsafe fn receive(radio: &mut Radio, device: &mut Device<impl Handler>) {
    let start = begin(radio);
    let mode = radio.state.mode;
    // SAFETY: Dispatch holds the sole device borrow on CPU0. Acknowledge
    // before looking at the DMA descriptors for the interrupted mode.
    unsafe {
        fm1_ble_rx_ack(radio, 0);
        match mode {
            Mode::Scanning => {
                fm1_ble_compiler_barrier();
                scanning::receive(radio, device);
            }
            Mode::Initiating => {
                fm1_ble_compiler_barrier();
                initiating::receive(radio);
            }
            Mode::Advertising => {
                fm1_ble_compiler_barrier();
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

pub(super) unsafe fn event(radio: &mut Radio, device: &mut Device<impl Handler>) {
    let start = begin(radio);
    // SAFETY: Dispatch owns the radio and both IRQs are non-nesting.
    // A pending RX belongs to this event. Acknowledge and service it
    // before advancing the corresponding mode, then retire the event once.
    unsafe {
        fm1_ble_event_ack(radio, 0);
        let pending = fm1_ble_rx_pending(radio, 0);
        if pending {
            fm1_ble_rx_ack(radio, 0);
        }
        match radio.state.mode {
            Mode::Scanning => {
                if pending {
                    fm1_ble_compiler_barrier();
                    scanning::receive(radio, device);
                }
                if !radio.state.reconfigured {
                    scanning::event(radio);
                }
            }
            Mode::Initiating => {
                if pending {
                    fm1_ble_compiler_barrier();
                    initiating::receive(radio);
                }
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
        fm1_ble_event_tail(radio, 0);
    }
    finish(radio, start);
}

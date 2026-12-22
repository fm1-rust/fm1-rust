//! Polled, full-speed Embassy USB device driver for USB0 on CPU0.
//!
//! Acquire a [`Controller`] with [`UsbPort::into_embassy`] and pass
//! [`Controller::driver`] to [`embassy_usb::Builder::new`]. Use a 64-byte EP0.
//! EP1 supplies one 64-byte bulk pair (MIDI, CDC-ACM, or mass storage).
//! EP2 supplies interrupt IN. With `usb-audio-capture`, EP4 supplies one
//! isochronous IN packet per frame. Other layouts fail allocation.
//!
//! Poll the device and its classes together in the CPU0 foreground. Pending
//! operations request another poll, including while disconnected. Do not
//! run this busy poller in an interrupt or ahead of real-time work. The
//! `usb-instrument`, `usb-serial`, and `usb-export` examples use a noop waker
//! and poll once per foreground pass. USB0 interrupts stay masked.
//!
//! Payloads cross the DMA boundary only through the existing copy engine.
//! Permanent endpoint addresses remain valid even if a future is forgotten.

use super::{UsbPort, controller as hw, copied};
use crate::{
    time::{Timers, cycles},
    usb::{RX_ENABLE, TX_ENABLE},
};
use core::{cell::RefCell, future::poll_fn, task::Poll};
use embassy_usb_driver::{
    self as usb, Direction, EndpointAddress, EndpointAllocError, EndpointConfig, EndpointError,
    EndpointInfo, EndpointType, Event, Speed,
};
use hw::{INDEX, rd, wr};

mod control;
#[cfg(test)]
mod tests;
mod transfer;

/// Unique CPU0 owner of the USB0 device and its copy engine.
#[derive(Debug)]
pub struct Controller {
    _port: UsbPort,
    state: RefCell<State>,
}

impl UsbPort {
    /// Reserve USB0 and the WL82 memory-copy peripheral for Embassy.
    ///
    /// # Safety
    ///
    /// Uphold all confinement, ordering, retirement, and handoff requirements
    /// of [`Self::into_midi_with_dma_copy`] for arbitrary host traffic. Keep
    /// USB0 and copy interrupts masked and reserve both peripherals for CPU0.
    /// EP2 IN must read only its permanent 68-byte TX allocation. With
    /// `usb-audio-capture`, EP4 IN must read only its 192-byte TX allocation
    /// and the engine must also honor and retire 184-byte copies. All other
    /// OUT addresses stay in the guarded receive area. These bounds must
    /// continue to hold after cancellation, detach, reset, drop, and forget,
    /// including outstanding transactions before SRAM is reclaimed.
    ///
    /// # Panics
    ///
    /// A prior direct-DMA session, guard failure, or copy-engine fault
    /// terminates the session as in [`Self::into_midi_with_dma_copy`].
    #[must_use]
    pub unsafe fn into_embassy(self) -> Controller {
        hw::detach();
        hw::sync_tx();
        // SAFETY: the port is consumed. The caller reserves the initially
        // idle engine and supplies the copy bounds and completion contract.
        let mut buffers = hw::Buffers::Copied(unsafe { copied::Engine::new() });
        buffers.init();
        Controller {
            _port: self,
            state: RefCell::new(State::new(buffers)),
        }
    }
}

impl Controller {
    /// Start allocating endpoints. Every bus and pipe borrows this owner,
    /// so a second driver cannot replace their buffers or register state.
    pub fn driver(&mut self) -> Driver<'_> {
        // A previous Bus may have been forgotten. Revoke it even in that case.
        self.state.get_mut().stop();
        Driver::new(&self.state)
    }
}

impl Drop for Controller {
    fn drop(&mut self) {
        self.state.get_mut().stop();
    }
}

/// Full-speed endpoint allocator. The hardware has a fixed endpoint map.
#[derive(Debug)]
pub struct Driver<'a> {
    state: &'a RefCell<State>,
    allocated: u8,
}

/// Bus and EP0 control pipe returned by [`Driver`].
#[derive(Debug)]
pub struct Bus<'a>(&'a RefCell<State>);

/// One unidirectional endpoint. Only the allocator can create a pipe.
#[derive(Debug)]
pub struct Pipe<'a, const IN: bool> {
    state: &'a RefCell<State>,
    info: EndpointInfo,
    slot: Slot,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Slot {
    Rx,
    Tx,
    Notify,
    #[cfg(feature = "usb-audio-capture")]
    Capture,
}

impl Slot {
    fn address(self) -> EndpointAddress {
        EndpointAddress::from(match self {
            Self::Rx => 0x01,
            Self::Tx => 0x81,
            Self::Notify => 0x82,
            #[cfg(feature = "usb-audio-capture")]
            Self::Capture => 0x84,
        })
    }

    fn bit(self) -> u8 {
        1 << self as u8
    }

    fn from_addr(addr: EndpointAddress) -> Option<Self> {
        match u8::from(addr) {
            0x01 => Some(Self::Rx),
            0x81 => Some(Self::Tx),
            0x82 => Some(Self::Notify),
            #[cfg(feature = "usb-audio-capture")]
            0x84 => Some(Self::Capture),
            _ => None,
        }
    }
}

impl<'a> Driver<'a> {
    fn new(state: &'a RefCell<State>) -> Self {
        Self {
            state,
            allocated: 0,
        }
    }

    fn allocate<const IN: bool>(
        &mut self,
        cfg: &EndpointConfig,
    ) -> Result<Pipe<'a, IN>, EndpointAllocError> {
        let slot = match (IN, cfg.ep_type, cfg.max_packet_size) {
            (false, EndpointType::Bulk, 64) => Slot::Rx,
            (true, EndpointType::Bulk, 64) => Slot::Tx,
            (true, EndpointType::Interrupt, 1..=64) if cfg.interval.frames() > 0 => Slot::Notify,
            #[cfg(feature = "usb-audio-capture")]
            (true, EndpointType::Isochronous, 1..=184) if cfg.interval.microframes() == 8 => {
                Slot::Capture
            }
            _ => return Err(EndpointAllocError),
        };
        let addr = slot.address();
        if self.allocated & slot.bit() != 0
            || cfg.addr.is_some_and(|a| a != addr)
            || cfg.additional_transactions != 0
        {
            return Err(EndpointAllocError);
        }
        self.allocated |= slot.bit();
        Ok(Pipe {
            state: self.state,
            slot,
            info: EndpointInfo::new(addr, cfg.ep_type, cfg.max_packet_size, cfg.interval),
        })
    }
}

impl<'a> usb::Driver<'a> for Driver<'a> {
    type EndpointOut = Pipe<'a, false>;
    type EndpointIn = Pipe<'a, true>;
    type Bus = Bus<'a>;

    fn max_speed(&self) -> Speed {
        Speed::Full
    }

    fn alloc_endpoint_out(
        &mut self,
        cfg: &EndpointConfig,
    ) -> Result<Self::EndpointOut, EndpointAllocError> {
        self.allocate(cfg)
    }

    fn alloc_endpoint_in(
        &mut self,
        cfg: &EndpointConfig,
    ) -> Result<Self::EndpointIn, EndpointAllocError> {
        self.allocate(cfg)
    }

    fn start(self, control_max_packet_size: u16) -> Self::Bus {
        assert_eq!(control_max_packet_size, 64, "WL82 EP0 requires 64 bytes");
        self.state.borrow_mut().allocated = self.allocated;
        Bus(self.state)
    }
}

impl Drop for Bus<'_> {
    fn drop(&mut self) {
        self.0.borrow_mut().stop();
    }
}

#[derive(Debug)]
enum Link {
    Detached { since: u32, delay: u32 },
    Powered,
    Attached,
    Lost,
}

#[derive(Debug)]
struct State {
    buffers: hw::Buffers,
    link: Link,
    allocated: u8,
    enabled: u8,
    stalled: u8,
    generation: [u32; 4],
    suspended: bool,
    frame: u16,
    sampled: u32,
    advanced: u32,
    ep0: bool,
    address: Option<u8>,
    pending: Option<Event>,
}

impl State {
    fn new(buffers: hw::Buffers) -> Self {
        Self {
            buffers,
            link: Link::Detached {
                since: cycles(),
                delay: Timers::CRYSTAL_HZ / 40,
            },
            allocated: 0,
            enabled: 0,
            stalled: 0,
            generation: [0; 4],
            suspended: false,
            frame: 0,
            sampled: 0,
            advanced: 0,
            ep0: false,
            address: None,
            pending: None,
        }
    }

    fn reset(&mut self) {
        self.enabled = 0;
        self.stalled = 0;
        self.suspended = false;
        self.ep0 = false;
        self.address = None;
        self.pending = None;
        for generation in &mut self.generation {
            *generation = generation.wrapping_add(1);
        }
    }

    fn stop(&mut self) {
        hw::detach();
        hw::sync_tx();
        self.reset();
        self.link = Link::Detached {
            since: cycles(),
            delay: Timers::CRYSTAL_HZ / 40,
        };
    }

    // Register timeouts can occur at any point, including during a class
    // transfer. Never continue from a partially configured set of FIFOs.
    fn lost(&mut self) {
        self.stop();
        self.link = Link::Lost;
    }

    fn active(&self, slot: Slot) -> bool {
        !self.suspended && self.enabled & slot.bit() != 0
    }

    fn enable_slot(&mut self, slot: Slot, enable: bool) -> hw::Result<()> {
        if !matches!(self.link, Link::Attached) || self.allocated & slot.bit() == 0 {
            return Ok(());
        }
        let old = self.enabled;
        let bit = slot.bit();
        self.enabled = (old & !bit) | if enable { bit } else { 0 };
        self.stalled &= !bit;
        self.invalidate(slot);
        let bulk = Slot::Rx.bit() | Slot::Tx.bit();
        match slot {
            Slot::Rx | Slot::Tx => {
                // EP1 has one gate but independent toggles. Opening or closing
                // its second direction must not flush the first one's FIFO.
                if (old & bulk == 0) != (self.enabled & bulk == 0) {
                    hw::configure(enable)?;
                    if enable {
                        // The shared gate opened both directions. A lone
                        // IN endpoint must not ACK arbitrary OUT traffic.
                        hw::halt(slot == Slot::Rx, true)?;
                    }
                } else if (old | self.enabled) & bulk != 0 {
                    hw::halt(slot == Slot::Tx, !enable)?;
                }
            }
            Slot::Notify => hw::configure_notify(enable)?,
            #[cfg(feature = "usb-audio-capture")]
            Slot::Capture => hw::configure_capture(enable, self.enabled & bulk != 0)?,
        }
        // The shared helpers also set the legacy MIDI interrupt masks.
        // Restore the exact union after any alternate setting change.
        let mut tx = 1;
        for index in [1, 2, 4] {
            let addr = EndpointAddress::from_parts(index, Direction::In);
            if Slot::from_addr(addr).is_some_and(|s| self.enabled & s.bit() != 0) {
                tx |= 1 << index;
            }
        }
        wr(TX_ENABLE, tx)?;
        wr(
            RX_ENABLE,
            if self.enabled & Slot::Rx.bit() != 0 {
                2
            } else {
                0
            },
        )?;
        if old == 0 && self.enabled != 0 {
            self.frame = hw::frame_number()?;
            self.sampled = cycles();
            self.advanced = self.sampled;
        }
        Ok(())
    }

    fn invalidate(&mut self, slot: Slot) {
        let generation = &mut self.generation[slot as usize];
        *generation = generation.wrapping_add(1);
    }

    fn stall(&mut self, slot: Slot, stalled: bool) {
        if self.enabled & slot.bit() == 0 {
            return;
        }
        let result = match slot {
            Slot::Rx | Slot::Tx => hw::halt(slot == Slot::Tx, stalled),
            Slot::Notify => {
                wr(INDEX, 2).and_then(|()| wr(crate::usb::TXCSR, if stalled { 0x10 } else { 0x48 }))
            }
            #[cfg(feature = "usb-audio-capture")]
            Slot::Capture => return,
        };
        if result.is_err() {
            self.lost();
            return;
        }
        self.invalidate(slot);
        self.stalled = (self.stalled & !slot.bit()) | if stalled { slot.bit() } else { 0 };
    }
}

// Every borrow ends before a yield or a wake, including reentrant wakers.
async fn wait<T>(mut step: impl FnMut() -> Option<T>) -> T {
    poll_fn(|cx| match step() {
        Some(value) => Poll::Ready(value),
        None => {
            cx.waker().wake_by_ref();
            Poll::Pending
        }
    })
    .await
}

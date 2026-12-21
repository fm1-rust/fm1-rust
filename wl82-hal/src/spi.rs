//! SPI1 byte transfers and DMA for the WL82.
//!
//! The board sets the clock gate and pin routing, serializes each control
//! register update against the interrupt, and supplies the completion
//! deadline. A completion interrupt is a notification. Only the transfer
//! owner acknowledges DONE, after observing it.

use core::{
    marker::PhantomData,
    num::{NonZeroU8, NonZeroU32},
};
use wl82_pac as pac;

const ENABLE: u32 = 1;
const FULL_DUPLEX: u32 = 1 << 3;
const RECEIVE: u32 = 1 << 12;
const IRQ: u32 = 1 << 13;
const ACK: u32 = 1 << 14;
const DONE: u32 = 1 << 15;

/// Bus clock divisors used by the WL82 transmit configuration.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[repr(u32)]
pub enum Divider {
    /// Peripheral clock divided by five.
    #[default]
    Div5 = 4,
    /// Full peripheral clock.
    Div1 = 0,
}

#[cfg(not(target_arch = "pi32v2"))]
#[derive(Clone, Copy, Debug)]
struct Model {
    read: fn(usize) -> u32,
    write: fn(usize, u32),
}

#[derive(Debug)]
enum Backend {
    Hardware(pac::Spi1),
    #[cfg(not(target_arch = "pi32v2"))]
    Model(Model),
}

/// Exclusive SPI1 claim before clock and pin setup. Construction and
/// destruction leave all registers untouched.
///
/// ```compile_fail,E0382
/// use wl82_hal::spi::{Divider, Spi1};
/// fn twice(port: Spi1) {
///     let first = port.start(Divider::Div5);
///     let second = port.start(Divider::Div1);
/// }
/// ```
#[derive(Debug)]
pub struct Spi1(Backend);

/// CPU-local transfer owner. Keep this handle and its interrupt on one core.
/// Serialize control updates with the interrupt handler. Dropping either
/// handle leaves the peripheral and any outstanding transfer untouched.
#[derive(Debug)]
pub struct Tx {
    backend: Backend,
    _local: PhantomData<*mut ()>,
}

/// The interrupt handler can mask a completed transfer. It cannot send
/// data, start DMA, or acknowledge completion.
///
/// ```compile_fail,E0599
/// fn early_ack(mut irq: wl82_hal::spi::Interrupt) {
///     irq.acknowledge();
/// }
/// ```
#[derive(Debug)]
#[allow(
    missing_copy_implementations,
    reason = "Only one handler owns the mask for this source."
)]
pub struct Interrupt {
    #[cfg(not(target_arch = "pi32v2"))]
    model: Option<Model>,
    _local: PhantomData<*mut ()>,
}

impl Spi1 {
    /// Claim the controller for byte transfers and DMA.
    #[must_use]
    pub fn new(spi: pac::Spi1) -> Self {
        Self(Backend::Hardware(spi))
    }

    /// Use a host register model. Each callback accesses one 32-bit word
    /// at its absolute byte address.
    #[cfg(not(target_arch = "pi32v2"))]
    #[must_use]
    pub fn simulated(read: fn(usize) -> u32, write: fn(usize, u32)) -> Self {
        Self(Backend::Model(Model { read, write }))
    }

    /// Enable transmit mode, clear any retained completion, and set the
    /// divider. Configure the clock and pins first, with the device deselected.
    #[must_use]
    pub fn start(self, divider: Divider) -> (Tx, Interrupt) {
        let irq = Interrupt {
            #[cfg(not(target_arch = "pi32v2"))]
            model: match &self.0 {
                Backend::Hardware(_) => None,
                Backend::Model(model) => Some(*model),
            },
            _local: PhantomData,
        };
        let mut tx = Tx {
            backend: self.0,
            _local: PhantomData,
        };
        // Preserve the known SPI1 transmit configuration. Bit 5 comes
        // from the FM-1 initialization sequence, with IRQ initially off.
        tx.write(Register::Control, ACK | 0x20 | ENABLE);
        tx.set_divider(divider);
        (tx, irq)
    }
}

#[derive(Clone, Copy)]
#[repr(usize)]
enum Register {
    Control = 0,
    Divider = 4,
    Byte = 8,
    Address = 12,
    Count = 16,
}

impl Tx {
    fn write(&mut self, register: Register, value: u32) {
        match &self.backend {
            Backend::Hardware(spi) => {
                // SAFETY: The PAC selects aligned, writable 32-bit registers
                // of this SPI1. Only the two unsafe DMA launch methods
                // program ADR and trigger a transfer by writing CNT.
                unsafe {
                    match register {
                        Register::Control => spi.con().write_with_zero(|w| w.bits(value)),
                        Register::Divider => spi.baud().write_with_zero(|w| w.bits(value)),
                        Register::Byte => spi.buf().write_with_zero(|w| w.bits(value)),
                        Register::Address => spi.adr().write_with_zero(|w| w.bits(value)),
                        Register::Count => spi.cnt().write_with_zero(|w| w.bits(value)),
                    };
                }
            }
            #[cfg(not(target_arch = "pi32v2"))]
            Backend::Model(model) => (model.write)(
                pac::Spi1::ptr().addr().wrapping_add(register as usize),
                value,
            ),
        }
    }

    fn control(&self) -> u32 {
        match &self.backend {
            Backend::Hardware(spi) => spi.con().read().bits(),
            #[cfg(not(target_arch = "pi32v2"))]
            Backend::Model(model) => (model.read)(pac::Spi1::ptr().addr()),
        }
    }

    // ACK is a command. Never echo it on an unrelated update.
    fn modify(&mut self, clear: u32, set: u32) {
        self.write(Register::Control, (self.control() & !(clear | ACK)) | set);
    }

    /// Change the clock divider between transfers.
    pub fn set_divider(&mut self, divider: Divider) {
        self.write(Register::Divider, divider as u32);
    }

    /// Divide the peripheral clock by `divisor` between transfers.
    pub fn set_clock_divisor(&mut self, divisor: NonZeroU8) {
        // BAUD counts from zero. A divisor of one selects the full clock.
        self.write(Register::Divider, u32::from(divisor.get()).wrapping_sub(1));
    }

    /// Select separate data lines (`true`) or one shared line (`false`).
    /// Change modes only while idle, with the target deselected and the
    /// interrupt masked. Both modes start in the transmit direction.
    pub fn set_full_duplex(&mut self, enabled: bool) {
        self.modify(FULL_DUPLEX | RECEIVE, if enabled { FULL_DUPLEX } else { 0 });
    }

    /// Clear stale DONE, restore the transmit direction, and select polling
    /// or interrupt notification for the next transfer. Run under the
    /// board's interrupt mask.
    pub fn prepare(&mut self, interrupt: bool) {
        self.modify(IRQ | RECEIVE, ACK | if interrupt { IRQ } else { 0 });
    }

    /// Start sending a single byte after [`Self::prepare`].
    pub fn send_byte(&mut self, byte: u8) {
        self.write(Register::Byte, u32::from(byte));
    }

    /// Read the byte clocked in by a completed full-duplex `send_byte`.
    /// Read BUF before starting the next transfer. This does not poll DONE.
    #[must_use]
    pub fn received_byte(&self) -> u8 {
        let word = match &self.backend {
            Backend::Hardware(spi) => spi.buf().read().bits(),
            #[cfg(not(target_arch = "pi32v2"))]
            Backend::Model(model) => (model.read)(
                pac::Spi1::ptr()
                    .addr()
                    .wrapping_add(Register::Byte as usize),
            ),
        };
        word.to_le_bytes()[0]
    }

    /// Program ADR, then write CNT to start a transmit DMA transfer.
    ///
    /// # Safety
    ///
    /// The transmitter must be idle and prepared for a fresh completion.
    /// Publish the initialized source to the device before calling. Check
    /// the whole transfer against the allocation, alignment, address range,
    /// and hardware count limits. Keep that memory reserved and immutable
    /// until a fresh completion establishes that hardware has finished
    /// reading it, including if the caller drops or forgets a waiter.
    /// Bytes and DMA share DONE. Exclude other submissions until this
    /// transfer finishes so their completions cannot be mistaken for its own.
    /// Disabling SPI1 or masking interrupts does not establish retirement.
    ///
    /// ```compile_fail,E0133
    /// fn arm(tx: &mut wl82_hal::spi::Tx, n: core::num::NonZeroU32) {
    ///     tx.start_dma(0, n);
    /// }
    /// ```
    pub unsafe fn start_dma(&mut self, address: u32, bytes: NonZeroU32) {
        self.write(Register::Address, address);
        self.write(Register::Count, bytes.get());
    }

    /// Select receive DMA, program ADR, then write CNT to start the transfer.
    /// SPI1 repeats the last byte sent by the CPU on its output line.
    ///
    /// # Safety
    ///
    /// SPI1 must be idle in full-duplex mode. Clear stale DONE with
    /// [`Self::prepare`]. Serialize this call with the ISR using the
    /// board's local interrupt mask, even when requesting notification.
    /// Supply a four-byte-aligned bus address in writable, DMA-visible SRAM.
    /// The byte count must be a multiple of four within the hardware limit.
    /// Check that the entire write fits in the reserved allocation without
    /// address wrap. Finish CPU accesses and synchronize before launch.
    ///
    /// Exclude other submissions and changes of direction. Keep the
    /// destination reserved exclusively for the device, even if a waiter
    /// is cancelled or forgotten. Reuse it only after a fresh DONE for
    /// this transfer establishes that all DMA writes have completed,
    /// [`Self::acknowledge`] returns SPI1 to transmit mode, and the board
    /// synchronizes device writes for CPU access. A timeout, interrupt
    /// mask, or controller disable cannot establish completion.
    ///
    /// ```compile_fail,E0133
    /// fn arm(tx: &mut wl82_hal::spi::Tx, n: core::num::NonZeroU32) {
    ///     tx.start_receive_dma(0x01c0_1000, n);
    /// }
    /// ```
    pub unsafe fn start_receive_dma(&mut self, address: u32, bytes: NonZeroU32) {
        self.modify(0, RECEIVE);
        self.write(Register::Address, address);
        self.write(Register::Count, bytes.get());
    }

    /// Sample the completion latch without acknowledging it.
    #[must_use]
    pub fn is_done(&self) -> bool {
        self.control() & DONE != 0
    }

    /// Mask notifications without consuming DONE. Serialize with the ISR.
    pub fn mask_interrupt(&mut self) {
        self.modify(IRQ, 0);
    }

    /// Resume notifications without consuming a pending DONE or changing
    /// direction. Serialize with the ISR.
    pub fn unmask_interrupt(&mut self) {
        self.modify(0, IRQ);
    }

    /// Mask notifications, acknowledge a completion observed by the owner,
    /// and restore the transmit direction. Serialize with the ISR, which
    /// may not have run yet.
    pub fn acknowledge(&mut self) {
        self.modify(IRQ | RECEIVE, ACK);
    }

    /// Mask notifications and clear the enable and receive bits. Serialize
    /// with the ISR. This cannot retract DMA accesses already issued on the bus.
    pub fn disable(&mut self) {
        self.modify(ENABLE | IRQ | RECEIVE, 0);
    }
}

impl Interrupt {
    /// Mask one enabled completion while leaving DONE for the owner.
    /// Returns whether a waiter should be notified. Exclude concurrent
    /// control register updates across this call.
    #[must_use]
    pub fn mask_if_done(&mut self) -> bool {
        let con = pac::Spi1::ptr().cast::<u32>();
        #[cfg(not(target_arch = "pi32v2"))]
        if let Some(model) = self.model {
            return mask_if_done((model.read)(con.addr()), |value| {
                (model.write)(con.addr(), value)
            });
        }
        // SAFETY: start splits only SPI1's aligned, 32-bit CON register
        // at offset zero. This handle can only inspect and mask completion.
        // No register block reference or second PAC handle is constructed.
        unsafe {
            mask_if_done(con.read_volatile(), |value| {
                con.cast_mut().write_volatile(value)
            })
        }
    }
}

fn mask_if_done(status: u32, write: impl FnOnce(u32)) -> bool {
    if status & (DONE | IRQ) != (DONE | IRQ) {
        return false;
    }
    write(status & !(IRQ | ACK));
    true
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

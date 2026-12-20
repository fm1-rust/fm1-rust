//! ALNK0 channel 3 transmit with two alternating halves of stereo PCM.
//!
//! The [register map] uses three bus widths. Use the PAC's byte accesses
//! for CON2 and CON3, halfwords for control and length, and a word for
//! ADR3. Only CON0 and CON2 need a read. Reading the active half never
//! reserves a DMA buffer for the CPU.
//!
//! [register map]: https://github.com/fm1-rust/fm1-rust/blob/0b8618b29d805188ca092c8e6df6ec5d918458fa/wl82-pac/README.md#dma-serial-ports-and-audio

use core::{marker::PhantomData, num::NonZeroU16};
use wl82_pac as pac;

const RUN: u16 = 1 << 11;
const CHANNEL: u8 = 1 << 3;
const ACK_ALL: u8 = 0x0f;

#[derive(Debug)]
enum Backend {
    Hardware(pac::Alnk0),
    #[cfg(not(target_arch = "pi32v2"))]
    Model {
        read: fn(usize) -> u32,
        write: fn(usize, u32),
    },
}

// Keep the bus width attached to the register in both backends.
#[derive(Clone, Copy)]
enum Write {
    Control(u16),
    Channels(u16),
    Ack(u8),
    Mode(u8),
    Address(u32),
    Length(u16),
}

/// An exclusive ALNK0 claim. Construction and drop leave the device alone.
#[derive(Debug)]
pub struct Alnk0 {
    backend: Backend,
    local: PhantomData<*mut ()>,
}

/// Points in the ALNK0 startup sequence where the board must configure
/// its routing, clock source, and codec pins. Each occurs once, in order.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Setup {
    /// Route ALNK0 to the selected pin group after clearing the controls.
    Route,
    /// Drive the master clock pin.
    MasterClock,
    /// Drive the frame and bit clock pins, in that order.
    SerialClocks,
    /// Select the board's audio clock source.
    ClockSource,
    /// Connect the data output after programming the DMA address.
    Data,
}

/// CPU-local channel 3 transmitter. Call [`Self::request_stop`] on shutdown.
/// Dropping or forgetting this handle alone can leave the engine running.
#[derive(Debug)]
pub struct Tx(Alnk0);

/// A snapshot at a channel 3 boundary. DMA can advance again immediately.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Boundary {
    active: u16,
}

impl Boundary {
    /// Half selected by DMA at the observation, either zero or one.
    #[must_use]
    pub fn active(self) -> u16 {
        self.active
    }

    /// Opposite half at the observation. Check [`Tx::advanced`] around
    /// a refill. The engine does not wait for software.
    #[must_use]
    pub fn inactive(self) -> usize {
        usize::from(self.active ^ 1)
    }
}

impl Alnk0 {
    /// Consume the PAC handle without touching retained state.
    #[must_use]
    pub fn new(port: pac::Alnk0) -> Self {
        Self {
            backend: Backend::Hardware(port),
            local: PhantomData,
        }
    }

    /// Use a host model. Addresses are absolute byte addresses. Values
    /// are zero-extended to a word and writes replace one register.
    #[cfg(not(target_arch = "pi32v2"))]
    #[must_use]
    pub fn simulated(read: fn(usize) -> u32, write: fn(usize, u32)) -> Self {
        Self {
            backend: Backend::Model { read, write },
            local: PhantomData,
        }
    }

    fn control(&self) -> u16 {
        match &self.backend {
            Backend::Hardware(port) => port.con0().read().bits(),
            #[cfg(not(target_arch = "pi32v2"))]
            #[allow(clippy::cast_possible_truncation, reason = "CON0 is a halfword.")]
            Backend::Model { read, .. } => read(pac::Alnk0::ptr().addr()) as u16,
        }
    }

    fn pending(&self) -> u8 {
        let status = match &self.backend {
            Backend::Hardware(port) => port.con2().read().bits(),
            #[cfg(not(target_arch = "pi32v2"))]
            #[allow(clippy::cast_possible_truncation, reason = "CON2 is a byte.")]
            Backend::Model { read, .. } => read(pac::Alnk0::ptr().addr().wrapping_add(8)) as u8,
        };
        // Pending flags occupy the upper nibble. Acknowledge the
        // corresponding channels by writing the lower nibble.
        status >> 4
    }

    // Each call has a fixed register. Keep the command dispatch out of
    // the generated ISR and initialization sequence even with opt-level=s.
    #[inline(always)]
    fn write(&mut self, command: Write) {
        match &self.backend {
            Backend::Hardware(port) => {
                // SAFETY: The PAC selects the aligned register and its bus
                // width. Only into_tx programs ADR3, LEN, or sets RUN. No
                // read-modify-write of a status or write-only register.
                unsafe {
                    match command {
                        Write::Control(v) => {
                            port.con0().write_with_zero(|w| w.bits(v));
                        }
                        Write::Channels(v) => {
                            port.con1().write_with_zero(|w| w.bits(v));
                        }
                        Write::Ack(v) => {
                            port.con2().write_with_zero(|w| w.bits(v));
                        }
                        Write::Mode(v) => {
                            port.con3().write_with_zero(|w| w.bits(v));
                        }
                        Write::Address(v) => {
                            port.adr(3).write_with_zero(|w| w.bits(v));
                        }
                        Write::Length(v) => {
                            port.len().write_with_zero(|w| w.bits(v));
                        }
                    }
                }
            }
            #[cfg(not(target_arch = "pi32v2"))]
            Backend::Model { write, .. } => {
                let (offset, value) = match command {
                    Write::Control(v) => (0, u32::from(v)),
                    Write::Channels(v) => (4, u32::from(v)),
                    Write::Ack(v) => (8, u32::from(v)),
                    Write::Mode(v) => (12, u32::from(v)),
                    Write::Address(v) => (0x1c, v),
                    Write::Length(v) => (0x20, u32::from(v)),
                };
                write(pac::Alnk0::ptr().addr().wrapping_add(offset), value);
            }
        }
    }

    /// Check RUN before touching the storage or changing board settings.
    #[must_use]
    pub fn is_running(&self) -> bool {
        self.control() & RUN != 0
    }

    /// Start channel 3 in the WL82 stereo transmit configuration. Each
    /// 24-bit sample occupies one 32-bit word. Call `setup` between
    /// register writes and `csync` just before setting RUN.
    ///
    /// # Safety
    ///
    /// Start from an idle, exclusively owned engine with valid clocks,
    /// correct board setup, and a working CSYNC barrier. Supply an even
    /// number of words per half. Reserve two adjacent halves of initialized,
    /// aligned, DMA-readable SRAM at `address`, without address wrap. Keep
    /// both halves reserved across late refills, stop requests, drop, and
    /// forget until the hardware is known quiescent. Only use CPU accesses
    /// valid in the presence of concurrent DMA reads.
    ///
    /// ```compile_fail,E0133
    /// use core::num::NonZeroU16;
    /// fn arm(port: wl82_hal::alnk::Alnk0, words: NonZeroU16) {
    ///     let _tx = port.into_tx(0x01c4_0000, words, |_| {}, || {});
    /// }
    /// ```
    #[must_use]
    pub unsafe fn into_tx(
        mut self,
        address: u32,
        words: NonZeroU16,
        mut setup: impl FnMut(Setup),
        csync: impl FnOnce(),
    ) -> Tx {
        self.write(Write::Control(0));
        self.write(Write::Channels(0));
        self.write(Write::Ack(0));
        self.write(Write::Mode(0));
        setup(Setup::Route);
        self.write(Write::Mode(3));
        setup(Setup::MasterClock);
        self.write(Write::Control(0x100));
        setup(Setup::SerialClocks);
        self.write(Write::Control(0x180));
        self.write(Write::Length(words.get()));
        setup(Setup::ClockSource);
        self.write(Write::Mode(0x83));
        self.write(Write::Channels(0x5000));
        self.write(Write::Address(address));
        setup(Setup::Data);
        self.write(Write::Ack(ACK_ALL));
        csync();
        self.write(Write::Control(0x180 | RUN));
        Tx(self)
    }
}

impl Tx {
    /// Acknowledge the observed pending channels, then sample the board
    /// timestamp immediately before observing the active half. A release
    /// during the timestamp callback stays pending. Only channel 3 produces
    /// a refill, even when other channels interrupt at the same time.
    #[must_use]
    pub fn take_boundary<T>(&mut self, timestamp: impl FnOnce() -> T) -> Option<(T, Boundary)> {
        let pending = self.0.pending();
        if pending == 0 {
            return None;
        }
        // Clear the old latch before sampling the selector. An ACK after
        // that read could erase a release during preemption. Two releases
        // can even restore the sampled half and hide a full turn.
        self.0.write(Write::Ack(pending));
        let before = timestamp();
        let active = self.0.control() >> 15;
        (pending & CHANNEL != 0).then_some((before, Boundary { active }))
    }

    /// Check both the half selector and the sticky channel 3 flag.
    /// Two transitions can restore the selector while leaving the flag set.
    /// Use the most recent boundary before another call acknowledges the
    /// latch. A false result does not reserve either half for the CPU.
    #[must_use]
    #[inline(always)]
    pub fn advanced(&self, boundary: Boundary) -> bool {
        self.0.control() >> 15 != boundary.active || self.0.pending() & CHANNEL != 0
    }

    /// Clear RUN, synchronize, then clear pending channels. This issues a
    /// stop request without claiming that outstanding reads have drained.
    pub fn request_stop(&mut self, csync: impl FnOnce()) {
        let control = self.0.control();
        self.0.write(Write::Control(control & !RUN));
        csync();
        self.0.write(Write::Ack(ACK_ALL));
    }
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

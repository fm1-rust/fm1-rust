// SPDX-FileCopyrightText: 2026 Julius Vitkauskas
// SPDX-License-Identifier: MIT-0
//! The 240 × 240 ST7789 on SPI1. RGB565 bytes are sent most significant byte first.
//! DMA uses a private SRAM strip, so pixels may come from RAM or flash.

#[cfg(feature = "async-display")]
mod asynchronous;
#[cfg(feature = "async-display")]
pub use asynchronous::{AsyncDisplay, on_spi1_interrupt};

#[cfg(feature = "embedded-graphics")]
pub mod graphics;
#[cfg(feature = "m-card")]
pub mod sd;

#[cfg(kani)]
mod proofs;
#[cfg(feature = "async-display")]
mod rows;

use crate::{
    dma::{Budget, Decision},
    gpio::{ChipSelect, DataCommand, DisplayPins},
    registers::*,
    time::{cycles, wait_cycles},
};
use core::{convert::Infallible, num::NonZeroU32};
use embedded_hal::digital::OutputPin;
use wl82_hal::spi;

/// Width and height of the addressable panel area, in pixels.
pub const SIZE: u16 = 240;
const TIMEOUT_CYCLES: u32 = 50 * 24_000;
const CHUNK: usize = SIZE as usize * 2 * 8;

// Keep the byte array passed to SPI DMA at the four-byte-aligned address.
#[repr(C, align(4))]
struct Staging([u8; CHUNK]);
static mut DMA_BUFFER: Staging = Staging([0; CHUNK]);
const _: () = assert!(align_of::<Staging>() >= 4 && size_of::<Staging>() == CHUNK);

unsafe extern "C" {
    fn fm1_dma_publish(bytes: *const u8, len: u32);
}

/// SPI1 divider relative to the peripheral (LSB) clock inherited from the
/// bootloader. The original BSP uses Div5. DUB-1 uses Div1 for pixels.
pub use wl82_hal::spi::Divider as SpiClock;

/// Exclusive SPI1 and display pins before ST7789 initialization.
#[derive(Debug)]
pub struct DisplayPort {
    pins: DisplayPins,
    port: spi::Spi1,
}
/// An initialized panel. Dropping it waits for pending DMA. Use [`Display::flush`]
/// to observe a transfer error before releasing the handle.
#[derive(Debug)]
pub struct Display {
    spi: Spi1,
    visible: bool,
}

#[derive(Debug)]
struct Spi1 {
    port: spi::Tx,
    #[cfg(feature = "async-display")]
    interrupt: Option<spi::Interrupt>,
    cs: ChipSelect,
    dc: DataCommand,
    transfer: Transfer,
    // This claim outlives the future. Even Mutex::into_inner after a
    // forgotten transaction must not grant the panel access to the strip.
    #[cfg(feature = "m-card")]
    card_pins: Option<crate::gpio::CardPins>,
    #[cfg(feature = "m-card")]
    clock: SpiClock,
}

// Legacy writes and card transfers reserve the entire allocation. Only
// a row transfer permits simultaneous rendering in the other half.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Region {
    Whole,
    #[cfg(feature = "async-display")]
    Half(rows::Half),
}

impl Region {
    fn offset(self) -> usize {
        match self {
            Self::Whole => 0,
            #[cfg(feature = "async-display")]
            Self::Half(half) => half.offset(),
        }
    }
}

// The transport retains this reservation even if the future is forgotten.
// Faulted permanently excludes both halves, including after a late DONE.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Transfer {
    Idle,
    Pending(u32, Region),
    Faulted,
}

/// Display validation and transport errors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// The rectangle is outside the screen or its RGB565 byte length is incorrect.
    InvalidRegion,
    /// SPI1 failed to finish within 50 ms. The driver stops SPI1 until reset.
    Timeout,
}

impl DisplayPort {
    pub(crate) fn new(pins: DisplayPins, #[cfg(fm1)] spi: wl82_pac::Spi1) -> Self {
        Self {
            pins,
            #[cfg(fm1)]
            port: spi::Spi1::new(spi),
            #[cfg(not(fm1))]
            port: spi::Spi1::simulated(read, write),
        }
    }

    /// Configure PC7–PC10 and wake the ST7789. Uses TIMER4 for reset delays.
    ///
    /// # Errors
    /// Returns [`Error::Timeout`] if SPI1 fails to complete an initialization command.
    pub fn init(self) -> Result<Display, Error> {
        self.init_with_clock(SpiClock::default())
    }

    /// Wake the panel at the original clock, then select the drawing clock.
    ///
    /// # Errors
    /// Returns [`Error::Timeout`] if an initialization command stalls.
    pub fn init_with_clock(self, clock: SpiClock) -> Result<Display, Error> {
        let mut spi = self.start_spi();
        spi.command(0x01)?;
        wait_cycles(150 * 24_000);
        spi.command(0x11)?;
        wait_cycles(120 * 24_000);
        spi.command_data(0x3a, &[0x55])?; // RGB565
        spi.command_data(0x36, &[0])?; // RGB, origin at top left
        spi.command(0x21)?; // IPS inversion
        spi.command(0x13)?; // normal mode
        spi.port.set_divider(clock);
        #[cfg(feature = "m-card")]
        {
            spi.clock = clock;
        }
        Ok(Display {
            spi,
            visible: false,
        })
    }

    fn start_spi(self) -> Spi1 {
        set(0x51020, 0x10);
        let (cs, dc) = self.pins.configure();
        let (port, interrupt) = self.port.start(SpiClock::Div5);
        #[cfg(not(feature = "async-display"))]
        let _ = interrupt;
        wait_cycles(100 * 24_000);
        let spi = Spi1 {
            port,
            #[cfg(feature = "async-display")]
            interrupt: Some(interrupt),
            cs,
            dc,
            transfer: Transfer::Idle,
            #[cfg(feature = "m-card")]
            card_pins: None,
            #[cfg(feature = "m-card")]
            clock: SpiClock::Div5,
        };
        // A powered-up card can mistake display traffic for commands.
        #[cfg(feature = "m-card")]
        let spi = sd::select_spi_mode(spi);
        spi
    }
}

impl Display {
    /// Draw a rectangle at (x, y) from exactly width × height × 2 row-major
    /// bytes. Empty in-bounds rectangles are no-ops. On timeout the screen
    /// can contain a partial update; subsequent transfers return `Timeout`.
    ///
    /// # Errors
    /// Returns [`Error::InvalidRegion`] for an out-of-bounds rectangle or a
    /// mismatched buffer length, and [`Error::Timeout`] on a stalled transfer.
    pub fn write_rect(
        &mut self,
        x: u16,
        y: u16,
        width: u16,
        height: u16,
        pixels: &[u8],
    ) -> Result<(), Error> {
        self.write_rect_buffered(x, y, width, height, pixels)?;
        if pixels.is_empty() {
            return Ok(());
        }
        self.flush()
    }

    /// Write a rectangle, leaving its last DMA transfer in progress. All input bytes
    /// have been copied on return. Render into the caller's buffer while SPI1 sends
    /// the staged pixels. The next write waits before reusing the DMA buffer.
    /// Call [`Self::flush`] to wait for the last pixels and reveal the first image.
    ///
    /// # Errors
    /// Returns the same errors as [`Self::write_rect`]. A pending transfer can
    /// also report a timeout on the next write or flush.
    pub fn write_rect_buffered(
        &mut self,
        x: u16,
        y: u16,
        width: u16,
        height: u16,
        pixels: &[u8],
    ) -> Result<(), Error> {
        self.validate_pixels(x, y, width, height, pixels)?;
        if !pixels.is_empty() {
            self.window(x, y, width, height)?;
            self.spi.write_bytes_buffered(pixels)?;
        }
        Ok(())
    }

    /// Fill one panel window with a native RGB565 color. Only one strip is
    /// prepared in RAM, then replayed by DMA as often as needed.
    ///
    /// # Errors
    /// Returns [`Error::InvalidRegion`] for an out-of-bounds window and
    /// [`Error::Timeout`] if SPI1 stalls.
    pub fn fill_rect(
        &mut self,
        x: u16,
        y: u16,
        width: u16,
        height: u16,
        rgb565: u16,
    ) -> Result<(), Error> {
        let bytes = self.region_bytes(x, y, width, height)?;
        if bytes == 0 {
            return Ok(());
        }
        self.window(x, y, width, height)?;
        self.spi.repeat_rgb565(rgb565.to_be_bytes(), bytes / 2)?;
        self.flush()
    }

    /// Finish the last buffered rectangle. The first completed rectangle turns on the panel.
    ///
    /// # Errors
    /// Returns [`Error::Timeout`] if SPI1 stalls or a previous transfer failed.
    pub fn flush(&mut self) -> Result<(), Error> {
        self.spi.check_panel()?;
        if matches!(self.spi.transfer, Transfer::Pending(..)) {
            self.spi.wait_dma()?;
            if !self.visible {
                self.spi.command(0x29)?;
                self.visible = true;
            }
        }
        Ok(())
    }

    fn validate_pixels(
        &self,
        x: u16,
        y: u16,
        width: u16,
        height: u16,
        pixels: &[u8],
    ) -> Result<(), Error> {
        if self.region_bytes(x, y, width, height)? != pixels.len() {
            return Err(Error::InvalidRegion);
        }
        Ok(())
    }

    fn region_bytes(&self, x: u16, y: u16, width: u16, height: u16) -> Result<usize, Error> {
        self.spi.check_panel()?;
        region_bytes(x, y, width, height)
    }

    #[allow(
        clippy::arithmetic_side_effects,
        reason = "Both nonempty axes were validated against SIZE."
    )]
    fn window(&mut self, x: u16, y: u16, width: u16, height: u16) -> Result<(), Error> {
        self.flush()?;
        let endpoints = |start: u16, len: u16| {
            let [a, b] = start.to_be_bytes();
            let [c, d] = (start + len - 1).to_be_bytes();
            [a, b, c, d]
        };
        self.spi.command_data(0x2a, &endpoints(x, width))?;
        self.spi.command_data(0x2b, &endpoints(y, height))?;
        self.spi.command(0x2c)
    }
}

impl Spi1 {
    fn check_panel(&self) -> Result<(), Error> {
        #[cfg(feature = "m-card")]
        if self.card_pins.is_some() {
            return Err(Error::Timeout);
        }
        if self.transfer == Transfer::Faulted {
            return Err(Error::Timeout);
        }
        Ok(())
    }

    fn write_bytes_buffered(&mut self, bytes: &[u8]) -> Result<(), Error> {
        for chunk in bytes.chunks(CHUNK) {
            self.wait_dma()?;
            self.stage_bytes(chunk, false)?;
        }
        Ok(())
    }

    fn repeat_rgb565(&mut self, pixel: [u8; 2], count: usize) -> Result<(), Error> {
        for len in self.solid_transfers(pixel, count)? {
            self.wait_dma()?;
            self.start_dma(len, false)?;
        }
        Ok(())
    }

    // Stage the color once. The iterator holds only byte counts, so the staging
    // buffer stays exclusively with the transport between DMA submissions.
    #[allow(
        clippy::arithmetic_side_effects,
        reason = "The pixel counts converted to byte lengths are bounded by CHUNK / 2."
    )]
    fn solid_transfers(
        &mut self,
        pixel: [u8; 2],
        count: usize,
    ) -> Result<impl Iterator<Item = usize> + use<>, Error> {
        const PIXELS: usize = CHUNK / 2;
        self.wait_dma()?;
        self.staging()?
            .as_chunks_mut::<2>()
            .0
            .get_mut(..count.min(PIXELS))
            .ok_or(Error::InvalidRegion)?
            .fill(pixel);
        let tail = (count % PIXELS) * 2;
        Ok(core::iter::repeat_n(CHUNK, count / PIXELS).chain((tail != 0).then_some(tail)))
    }

    fn check_idle(&self) -> Result<(), Error> {
        match self.transfer {
            Transfer::Idle => Ok(()),
            Transfer::Pending(..) | Transfer::Faulted => Err(Error::Timeout),
        }
    }

    fn staging(&mut self) -> Result<&mut [u8; CHUNK], Error> {
        self.check_idle()?;
        let staging = &raw mut DMA_BUFFER;
        // SAFETY: the sole SPI1 transport owns the initialized static. Callers wait for
        // DMA completion and propagate timeouts before reaching here. The returned
        // borrow of self prevents starting another transfer while the slice is live.
        Ok(unsafe { &mut (*staging).0 })
    }

    fn stage_bytes(&mut self, bytes: &[u8], interrupt: bool) -> Result<(), Error> {
        self.staging()?
            .get_mut(..bytes.len())
            .ok_or(Error::InvalidRegion)?
            .copy_from_slice(bytes);
        self.start_dma(bytes.len(), interrupt)
    }

    fn start_dma(&mut self, len: usize, interrupt: bool) -> Result<(), Error> {
        self.check_panel()?;
        let len = self.dma_count(len)?;
        self.begin(true, interrupt);
        self.submit_tx(len, Region::Whole);
        Ok(())
    }

    fn dma_count(&self, len: usize) -> Result<NonZeroU32, Error> {
        self.check_idle()?;
        if len > CHUNK {
            return Err(Error::InvalidRegion);
        }
        u32::try_from(len)
            .ok()
            .and_then(NonZeroU32::new)
            .ok_or(Error::InvalidRegion)
    }

    fn submit_tx(&mut self, len: NonZeroU32, region: Region) {
        self.transfer = Transfer::Pending(cycles(), region);
        let bytes = (&raw const DMA_BUFFER)
            .cast::<u8>()
            .wrapping_add(region.offset());
        // SAFETY: All callers checked Idle and a nonzero length <= CHUNK
        // with dma_count and prepared SPI1 for fresh DONE. start_half also
        // checks the half length. Both offsets are multiples of four in
        // the permanently allocated, initialized, aligned strip. Publish
        // through CSYNC before ADR and CNT. Pending excludes whole-strip
        // access and writes to this region until DONE is acknowledged.
        // A timeout permanently excludes both halves.
        unsafe {
            fm1_dma_publish(bytes, len.get());
            self.port.start_dma(bus_address(bytes), len);
        }
    }

    fn wait_dma(&mut self) -> Result<(), Error> {
        match self.transfer {
            Transfer::Idle => Ok(()),
            Transfer::Pending(start, _) => self.finish(start),
            Transfer::Faulted => Err(Error::Timeout),
        }
    }

    fn begin(&mut self, data: bool, interrupt: bool) {
        let Ok(()) = self.dc.set_state(data.into());
        let Ok(()) = self.cs.set_low();
        with_interrupts_masked(|| self.port.prepare(interrupt));
    }

    fn finish(&mut self, start: u32) -> Result<(), Error> {
        let result = self.wait_done(start);
        // The card is selected while the panel is idle. Match its high
        // data level before switching CS back to the card.
        #[cfg(feature = "m-card")]
        let Ok(()) = self.dc.set_high();
        let Ok(()) = self.cs.set_high();
        result
    }

    fn wait_done(&mut self, start: u32) -> Result<(), Error> {
        let budget = Budget::new(start, TIMEOUT_CYCLES);
        loop {
            // The IRQ only masks notification. Consume the fresh completion
            // here, even when preemption carried us past the deadline.
            let Ok(decision) = budget.poll(cycles(), || Ok::<_, Infallible>(self.port.is_done()));
            match decision {
                Decision::Pending => continue,
                Decision::Complete => {
                    with_interrupts_masked(|| self.port.acknowledge());
                    self.transfer = Transfer::Idle;
                    return Ok(());
                }
                Decision::Expired => {
                    self.transfer = Transfer::Faulted;
                    with_interrupts_masked(|| self.port.disable());
                    return Err(Error::Timeout);
                }
            }
        }
    }

    fn command(&mut self, command: u8) -> Result<(), Error> {
        self.check_panel()?;
        self.wait_dma()?;
        self.begin(false, false);
        self.port.send_byte(command);
        self.finish(cycles())
    }
    fn command_data(&mut self, command: u8, data: &[u8]) -> Result<(), Error> {
        self.command(command)?;
        self.write_bytes_buffered(data)?;
        self.wait_dma()
    }
}
impl Drop for Display {
    fn drop(&mut self) {
        let _ = self.flush();
    }
}

#[allow(
    clippy::arithmetic_side_effects,
    reason = "Short-circuit bounds checks limit each dimension to 240 before multiplication."
)]
fn region_bytes(x: u16, y: u16, w: u16, h: u16) -> Result<usize, Error> {
    if x > SIZE || y > SIZE || w > SIZE - x || h > SIZE - y {
        return Err(Error::InvalidRegion);
    }
    Ok(usize::from(w) * usize::from(h) * 2)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounds_checked_before_io() {
        assert_eq!(region_bytes(0, 0, 240, 240), Ok(115200));
        assert_eq!(region_bytes(239, 239, 1, 1), Ok(2));
        assert_eq!(region_bytes(240, 240, 0, 0), Ok(0));
        for (x, y, w, h) in [(239, 239, 2, 1), (65535, 1, 2, 1), (0, 0, 65535, 65535)] {
            assert_eq!(region_bytes(x, y, w, h), Err(Error::InvalidRegion));
        }
    }
}

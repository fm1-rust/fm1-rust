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
#[cfg(feature = "sd-card")]
pub mod sd;

use crate::{
    gpio::{ChipSelect, DataCommand, DisplayPins},
    registers::*,
    time::{cycles, wait_cycles},
};
use embedded_hal::digital::OutputPin;

/// Width and height of the addressable panel area, in pixels.
pub const SIZE: u16 = 240;
const DONE: u32 = 1 << 15;
const ACK: u32 = 1 << 14;
const IRQ_ENABLE: u32 = 1 << 13;
const TIMEOUT_CYCLES: u32 = 50 * 24_000;
const CHUNK: usize = SIZE as usize * 2 * 8;

// Keep the byte array passed to SPI DMA at the four-byte-aligned address.
#[repr(C, align(4))]
struct Staging([u8; CHUNK]);
static mut DMA_BUFFER: Staging = Staging([0; CHUNK]);

/// SPI1 clock relative to the peripheral (LSB) clock inherited from the bootloader.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[repr(u32)]
pub enum SpiClock {
    /// LSB / 5, the original BSP setting.
    #[default]
    Div5 = 4,
    /// Full LSB clock, as used by DUB-1 for pixel transfers.
    Div1 = 0,
}

/// Exclusive SPI1 and display pins before ST7789 initialization.
#[derive(Debug)]
pub struct DisplayPort {
    pins: DisplayPins,
    port: Registers,
}

#[derive(Debug)]
struct Registers {
    #[cfg(fm1)]
    spi: wl82_pac::Spi1,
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
    port: Registers,
    cs: ChipSelect,
    dc: DataCommand,
    failed: bool,
    pending_since: Option<u32>,
    /// The panel's clock, to restore after the card's.
    #[cfg(feature = "sd-card")]
    clock: SpiClock,
}

/// Display validation and transport errors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// The rectangle is outside the screen or its RGB565 byte length is incorrect.
    InvalidRegion,
    /// SPI1 failed to finish within 50 ms. The driver stops SPI1 until reset.
    Timeout,
}

impl Registers {
    // Keep control updates on the BSP's interrupt-masked read-modify-write
    // path. The SPI1 interrupt also clears IRQ_ENABLE in this register.
    fn con_addr(&self) -> usize {
        #[cfg(fm1)]
        {
            self.spi.con().as_ptr().addr()
        }
        #[cfg(not(fm1))]
        {
            wl82_pac::Spi1::ptr().addr()
        }
    }

    fn control(&self) -> u32 {
        #[cfg(fm1)]
        {
            self.spi.con().read().bits()
        }
        #[cfg(not(fm1))]
        {
            read(self.con_addr())
        }
    }

    fn baud_addr(&self) -> usize {
        #[cfg(fm1)]
        {
            self.spi.baud().as_ptr().addr()
        }
        #[cfg(not(fm1))]
        {
            self.con_addr().wrapping_add(4)
        }
    }

    fn buf_addr(&self) -> usize {
        #[cfg(fm1)]
        {
            self.spi.buf().as_ptr().addr()
        }
        #[cfg(not(fm1))]
        {
            self.con_addr().wrapping_add(8)
        }
    }

    fn dma_addresses(&self) -> (usize, usize) {
        #[cfg(fm1)]
        {
            (
                self.spi.adr().as_ptr().addr(),
                self.spi.cnt().as_ptr().addr(),
            )
        }
        #[cfg(not(fm1))]
        {
            (
                self.con_addr().wrapping_add(0x0c),
                self.con_addr().wrapping_add(0x10),
            )
        }
    }
}

impl DisplayPort {
    pub(crate) fn new(pins: DisplayPins, #[cfg(fm1)] spi: wl82_pac::Spi1) -> Self {
        Self {
            pins,
            port: Registers {
                #[cfg(fm1)]
                spi,
            },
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
        spi.set_clock(clock);
        Ok(Display {
            spi,
            visible: false,
        })
    }

    fn start_spi(self) -> Spi1 {
        set(0x51020, 0x10);
        let (cs, dc) = self.pins.configure();
        write(self.port.con_addr(), 0x4021);
        write(self.port.baud_addr(), SpiClock::Div5 as u32);
        wait_cycles(100 * 24_000);
        #[cfg_attr(not(feature = "sd-card"), allow(unused_mut))]
        let mut spi = Spi1 {
            port: self.port,
            cs,
            dc,
            failed: false,
            pending_since: None,
            #[cfg(feature = "sd-card")]
            clock: SpiClock::Div5,
        };
        // A fresh card takes the panel's traffic for SD bus commands.
        #[cfg(feature = "sd-card")]
        sd::select_spi_mode(&mut spi);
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
        if self.spi.failed {
            return Err(Error::Timeout);
        }
        if self.spi.pending_since.is_some() {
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
        if self.spi.failed {
            return Err(Error::Timeout);
        }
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
    fn set_clock(&mut self, clock: SpiClock) {
        write(self.port.baud_addr(), clock as u32);
        #[cfg(feature = "sd-card")]
        {
            self.clock = clock;
        }
    }

    fn write_bytes_buffered(&mut self, bytes: &[u8]) -> Result<(), Error> {
        for chunk in bytes.chunks(CHUNK) {
            self.wait_dma()?;
            self.stage_bytes(chunk, false);
        }
        Ok(())
    }

    fn repeat_rgb565(&mut self, pixel: [u8; 2], count: usize) -> Result<(), Error> {
        for len in self.solid_transfers(pixel, count)? {
            self.wait_dma()?;
            self.start_dma(len, false);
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
        self.staging()[..count.min(PIXELS) * 2]
            .as_chunks_mut::<2>()
            .0
            .fill(pixel);
        let tail = (count % PIXELS) * 2;
        Ok(core::iter::repeat_n(CHUNK, count / PIXELS).chain((tail != 0).then_some(tail)))
    }

    fn staging(&mut self) -> &mut [u8; CHUNK] {
        debug_assert!(!self.failed && self.pending_since.is_none());
        let staging = &raw mut DMA_BUFFER;
        // SAFETY: the sole SPI1 transport owns the initialized static. Callers wait for
        // DMA completion and propagate timeouts before reaching here. The returned
        // borrow of self prevents starting another transfer while the slice is live.
        unsafe { &mut (*staging).0 }
    }

    fn stage_bytes(&mut self, bytes: &[u8], interrupt: bool) {
        self.staging()[..bytes.len()].copy_from_slice(bytes);
        self.start_dma(bytes.len(), interrupt);
    }

    fn start_dma(&mut self, len: usize, interrupt: bool) {
        self.begin(true, interrupt);
        self.submit_dma(len);
    }

    // Start a transfer of the strip in the direction and with the pins
    // already selected by the caller.
    #[allow(
        clippy::cast_possible_truncation,
        reason = "All callers pass 1..=CHUNK bytes."
    )]
    fn submit_dma(&mut self, len: usize) {
        unsafe extern "C" {
            fn fm1_dma_publish(bytes: *const u8, len: u32);
        }
        assert!((1..=CHUNK).contains(&len));
        self.pending_since = Some(cycles());

        // Pass the strip through an opaque CSYNC call so the compiler
        // makes its contents visible before writing the transfer count.
        let (adr, cnt) = self.port.dma_addresses();
        let bytes = (&raw const DMA_BUFFER).cast::<u8>();
        // SAFETY: The first len bytes are initialized. The aligned strip is
        // reserved permanently and only reused after confirmed completion.
        unsafe { fm1_dma_publish(bytes, len as u32) };
        write(adr, bus_address(bytes));
        write(cnt, len as u32);
    }

    fn wait_dma(&mut self) -> Result<(), Error> {
        if self.failed {
            return Err(Error::Timeout);
        }
        if let Some(start) = self.pending_since.take() {
            self.finish(start)?;
        }
        Ok(())
    }

    fn begin(&mut self, data: bool, interrupt: bool) {
        let Ok(()) = self.dc.set_state(data.into());
        let Ok(()) = self.cs.set_low();
        modify(
            self.port.con_addr(),
            IRQ_ENABLE,
            ACK | if interrupt { IRQ_ENABLE } else { 0 },
        );
    }
    fn finish(&mut self, start: u32) -> Result<(), Error> {
        self.wait_done(start)?;
        // A selected card idles its data output high on the D/C line, and the
        // card is selected whenever the panel is not. Match its level.
        #[cfg(feature = "sd-card")]
        let Ok(()) = self.dc.set_high();
        let Ok(()) = self.cs.set_high();
        Ok(())
    }
    fn wait_done(&mut self, start: u32) -> Result<(), Error> {
        loop {
            let expired = cycles().wrapping_sub(start) >= TIMEOUT_CYCLES;
            if self.port.control() & DONE != 0 {
                break;
            }
            if expired {
                clear(self.port.con_addr(), 1);
                let Ok(()) = self.cs.set_high();
                self.failed = true;
                return Err(Error::Timeout);
            }
        }
        set(self.port.con_addr(), ACK);
        Ok(())
    }
    fn command(&mut self, command: u8) -> Result<(), Error> {
        self.wait_dma()?;
        self.begin(false, false);
        write(self.port.buf_addr(), u32::from(command));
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

use super::{
    Budget, CHUNK, Display, Error, Spi1, TIMEOUT_CYCLES, Transfer, cycles, with_interrupts_masked,
};
use crate::Cpu0;
use core::{
    cell::Cell,
    future::poll_fn,
    pin::pin,
    task::{Poll, Waker},
};
use critical_section::Mutex;
use embedded_hal_async::delay::DelayNs;
use wl82_hal::spi::Interrupt;

// The board gives CPU0 one display, with one staging strip and one possible waiter.
static WAITER: Mutex<Cell<Option<Waker>>> = Mutex::new(Cell::new(None));
static COMPLETION: Mutex<Cell<Option<Cpu0<Interrupt>>>> = Mutex::new(Cell::new(None));

/// Service the LCD's DMA completion interrupt. Bind this function to SPI1 on CPU0.
pub fn on_spi1_interrupt() {
    // The interrupted display owns SPI1. Only inspect and mask its completion
    // interrupt here, under the same exclusion as the driver's control updates.
    if !crate::cpu0::on_cpu0() {
        return;
    }
    if let Some(waker) = critical_section::with(|cs| {
        // Before the first async writer there is no SPI1 interrupt handle.
        // Even a completion before the first poll must mask the source.
        let slot = COMPLETION.borrow(cs);
        let mut interrupt = slot.take()?;
        let ready = interrupt.mask_if_done();
        slot.set(Some(interrupt));
        if ready {
            WAITER.borrow(cs).take()
        } else {
            None
        }
    }) {
        waker.wake();
    }
}

/// Buffered LCD writes with interrupt-driven pixel DMA and a timer for stalled transfers.
#[derive(Debug)]
pub struct AsyncDisplay<'a, D> {
    lcd: &'a mut Display,
    delay: &'a mut D,
}

impl Display {
    /// Finish any preceding blocking writes and borrow the display for async drawing.
    /// Bind SPI1 to [`on_spi1_interrupt`] and supply an independent async timer.
    ///
    /// # Errors
    /// Returns [`Error::Timeout`] if a preceding transfer failed.
    pub fn as_async<'a, D: DelayNs>(
        &'a mut self,
        delay: &'a mut D,
    ) -> Result<AsyncDisplay<'a, D>, Error> {
        self.flush()?;
        self.spi.install_interrupt();
        Ok(AsyncDisplay { lcd: self, delay })
    }
}

impl Spi1 {
    pub(super) fn install_interrupt(&mut self) {
        // Install the mask-only handle before the first interrupt-enabled
        // transfer. A cancelled or forgotten writer leaves it installed.
        if let Some(interrupt) = self.interrupt.take() {
            let interrupt = Cpu0::from(interrupt);
            critical_section::with(|cs| COMPLETION.borrow(cs).set(Some(interrupt)));
        }
    }
}

impl<D: DelayNs> AsyncDisplay<'_, D> {
    /// Fill a rectangle with one RGB565 color, yielding while SPI1 sends each
    /// strip. Completion includes the final transfer. Cancelling may leave a
    /// partial fill on screen. The display retains ownership of the pending DMA.
    ///
    /// # Errors
    /// Returns the same errors as [`Display::fill_rect`].
    pub async fn fill_rect(
        &mut self,
        x: u16,
        y: u16,
        width: u16,
        height: u16,
        rgb565: u16,
    ) -> Result<(), Error> {
        let bytes = self.lcd.region_bytes(x, y, width, height)?;
        if bytes == 0 {
            return Ok(());
        }
        self.flush().await?;
        self.lcd.window(x, y, width, height)?;
        for len in self
            .lcd
            .spi
            .solid_transfers(rgb565.to_be_bytes(), bytes / 2)?
        {
            self.wait_for_dma().await;
            self.lcd.spi.wait_dma()?;
            self.lcd.spi.start_dma(len, true)?;
        }
        self.flush().await
    }

    /// Copy a rectangle into the DMA strip, yielding before each reuse. The last
    /// transfer stays in flight so the caller can prepare the next rectangle.
    /// If cancelled, a prefix of the rectangle may already have been submitted.
    ///
    /// # Errors
    /// Returns the same errors as [`Display::write_rect_buffered`].
    pub async fn write_rect_buffered(
        &mut self,
        x: u16,
        y: u16,
        width: u16,
        height: u16,
        pixels: &[u8],
    ) -> Result<(), Error> {
        self.lcd.validate_pixels(x, y, width, height, pixels)?;
        if pixels.is_empty() {
            return Ok(());
        }
        self.flush().await?;
        self.lcd.window(x, y, width, height)?;
        for chunk in pixels.chunks(CHUNK) {
            self.wait_for_dma().await;
            self.lcd.spi.wait_dma()?;
            self.lcd.spi.stage_bytes(chunk, true)?;
        }
        Ok(())
    }

    /// Stream one panel window in complete rows. The callback receives
    /// the absolute panel y coordinate and exactly `width` RGB565 pixels,
    /// starting at `x`. Overwrite every pair, most significant byte first.
    /// The previous contents are unspecified.
    ///
    /// Rectangles up to 1,920 pixels use one pixel transfer. Larger draws
    /// alternate halves of the existing strip. The synchronous callback
    /// can render ahead while SPI1 is still reading the previous half.
    /// Success includes the final flush. Cancellation can leave a partial
    /// image. The display retains any submitted DMA until it finishes.
    ///
    /// The callback cannot keep a row after handing it back to SPI1.
    ///
    /// ```compile_fail,E0521
    /// async fn retain<D: embedded_hal_async::delay::DelayNs>(
    ///     lcd: &mut fm1::display::AsyncDisplay<'_, D>,
    /// ) {
    ///     let mut saved = None;
    ///     lcd.write_rect_rows(0, 0, 1, 1, |_, row| saved = Some(row)).await.unwrap();
    ///     saved.unwrap()[0] = [0; 2];
    /// }
    /// ```
    ///
    /// # Errors
    /// Returns [`Error::InvalidRegion`] for an out-of-bounds rectangle or
    /// [`Error::Timeout`] on transport failure. Empty rectangles do nothing.
    pub async fn write_rect_rows(
        &mut self,
        x: u16,
        mut y: u16,
        width: u16,
        mut height: u16,
        mut render: impl FnMut(u16, &mut [[u8; 2]]),
    ) -> Result<(), Error> {
        let bytes = self.lcd.region_bytes(x, y, width, height)?;
        if bytes == 0 {
            return Ok(());
        }
        self.flush().await?;
        self.lcd.window(x, y, width, height)?;
        if bytes <= CHUNK {
            let strip = self
                .lcd
                .spi
                .staging()?
                .get_mut(..bytes)
                .ok_or(Error::InvalidRegion)?;
            let pixels = strip.as_chunks_mut::<2>().0;
            super::rows::fill_rows(pixels, y, usize::from(width), height, &mut render)?;
            self.lcd.spi.start_dma(bytes, true)?;
            return self.flush().await;
        }

        // A nonempty panel row is at most 240 pixels. Each half holds
        // 960 pixels, so at least four complete rows always fit.
        let capacity = super::rows::PIXELS
            .checked_div(usize::from(width))
            .and_then(|n| u16::try_from(n).ok())
            .filter(|&n| n != 0)
            .ok_or(Error::InvalidRegion)?;
        while height != 0 {
            let rows = height.min(capacity);
            let (half, len) = self.lcd.spi.render_half(y, width, rows, &mut render)?;

            // Render first, then retire the previous DMA. A display flush
            // here could send DISPON in the middle of the first RAMWR.
            self.wait_for_dma().await;
            self.lcd.spi.wait_dma()?;
            self.lcd.spi.start_half(half, len)?;
            y = y.checked_add(rows).ok_or(Error::InvalidRegion)?;
            height = height.checked_sub(rows).ok_or(Error::InvalidRegion)?;
        }
        self.flush().await
    }

    /// Await the last buffered pixels and reveal the first completed rectangle.
    /// Cancelling a wait leaves the pending transfer owned by the display.
    ///
    /// # Errors
    /// Returns [`Error::Timeout`] if SPI1 stalls or a previous transfer failed.
    pub async fn flush(&mut self) -> Result<(), Error> {
        self.wait_for_dma().await;
        self.lcd.flush()
    }

    async fn wait_for_dma(&mut self) {
        self.lcd.spi.wait_for_dma(self.delay).await;
    }
}

impl Spi1 {
    // Only wait for notification. The owner still has to retire the
    // transfer after observing DONE, including on timer expiry.
    pub(super) async fn wait_for_dma(&mut self, delay: &mut impl DelayNs) {
        let Transfer::Pending(start, _) = self.transfer else {
            return;
        };
        let remaining = Budget::new(start, TIMEOUT_CYCLES).remaining(cycles());
        let port = &mut self.port;
        if !port.is_done() && remaining != 0 {
            let mut timeout = pin!(delay.delay_us(remaining.div_ceil(24)));
            let _registration = Registration;
            // An SD session can inherit a blocking pixel transfer.
            // Preserve a DONE that raced us while enabling its interrupt.
            #[cfg(feature = "m-card")]
            with_interrupts_masked(|| port.unmask_interrupt());
            poll_fn(|cx| {
                let waker = cx.waker().clone();
                drop(critical_section::with(|cs| {
                    WAITER.borrow(cs).replace(Some(waker))
                }));
                // Completion may have raced registration. DONE stays set until flush.
                if port.is_done() || timeout.as_mut().poll(cx).is_ready() {
                    Poll::Ready(())
                } else {
                    Poll::Pending
                }
            })
            .await;
        }
        // A fast completion can be observed before its interrupt is dispatched.
        // Keep the following synchronous window commands out of the IRQ path.
        with_interrupts_masked(|| port.mask_interrupt());
    }
}

// A cancelled flush can leave its writer alive for a subsequent wait.
struct Registration;
impl Drop for Registration {
    fn drop(&mut self) {
        drop(critical_section::with(|cs| WAITER.borrow(cs).take()));
    }
}

impl<D> Drop for AsyncDisplay<'_, D> {
    fn drop(&mut self) {
        // A blocking caller can now finish any staged transfer using DONE.
        with_interrupts_masked(|| self.lcd.spi.port.mask_interrupt());
    }
}

// Exercise the real Drop implementation without polling a timer. A
// cancelled draw owns no part of the transport's DMA reservation.
#[cfg(kani)]
pub(super) fn abandon_writer(lcd: &mut Display, forget: bool) {
    let writer = AsyncDisplay {
        lcd,
        delay: &mut (),
    };
    if forget {
        core::mem::forget(writer);
    }
}

//! A microSD card on the LCD's SPI1, as wired by the [m-card] adapter.
//!
//! The adapter sits between the display cable and the main board. The card
//! shares the panel's clock and data lines, and answers on the panel's D/C line:
//!
//! | Card | FM-1 |
//! | --- | --- |
//! | CLK | PC9, the panel's clock |
//! | DI | PC10, the panel's data |
//! | DO | PC8, the panel's D/C |
//! | CS | PC7 inverted, so the card is selected while the panel is not |
//!
//! [`SdSpi`] is an asynchronous [`SpiDevice`] for an SD card driver, with a block
//! read of its own. It shares the [`Display`] through a mutex and holds it for
//! one transaction at a time, so drawing and card traffic alternate. The
//! `fm1-fat32` crate starts the card and reads files.
//!
//! The pin sequence follows Felucca's `boards/fm1/fm1_sd_hw.h`.
//!
//! [m-card]: https://github.com/jvitkauskas/m-card

use super::{DMA_BUFFER, Display, Spi1, Transfer, fm1_dma_publish};
use crate::{gpio::CardPins, registers::*, time::cycles};
use core::num::NonZeroU8;
use embassy_sync::{blocking_mutex::raw::RawMutex, mutex::Mutex};
use embedded_hal::digital::OutputPin;
use embedded_hal_async::{
    delay::DelayNs,
    spi::{ErrorKind, ErrorType, Operation, SpiDevice},
};

/// Shorter runs, and the last bytes of a run, move without DMA.
const MIN_DMA: usize = 16;
/// Keeps a transfer far below the 50 ms limit even at [`Clock::IDENTIFY`].
const MAX_DMA: usize = 1024;

/// A card programs a block within 250 ms, or 500 ms on SDXC.
const BUSY_CYCLES: u32 = 600 * 24_000;

/// A card finds a block within 100 ms. Most take less than one.
const ACCESS_CYCLES: u32 = 200 * 24_000;
/// How much to receive at a time while waiting for a block.
const ACCESS_CHUNK: usize = 65;
/// A response follows its command after at most eight idle bytes.
const RESPONSE_BYTES: usize = 9;
/// Starts a data block.
const DATA_TOKEN: u8 = 0xfe;

/// The card's SPI clock, as a division of the 60 MHz peripheral clock.
///
/// The bootloader sets the peripheral clock. Some versions leave it at 53 MHz,
/// which slows every setting by the same ratio.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Clock(u8);

impl Clock {
    /// Below 400 kHz, the limit while a card starts.
    pub const IDENTIFY: Self = Self(165);

    /// Clocks for data, fastest first: 20, 15, 12, 10, 8.6, 7.5, 6.7, 6 and
    /// 5 MHz. The adapter's series resistors and the card decide which of them
    /// reads correctly.
    pub const DATA: [Self; 9] = [
        Self(3),
        Self(4),
        Self(5),
        Self(6),
        Self(7),
        Self(8),
        Self(9),
        Self(10),
        Self(12),
    ];

    /// The division of the peripheral clock.
    #[must_use]
    pub const fn divider(self) -> u8 {
        self.0
    }
}

/// Card transport errors.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    /// The display transport failed. A timeout reserves SPI1 until reset.
    Display(super::Error),
    /// The card stayed busy with an earlier write.
    Busy,
}

impl From<super::Error> for Error {
    fn from(error: super::Error) -> Self {
        Self::Display(error)
    }
}

impl embedded_hal_async::spi::Error for Error {
    fn kind(&self) -> ErrorKind {
        ErrorKind::Other
    }
}

/// Why [`SdSpi::read_block`] has no data.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReadError {
    /// The transport failed.
    Bus(Error),
    /// The card did not answer, or sent no block within 200 ms.
    Timeout,
    /// The card refused the command with this response, or sent this in place
    /// of a block.
    Rejected(u8),
}

impl From<Error> for ReadError {
    fn from(error: Error) -> Self {
        Self::Bus(error)
    }
}

/// The card's side of SPI1, as an asynchronous [`SpiDevice`].
///
/// Bind SPI1 to [`on_spi1_interrupt`](super::on_spi1_interrupt) and supply an
/// independent async timer, as for [`Display::as_async`]. Each transaction waits for
/// the mutex and for the panel's last transfer, then returns SPI1 to the panel
/// at its own clock.
///
/// Dropping a transaction waits for any pending DMA and clocks the card
/// off the bus. Each wait has a 50 ms budget. Call [`Self::wake`] before
/// restarting an interrupted card operation. A stalled release or forgetting
/// an active session keeps the bus reserved until reset.
#[derive(Debug)]
pub struct SdSpi<'a, M: RawMutex, D> {
    lcd: &'a Mutex<M, Display>,
    delay: D,
    clock: Clock,
}

impl<'a, M: RawMutex, D: DelayNs> SdSpi<'a, M, D> {
    /// Share `lcd` with the card, at [`Clock::IDENTIFY`]. Sends nothing.
    pub const fn new(lcd: &'a Mutex<M, Display>, delay: D) -> Self {
        Self {
            lcd,
            delay,
            clock: Clock::IDENTIFY,
        }
    }

    /// The clock used by the next transaction.
    pub const fn set_clock(&mut self, clock: Clock) {
        self.clock = clock;
    }

    /// Bring the card to a state where it accepts its reset command, CMD0.
    ///
    /// A reset of the FM-1 leaves the card powered. It can still be in the
    /// middle of a transfer the previous firmware started, and some cards ignore
    /// CMD0 until that ends. This finishes a half-sent block, stops an open
    /// multiple-block read or write, and waits until the card is idle. It also
    /// supplies the clocks a card needs after power-on. A card that has already
    /// started stays started, so this also recovers from a read whose end was
    /// missed. With no card it does nothing. It always runs at [`Clock::IDENTIFY`].
    ///
    /// # Errors
    /// Returns [`Error::Busy`] if the card is still programming after about
    /// 600 ms. Resetting it then could damage it. Returns [`Error::Display`] if
    /// SPI1 stalls.
    pub async fn wake(&mut self) -> Result<(), Error> {
        const STOP_READ: [u8; 6] = [0x4c, 0, 0, 0, 0, 0x61]; // CMD12
        const STOP_WRITE: u8 = 0xfd;

        let mut lcd = self.lcd.lock().await;
        let mut bus = Session::open(&mut lcd, Clock::IDENTIFY, &mut self.delay).await?;
        for _ in 0..10 {
            bus.byte(0xff)?; // At least 74 clocks while deselected.
        }
        bus.select();
        // A data block has at most 512 bytes, its CRC, and the response left.
        bus.receive(None, 515, &mut self.delay).await?;
        for byte in STOP_READ {
            bus.byte(byte)?;
        }
        bus.receive(None, 8, &mut self.delay).await?;
        bus.wait_ready(&mut self.delay).await?;
        bus.byte(STOP_WRITE)?;
        bus.receive(None, 8, &mut self.delay).await?;
        bus.wait_ready(&mut self.delay).await?;
        bus.finish()
    }

    /// Send `command` and receive the 512-byte block it asks for. Returns the
    /// CRC that came with the block, for the caller to compare.
    ///
    /// The card stays selected from the command to the end of the block. It can
    /// take its time before the block starts, and a [`SpiDevice`] transaction has
    /// a fixed length, so it would have to deselect the card to wait any longer.
    /// Some cards then drop part of the block.
    ///
    /// # Errors
    /// Returns a [`ReadError`]. The card may still send the block afterwards.
    /// Call [`Self::wake`] before the next command. A failed release takes
    /// precedence over a card error because the bus then needs a reset.
    pub async fn read_block(
        &mut self,
        command: &[u8; 6],
        block: &mut [u8; 512],
    ) -> Result<u16, ReadError> {
        let mut lcd = self.lcd.lock().await;
        let mut bus = Session::open(&mut lcd, self.clock, &mut self.delay).await?;
        bus.select();
        bus.send(command, &mut self.delay).await?;
        let mut response = 0xff;
        for _ in 0..RESPONSE_BYTES {
            response = bus.byte(0xff)?;
            if response != 0xff {
                break;
            }
        }
        match response {
            0 => {}
            0xff => return Err(bus.fail(ReadError::Timeout)),
            refused => return Err(bus.fail(ReadError::Rejected(refused))),
        }

        let start = cycles();
        let mut chunk = [0xff; ACCESS_CHUNK];
        let found = loop {
            bus.receive(Some(&mut chunk), ACCESS_CHUNK, &mut self.delay)
                .await?;
            if let Some(at) = chunk.iter().position(|word| *word != 0xff) {
                break &chunk[at..];
            }
            if cycles().wrapping_sub(start) >= ACCESS_CYCLES {
                return Err(bus.fail(ReadError::Timeout));
            }
        };
        let [DATA_TOKEN, first @ ..] = found else {
            return Err(bus.fail(ReadError::Rejected(found[0])));
        };
        let (head, rest) = block.split_at_mut(first.len());
        head.copy_from_slice(first);
        let len = rest.len();
        bus.receive(Some(rest), len, &mut self.delay).await?;
        let crc = u16::from_be_bytes([bus.byte(0xff)?, bus.byte(0xff)?]);
        bus.finish()?;
        Ok(crc)
    }
}

impl<M: RawMutex, D> ErrorType for SdSpi<'_, M, D> {
    type Error = Error;
}

impl<M: RawMutex, D: DelayNs> SpiDevice<u8> for SdSpi<'_, M, D> {
    async fn transaction(&mut self, operations: &mut [Operation<'_, u8>]) -> Result<(), Error> {
        let mut lcd = self.lcd.lock().await;
        let mut bus = Session::open(&mut lcd, self.clock, &mut self.delay).await?;
        bus.select();
        for operation in operations {
            match operation {
                Operation::Read(words) => {
                    let len = words.len();
                    bus.receive(Some(words), len, &mut self.delay).await?;
                }
                Operation::Write(words) => bus.send(words, &mut self.delay).await?,
                // DMA either sends or receives. It can replace a transfer that
                // sends only idle bytes.
                Operation::TransferInPlace(words) if words.iter().all(|word| *word == 0xff) => {
                    let len = words.len();
                    bus.receive(Some(words), len, &mut self.delay).await?;
                }
                Operation::TransferInPlace(words) => {
                    for word in words.iter_mut() {
                        *word = bus.byte(*word)?;
                    }
                }
                Operation::Transfer(read, write) => {
                    for i in 0..read.len().max(write.len()) {
                        let word = bus.byte(write.get(i).copied().unwrap_or(0xff))?;
                        if let Some(slot) = read.get_mut(i) {
                            *slot = word;
                        }
                    }
                }
                Operation::DelayNs(ns) => self.delay.delay_ns(*ns).await,
            }
        }
        bus.finish()
    }
}

/// Put a card that has just been powered into SPI mode. Until then it reads
/// its DI line whatever its chip select says, and takes the panel's
/// traffic for commands. Some cards then refuse to start until power is cut.
///
/// The card may also still be programming a block from before a reset of the
/// FM-1. Resetting it then could damage its contents, so this waits for it, and
/// leaves a card that stays busy to [`SdSpi::wake`].
pub(super) fn select_spi_mode(mut spi: Spi1) -> Spi1 {
    const RESET: [u8; 6] = [0x40, 0, 0, 0, 0, 0x95]; // CMD0
    const IDLE: u8 = 0x01;

    // An error here leaves SPI1 marked as failed. The panel's first
    // command reports it.
    let _ = (|| {
        let mut bus = Session::borrow(&mut spi, Clock::IDENTIFY)?;
        for _ in 0..10 {
            bus.byte(0xff)?;
        }
        bus.select();
        let start = cycles();
        while bus.byte(0xff)? != 0xff {
            if cycles().wrapping_sub(start) >= BUSY_CYCLES {
                return Err(Error::Busy);
            }
        }
        for _ in 0..4 {
            for byte in RESET {
                bus.byte(byte)?;
            }
            for _ in 0..10 {
                if bus.byte(0xff)? == IDLE {
                    return bus.finish();
                }
            }
        }
        bus.finish()
    })();
    spi
}

/// SPI1 between two LCD transfers. Opens with the card deselected. Dropping
/// it returns the bus to the panel, also when a transaction is cancelled.
struct Session<'a> {
    spi: &'a mut Spi1,
}

impl<'a> Session<'a> {
    async fn open(
        lcd: &'a mut Display,
        clock: Clock,
        delay: &mut impl DelayNs,
    ) -> Result<Self, Error> {
        lcd.spi.check_panel()?;
        lcd.spi.install_interrupt();
        lcd.spi.wait_for_dma(delay).await;
        lcd.flush()?;
        Self::borrow(&mut lcd.spi, clock)
    }

    fn borrow(spi: &'a mut Spi1, clock: Clock) -> Result<Self, Error> {
        let divider = NonZeroU8::new(clock.0).ok_or(super::Error::InvalidRegion)?;
        // Deselecting the card selects the panel, with D/C pulled high. After
        // a NOP the panel ignores the data clocked past it in that state.
        spi.command(0x00)?;
        let Ok(()) = spi.cs.set_low();
        spi.card_pins = Some(CardPins::lend(&mut spi.dc));
        with_interrupts_masked(|| spi.port.set_full_duplex(true));
        spi.port.set_clock_divisor(divider);
        Ok(Self { spi })
    }

    fn select(&mut self) {
        let Ok(()) = self.spi.cs.set_high();
    }

    fn byte(&mut self, out: u8) -> Result<u8, Error> {
        self.spi.check_idle()?;
        with_interrupts_masked(|| self.spi.port.prepare(false));
        self.spi.port.send_byte(out);
        csync();
        self.spi.wait_done(cycles())?;
        Ok(self.spi.port.received_byte())
    }

    fn start_rx(&mut self, count: usize) -> Result<(), Error> {
        if count > MAX_DMA || !count.is_multiple_of(4) {
            return Err(super::Error::InvalidRegion.into());
        }
        let len = self.spi.dma_count(count)?;
        let bytes = (&raw mut DMA_BUFFER).cast::<u8>();
        self.spi.transfer = Transfer::Pending(cycles(), super::Region::Whole);
        with_interrupts_masked(|| {
            self.spi.port.prepare(true);
            // SAFETY: The session owns full-duplex SPI1. The priming byte
            // completed, dma_count checked Idle and a nonempty prefix of
            // the permanent, aligned SRAM strip. The count is at most 1024
            // bytes in groups of four. Publish the strip before
            // writing ADR and CNT, with stale DONE cleared and the ISR excluded.
            // Pending blocks CPU access until retire observes fresh DONE,
            // acknowledges it and synchronizes. Fault or a forgotten session
            // leaves the strip reserved and inaccessible to the panel.
            unsafe {
                fm1_dma_publish(bytes, len.get());
                self.spi.port.start_receive_dma(bus_address(bytes), len);
            }
        });
        Ok(())
    }

    fn retire(&mut self) -> Result<(), Error> {
        if let Transfer::Pending(start, _) = self.spi.transfer {
            self.spi.wait_done(start)?;
            // The same ordering is required when cancellation discards RX.
            ssync();
        }
        self.spi.check_idle()?;
        Ok(())
    }

    /// Clock in `len` bytes with the card's input idle. Keep them if asked.
    ///
    /// While DMA receives, SPI1 repeats the last byte the CPU sent. Measured on
    /// an FM-1 by reading the panel's memory back. After a command that is its
    /// CRC, and a card takes the repetition for further commands. Each DMA
    /// run therefore follows an idle byte sent by the CPU.
    async fn receive(
        &mut self,
        mut words: Option<&mut [u8]>,
        len: usize,
        delay: &mut impl DelayNs,
    ) -> Result<(), Error> {
        let mut at = 0_usize;
        while at < len {
            let word = self.byte(0xff)?;
            if let Some(words) = &mut words {
                words[at] = word;
            }
            at = at.saturating_add(1);
            let left = len.saturating_sub(at);
            if left >= MIN_DMA {
                let count = dma_len(left);
                self.start_rx(count)?;
                self.spi.wait_for_dma(delay).await;
                self.retire()?;
                let end = at.saturating_add(count);
                if let Some(words) = &mut words {
                    words[at..end].copy_from_slice(&self.spi.staging()?[..count]);
                }
                at = end;
            }
        }
        Ok(())
    }

    async fn send(&mut self, mut words: &[u8], delay: &mut impl DelayNs) -> Result<(), Error> {
        while words.len() >= MIN_DMA {
            let (chunk, rest) = words.split_at(dma_len(words.len()));
            self.spi.staging()?[..chunk.len()].copy_from_slice(chunk);
            let count = self.spi.dma_count(chunk.len())?;
            with_interrupts_masked(|| self.spi.port.prepare(true));
            self.spi.submit_tx(count, super::Region::Whole);
            self.spi.wait_for_dma(delay).await;
            self.retire()?;
            words = rest;
        }
        for word in words {
            self.byte(*word)?;
        }
        Ok(())
    }

    /// A busy card holds its output low.
    async fn wait_ready(&mut self, delay: &mut impl DelayNs) -> Result<(), Error> {
        let start = cycles();
        while self.byte(0xff)? != 0xff {
            if cycles().wrapping_sub(start) >= BUSY_CYCLES {
                return Err(self.fail(Error::Busy));
            }
            delay.delay_ms(1).await;
        }
        Ok(())
    }

    // Drop cannot report a failed release. A stuck controller prevents
    // recovery of both devices, so report it ahead of the card's error.
    fn fail<E: From<Error>>(&mut self, reason: E) -> E {
        match self.finish() {
            Ok(()) => reason,
            Err(error) => error.into(),
        }
    }

    // Completion includes the clocks that release PC8. On either timeout
    // keep PC8 as an input and leave the SPI1 claim with the failed session.
    fn finish(&mut self) -> Result<(), Error> {
        let result = self.retire();
        let Ok(()) = self.spi.cs.set_low();
        result?;
        self.byte(0xff)?;
        with_interrupts_masked(|| self.spi.port.set_full_duplex(false));
        self.spi.port.set_divider(self.spi.clock);
        if let Some(pins) = self.spi.card_pins.take() {
            pins.restore(&mut self.spi.dc);
        }
        let Ok(()) = self.spi.cs.set_high();
        Ok(())
    }
}

/// Whole words for DMA. The bytes left over move one at a time.
fn dma_len(len: usize) -> usize {
    len.min(MAX_DMA) & !3
}

impl Drop for Session<'_> {
    fn drop(&mut self) {
        // Explicit success already released the pins. Errors and cancellation
        // take this path, including a pending DMA or a failed byte transfer.
        if self.spi.card_pins.is_some() {
            let _ = self.finish();
        }
    }
}

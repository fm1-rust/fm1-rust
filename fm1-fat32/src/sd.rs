//! A microSD card on the [m-card adapter](fm1::display::sd).
//!
//! [`open`] starts the card and picks its clock. Pass the returned [`Card`] to
//! [`Volume::mount`](crate::Volume::mount). Draw through the same mutex
//! between reads. Each read holds it for one transaction.

use embassy_sync::{blocking_mutex::raw::RawMutex, mutex::Mutex};
use embedded_hal_async::{
    delay::DelayNs,
    spi::{Operation, SpiDevice},
};
pub use fm1::display::sd::{Clock, Error as BusError};
use fm1::display::{
    Display,
    sd::{ReadError, SdSpi},
};
use sdmmc_async::{BLOCK_SIZE, BlockDevice, SpiError, SpiSdCard, crc7, crc16};

/// A card that did not start, or a read that failed after its retries.
pub type Error = SpiError<BusError>;

/// Sectors of the file allocation table in a sweep.
const TABLE_SECTORS: u32 = 16;

/// How often a failed read is repeated before its clock is given up.
const RETRIES: u32 = 2;

/// A started card. Implements [`BlockDevice`].
///
/// Some sectors are harder to read than others, depending on their data. If one
/// still fails after two retries, a bad response or CRC moves the card to
/// the next slower clock for this and subsequent reads. A missing command
/// response or block instead returns a timeout without trying a slower clock.
///
/// Nothing reports an inserted or removed card. After an error or a cancelled
/// read, drop the card together with its volume and call [`open`] again.
#[derive(Debug)]
pub struct Card<'a, M: RawMutex, D: DelayNs>(Started<SdSpi<'a, M, D>>);

impl<M: RawMutex, D: DelayNs> Card<'_, M, D> {
    /// The clock the card reads at.
    #[must_use]
    pub const fn clock(&self) -> Clock {
        self.0.clock()
    }

    /// The card's size in 512-byte blocks.
    #[must_use]
    pub const fn blocks(&self) -> u32 {
        self.0.blocks
    }
}

impl<M: RawMutex, D: DelayNs> BlockDevice for Card<'_, M, D> {
    type Error = Error;

    async fn read_block(&mut self, block: u32, buffer: &mut [u8; BLOCK_SIZE]) -> Result<(), Error> {
        self.0.read(block, buffer).await
    }

    async fn num_blocks(&mut self) -> Result<u32, Error> {
        Ok(self.blocks())
    }
}

/// Start the card and find the fastest clock it reads at without an error.
///
/// The card checks the CRC of every command and the driver that of every block,
/// so a clock that is too fast shows up as an error. Each clock in
/// [`Clock::DATA`] is tried on the partition table, the first partition's boot
/// sector, and the start of its file allocation table.
///
/// # Errors
/// Returns [`SpiError::Timeout`] if no card answers, [`SpiError::UnsupportedCard`]
/// if it refuses to check CRCs, [`SpiError::BadCrc`] if none of the clocks reads
/// correctly, and the driver's error if the card does
/// not start.
pub async fn open<M: RawMutex, D: DelayNs + Clone>(
    lcd: &Mutex<M, Display>,
    delay: D,
) -> Result<Card<'_, M, D>, Error> {
    let bus = SdSpi::new(lcd, delay.clone());
    start(bus, delay).await.map(Card)
}

/// What a card needs besides the transactions that start it.
trait CardBus: SpiDevice<u8, Error = BusError> {
    /// Let the card finish what it is doing. Keeps it started and the clock set.
    async fn wake(&mut self) -> Result<(), BusError>;
    fn set_clock(&mut self, clock: Clock);
    /// Returns the CRC that came with the block.
    async fn read_block(
        &mut self,
        command: &[u8; 6],
        block: &mut [u8; BLOCK_SIZE],
    ) -> Result<u16, ReadError>;
}

impl<M: RawMutex, D: DelayNs> CardBus for SdSpi<'_, M, D> {
    async fn wake(&mut self) -> Result<(), BusError> {
        SdSpi::wake(self).await
    }

    fn set_clock(&mut self, clock: Clock) {
        SdSpi::set_clock(self, clock);
    }

    async fn read_block(
        &mut self,
        command: &[u8; 6],
        block: &mut [u8; BLOCK_SIZE],
    ) -> Result<u16, ReadError> {
        SdSpi::read_block(self, command, block).await
    }
}

/// `SpiSdCard` starts the card but does not read its blocks. When one takes longer
/// than the last, it deselects the card to wait, and the card can then drop the
/// start of the block.
#[derive(Debug)]
struct Started<S> {
    bus: S,
    blocks: u32,
    /// Whether the card counts in blocks and not in bytes.
    high_capacity: bool,
    /// The index of the current clock in [`Clock::DATA`].
    step: usize,
}

impl<S: CardBus> Started<S> {
    const fn clock(&self) -> Clock {
        Clock::DATA[self.step]
    }

    async fn read(&mut self, block: u32, buffer: &mut [u8; BLOCK_SIZE]) -> Result<(), Error> {
        // The volume retains the previous sector key until success. Keep
        // its bytes intact on cancellation, release failure, or bad CRC.
        let mut staged = [0; BLOCK_SIZE];
        let mut retries = RETRIES;
        loop {
            let error = match self.read_once(block, &mut staged).await {
                Ok(()) => {
                    *buffer = staged;
                    return Ok(());
                }
                Err(error @ (SpiError::Spi(_) | SpiError::OutOfRange)) => return Err(error),
                Err(error) => error,
            };
            // The card can still be sending the block. It would answer the next
            // command from the middle of it.
            self.bus.wake().await.map_err(SpiError::Spi)?;
            if let Some(left) = retries.checked_sub(1) {
                retries = left;
                continue;
            }
            // A removed card does not answer at all, at any clock.
            let slower = self.step.saturating_add(1);
            match Clock::DATA.get(slower) {
                Some(clock) if !matches!(error, SpiError::Timeout) => {
                    self.step = slower;
                    self.bus.set_clock(*clock);
                    retries = RETRIES;
                }
                _ => return Err(error),
            }
        }
    }

    async fn read_once(&mut self, block: u32, buffer: &mut [u8; BLOCK_SIZE]) -> Result<(), Error> {
        const READ_SINGLE_BLOCK: u8 = 0x40 | 17;

        if block >= self.blocks {
            return Err(SpiError::OutOfRange);
        }
        let address = if self.high_capacity {
            block
        } else {
            block.checked_mul(512).ok_or(SpiError::OutOfRange)?
        };
        let [a, b, c, d] = address.to_be_bytes();
        let mut command = [READ_SINGLE_BLOCK, a, b, c, d, 0];
        command[5] = crc7(&command[..5]);
        match self.bus.read_block(&command, buffer).await {
            Ok(crc) if crc == crc16(buffer) => Ok(()),
            Ok(_) => Err(SpiError::BadCrc),
            Err(ReadError::Bus(error)) => Err(SpiError::Spi(error)),
            Err(ReadError::Timeout) => Err(SpiError::Timeout),
            Err(ReadError::Rejected(response)) => Err(SpiError::BadResponse(response)),
        }
    }

    /// Have the card check commands from here on. `SpiSdCard` asks for it too, but
    /// goes on without if the card refuses. At a clock that is too fast, a wrong
    /// address would then read another sector, which passes its own CRC.
    async fn require_crc(&mut self) -> Result<(), Error> {
        const CRC_ON: [u8; 6] = [0x40 | 59, 0, 0, 0, 1, 0x83];

        let mut answer = [0xff; 9];
        self.bus
            .transaction(&mut [
                Operation::Write(&CRC_ON),
                Operation::TransferInPlace(&mut answer),
            ])
            .await
            .map_err(SpiError::Spi)?;
        match answer.into_iter().find(|byte| *byte != 0xff) {
            Some(0) => Ok(()),
            Some(_) => Err(SpiError::UnsupportedCard),
            None => Err(SpiError::Timeout),
        }
    }

    /// Read the sectors most likely to hold data, each once. Blank ones prove
    /// little, as zeros pass their CRC however they are sampled.
    async fn sweep(&mut self) -> Result<(), Error> {
        let mut block = [0; BLOCK_SIZE];
        self.read_once(0, &mut block).await?;
        let partition = first_partition(&block)
            .filter(|start| *start < self.blocks)
            .unwrap_or(0);
        self.read_once(partition, &mut block).await?;
        let reserved = u32::from(u16::from_le_bytes([block[14], block[15]]));
        let table = partition.saturating_add(reserved);
        for sector in (table..self.blocks).take(TABLE_SECTORS as usize) {
            self.read_once(sector, &mut block).await?;
        }
        Ok(())
    }
}

async fn start<S: CardBus>(mut bus: S, delay: impl DelayNs + Clone) -> Result<Started<S>, Error> {
    for (step, clock) in Clock::DATA.into_iter().enumerate() {
        // A clock that failed may have left the card in a transfer it
        // misunderstood. Start from the beginning for the next one.
        bus.set_clock(Clock::IDENTIFY);
        bus.wake().await.map_err(SpiError::Spi)?;
        let card = SpiSdCard::new(bus, delay.clone()).await?;
        let mut card = Started {
            blocks: card.blocks(),
            high_capacity: card.is_high_capacity(),
            bus: card.into_spi(),
            step,
        };
        card.require_crc().await?;
        card.bus.set_clock(clock);
        match card.sweep().await {
            Ok(()) => return Ok(card),
            Err(error @ SpiError::Spi(_)) => return Err(error),
            Err(_) => bus = card.bus,
        }
    }
    Err(SpiError::BadCrc)
}

/// The start of the first entry in a partition table.
fn first_partition(block: &[u8; BLOCK_SIZE]) -> Option<u32> {
    let entry = &block[446..462];
    (block[510..] == [0x55, 0xaa] && entry[4] != 0)
        .then(|| u32::from_le_bytes([entry[8], entry[9], entry[10], entry[11]]))
}

#[cfg(test)]
mod tests;

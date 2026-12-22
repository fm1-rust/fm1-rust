//! Clock selection against a card that fails above a given clock.
extern crate alloc;

use super::*;
use crate::Volume;
use alloc::{vec, vec::Vec};
use core::{
    pin::pin,
    task::{Context, Poll, Waker},
};
use embedded_hal_async::spi::{ErrorType, Operation};
use sdmmc_async::testing::{FileSpec, fat32_image};

/// The fake bus stays at its error until the test ends.
const STALLED: BusError = BusError::Busy;

#[derive(Clone, Copy)]
struct NoDelay;
impl DelayNs for NoDelay {
    async fn delay_ns(&mut self, _: u32) {}
}

struct FakeCard {
    image: Vec<u8>,
    clock: Clock,
    wakes: usize,
    reads: Vec<(u32, u8)>,
    /// Dividers below this return wrong data.
    slowest_bad: u8,
    /// Dividers below this fail on every other attempt.
    marginal: u8,
    /// A sector, and the divider it needs.
    hard: Option<(u32, u8)>,
    /// Sends an old block over every answer until woken.
    sending: bool,
    byte_addressed: bool,
    /// What CMD59 answers.
    crc_response: u8,
    present: bool,
    stalled: bool,
}

const FILE: &[u8] = &[0x5a; 3 * BLOCK_SIZE];

impl FakeCard {
    fn new() -> Self {
        Self {
            image: fat32_image(
                true,
                &[FileSpec {
                    name: "KICK.WAV",
                    short: "KICK    WAV",
                    long: false,
                    data: FILE,
                }],
            ),
            clock: Clock::DATA[0],
            wakes: 0,
            reads: Vec::new(),
            slowest_bad: 0,
            marginal: 0,
            hard: None,
            sending: false,
            byte_addressed: false,
            crc_response: 0,
            present: true,
            stalled: false,
        }
    }

    fn blocks(&self) -> usize {
        (self.image.len() / BLOCK_SIZE).next_multiple_of(1024)
    }

    fn csd(&self) -> [u8; 16] {
        let size = u32::try_from(self.blocks() / 1024)
            .expect("small image")
            .saturating_sub(1);
        let mut csd = [0; 16];
        if self.byte_addressed {
            // Version 1: units of 2^(7 + 2) sectors of 2^9 bytes.
            let size = (self.blocks() / 512).saturating_sub(1);
            csd[5] = 9;
            csd[6] = u8::try_from(size >> 10).expect("C_SIZE");
            csd[7] = (size >> 2).to_le_bytes()[0];
            csd[8] = (size << 6).to_le_bytes()[0];
            csd[9] = 3;
            csd[10] = 0x80;
            return csd;
        }
        csd[0] = 0x40;
        csd[6..10].copy_from_slice(&size.to_be_bytes());
        csd
    }

    /// R1, and what follows it.
    fn answer(&self, command: u8) -> Vec<u8> {
        assert_eq!(self.clock, Clock::IDENTIFY, "CMD{command} too fast");
        match command {
            0 | 55 => vec![0xff, 0x01],
            8 => vec![0xff, 0x01, 0, 0, 0x01, 0xaa],
            16 | 41 => vec![0xff, 0x00],
            59 => vec![0xff, self.crc_response],
            58 if self.byte_addressed => vec![0xff, 0x00, 0x80, 0xff, 0x80, 0],
            58 => vec![0xff, 0x00, 0xc0, 0xff, 0x80, 0],
            9 => {
                let mut answer = vec![0xff, 0x00, 0xff, 0xfe];
                answer.extend_from_slice(&self.csd());
                answer.extend_from_slice(&crc16(&self.csd()).to_be_bytes());
                answer
            }
            _ => unreachable!("CMD{command}"),
        }
    }
}

impl ErrorType for FakeCard {
    type Error = BusError;
}

impl SpiDevice<u8> for FakeCard {
    async fn transaction(&mut self, operations: &mut [Operation<'_, u8>]) -> Result<(), BusError> {
        if self.stalled {
            return Err(STALLED);
        }
        if let [Operation::Write(frame), Operation::TransferInPlace(words)] = operations
            && self.present
        {
            assert_eq!(frame[5], crc7(&frame[..5]));
            let answer = self.answer(frame[0] & 0x3f);
            words[..answer.len()].copy_from_slice(&answer);
        }
        Ok(())
    }
}

impl CardBus for FakeCard {
    async fn wake(&mut self) -> Result<(), BusError> {
        self.sending = false;
        self.wakes = self.wakes.saturating_add(1);
        Ok(())
    }

    fn set_clock(&mut self, clock: Clock) {
        self.clock = clock;
    }

    async fn read_block(
        &mut self,
        command: &[u8; 6],
        block: &mut [u8; BLOCK_SIZE],
    ) -> Result<u16, ReadError> {
        assert_eq!((command[0], command[5]), (0x51, crc7(&command[..5])));
        if self.stalled {
            return Err(ReadError::Bus(STALLED));
        }
        if !self.present {
            return Err(ReadError::Timeout);
        }
        if self.sending {
            return Err(ReadError::Rejected(0x96));
        }
        let mut sector = u32::from_be_bytes(command[1..5].try_into().expect("four bytes"));
        if self.byte_addressed {
            assert!(sector.is_multiple_of(512));
            sector /= 512;
        }
        let divider = self.clock.divider();
        let repeat = self.reads.last() == Some(&(sector, divider));
        self.reads.push((sector, divider));
        block.fill(0);
        if let Some(stored) = self.image.chunks(BLOCK_SIZE).nth(sector as usize) {
            block.copy_from_slice(stored);
        }
        let crc = crc16(block);
        let hard = self
            .hard
            .is_some_and(|(hard, needs)| hard == sector && divider < needs);
        if divider < self.slowest_bad || hard || (divider < self.marginal && !repeat) {
            block[7] ^= 0x10;
        }
        Ok(crc)
    }
}

fn ready<T>(future: impl Future<Output = T>) -> T {
    let Poll::Ready(value) = pin!(future).poll(&mut Context::from_waker(Waker::noop())) else {
        unreachable!("the fake card never waits");
    };
    value
}

fn started(card: FakeCard) -> Started<FakeCard> {
    let Ok(started) = ready(start(card, NoDelay)) else {
        unreachable!("the card starts");
    };
    started
}

fn failure(card: FakeCard) -> Option<Error> {
    ready(start(card, NoDelay)).err()
}

impl BlockDevice for Started<FakeCard> {
    type Error = Error;

    async fn read_block(
        &mut self,
        block: u32,
        buffer: &mut [u8; BLOCK_SIZE],
    ) -> Result<(), Self::Error> {
        self.read(block, buffer).await
    }

    async fn num_blocks(&mut self) -> Result<u32, Self::Error> {
        Ok(self.blocks)
    }
}

#[test]
fn the_fastest_reliable_clock_wins_and_files_read_at_it() {
    let mut card = FakeCard::new();
    card.slowest_bad = 5;
    let card = started(card);
    assert_eq!(card.clock().divider(), 5);
    // The card starts from scratch for each clock.
    assert_eq!(card.bus.wakes, 3);

    let mut volume = ready(Volume::mount(card)).expect("mount");
    let mut file = ready(volume.open_file("/KICK.WAV")).expect("open");
    let mut data = vec![0; FILE.len()];
    let read = ready(volume.read_file(&mut file, &mut data)).expect("read");
    assert_eq!((read, data.as_slice()), (FILE.len(), FILE));
}

#[test]
fn the_search_covers_the_partition_and_its_allocation_table() {
    let card = started(FakeCard::new());
    let partition = first_partition(card.bus.image[..BLOCK_SIZE].try_into().expect("one sector"))
        .expect("partition table");
    assert!(partition > 0);
    let reads = &card.bus.reads;
    assert_eq!(reads[..2], [(0, 3), (partition, 3)]);
    assert_eq!(reads.len(), 18);
    assert!(reads[2..].windows(2).all(|pair| pair[1].0 == pair[0].0 + 1));
}

#[test]
fn a_clock_that_needs_retries_is_rejected() {
    let mut card = FakeCard::new();
    card.marginal = 6;
    assert_eq!(started(card).clock().divider(), 6);
}

#[test]
fn an_older_card_is_addressed_in_bytes() {
    let mut card = FakeCard::new();
    card.byte_addressed = true;
    let blocks = card.blocks();
    let mut card = started(card);
    assert_eq!(card.blocks as usize, blocks);
    let mut block = [0; BLOCK_SIZE];
    ready(card.read(77, &mut block)).expect("read");
    assert_eq!(card.bus.reads.last(), Some(&(77, 3)));

    // A card that claims more than byte addresses can reach.
    card.blocks = u32::MAX;
    let read = ready(card.read(1 << 23, &mut block));
    assert_eq!(read, Err(SpiError::OutOfRange));
}

#[test]
fn a_hard_sector_lowers_the_clock_for_good() {
    const SECTOR: u32 = 900;
    let mut card = FakeCard::new();
    card.hard = Some((SECTOR, 7));
    let mut card = started(card);
    assert_eq!(card.clock().divider(), 3);
    let mut block = [1; BLOCK_SIZE];
    ready(card.read(SECTOR, &mut block)).expect("read at a slower clock");
    assert_eq!(block, [0; BLOCK_SIZE]);
    ready(card.read(1, &mut block)).expect("other sectors");
    assert_eq!(card.clock().divider(), 7);
    assert_eq!(card.bus.reads.last(), Some(&(1, 7)));
}

#[test]
fn a_card_caught_in_mid_block_is_left_to_finish() {
    let mut card = started(FakeCard::new());
    card.bus.sending = true;
    let mut block = [1; BLOCK_SIZE];
    ready(card.read(900, &mut block)).expect("read after recovery");
    assert_eq!(block, [0; BLOCK_SIZE]);
    assert_eq!(card.clock(), Clock::DATA[0]);
    assert_eq!(card.bus.wakes, 2);
}

#[test]
fn failures_reach_the_caller() {
    let mut empty = FakeCard::new();
    empty.present = false;
    assert_eq!(failure(empty), Some(SpiError::Timeout));

    let mut unreadable = FakeCard::new();
    unreadable.slowest_bad = u8::MAX;
    assert_eq!(failure(unreadable), Some(SpiError::BadCrc));

    // A wrong address would pass unnoticed at a clock that is too fast.
    let mut careless = FakeCard::new();
    careless.crc_response = 0x04;
    assert_eq!(failure(careless), Some(SpiError::UnsupportedCard));

    let mut stalled = FakeCard::new();
    stalled.stalled = true;
    assert_eq!(failure(stalled), Some(SpiError::Spi(STALLED)));

    let mut pulled = started(FakeCard::new());
    pulled.bus.present = false;
    let mut block = [0; BLOCK_SIZE];
    assert_eq!(ready(pulled.read(5, &mut block)), Err(SpiError::Timeout));
    assert_eq!(pulled.clock(), Clock::DATA[0]);

    let mut small = started(FakeCard::new());
    let end = small.blocks;
    assert_eq!(
        ready(small.read(end, &mut block)),
        Err(SpiError::OutOfRange)
    );
}

#[test]
fn failed_sector_cannot_replace_data_under_the_previous_cache_key() {
    let mut card = started(FakeCard::new());
    let first = card
        .bus
        .image
        .as_chunks::<BLOCK_SIZE>()
        .0
        .iter()
        .position(|sector| sector.as_slice() == &FILE[..BLOCK_SIZE])
        .expect("sector A");
    let second = first + 1;
    card.bus.image[second * BLOCK_SIZE..][..BLOCK_SIZE].fill(0xa5);
    card.bus.hard = Some((u32::try_from(second).expect("sector B"), u8::MAX));
    let mut volume = ready(Volume::mount(card)).expect("mount");
    let mut a = ready(volume.open_file("/KICK.WAV")).expect("open A");
    let mut b = ready(volume.open_file("/KICK.WAV")).expect("open B");
    ready(volume.seek(&mut b, 512)).expect("seek to B");
    let mut byte = [0];
    assert_eq!(
        ready(volume.read_file(&mut a, &mut byte)).expect("read A"),
        1
    );
    assert_eq!(byte, [0x5a]);
    let failed = ready(volume.read_file(&mut b, &mut byte));
    assert!(
        matches!(failed, Err(crate::Error::Device(SpiError::BadCrc))),
        "{failed:?}"
    );
    // Deliberately exercise reuse despite Card's advice to discard on error.
    assert_eq!(
        ready(volume.read_file(&mut a, &mut byte)).expect("read A again"),
        1
    );
    assert_eq!(byte, [0x5a]);
}

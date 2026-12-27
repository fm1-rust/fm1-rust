//! Independently replaceable byte records on the FM-1's SPI NOR.
//! Link `fm1-storage.x` alongside the application script. Each slot owns two
//! copies of one or more 4 KiB sectors. Reads validate both copies and saves
//! commit to the older copy. Run these blocking operations on CPU0 with transport stopped.
//! With a live CPU1, each raw transfer can wait up to 5 ms with CPU0
//! interrupts masked. Even a probe or read can miss a 2.90 ms audio refill
//! deadline and return [`Error::Busy`] before issuing a flash command.
//! For incremental writes to pre-erased space, see [`Store::journal`].
//! The application must qualify its own scheduling window on hardware.
//!
//! Choose a stable four-byte application identifier. Version and validate
//! the application's byte encoding separately from this storage format.
use crate::{Board, Token, checksum::RECORD};
use core::sync::atomic::{AtomicBool, Ordering};
use crc::{Digest, NoTable};

mod chip;
mod journal;
#[cfg(all(fm1, feature = "firmware-update"))]
pub(crate) use chip::Staging;
pub use journal::{Journal, Progress, Save};
#[cfg(any(fm1, test, kani))]
mod partition;
#[cfg(test)]
mod tests;

const PAGE: usize = 256;
const SECTOR: usize = 4096;

/// Physical sectors reserved for the bootloader's update image and record.
#[cfg(all(any(fm1, test, kani), feature = "firmware-update"))]
pub(crate) const STAGING: core::ops::Range<u32> = 0xe0000..0xe5000;

/// Number of independent records with the default linker layout.
pub const SLOT_COUNT: u8 = 2;
/// Largest record with the default one-sector copy. Two pages hold metadata.
pub const MAX_LEN: usize = SECTOR - 2 * PAGE;

/// A storage operation failed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    /// CPU1 did not reach a checkpoint in time, or the flash controller was busy.
    Busy,
    /// The platform, flash part, or XIP mapping is unsupported.
    Unsupported,
    /// The device rejected an operation or its bytes failed readback.
    Io,
    /// The slot index or payload length is outside the reservation.
    OutOfRange,
    /// The destination needs at least this many bytes. It has not been modified.
    BufferTooSmall(usize),
    /// A nonblank sector has an unrecognized owner or storage format.
    Occupied,
    /// An owned slot contains data but has no intact committed copy.
    Corrupt,
}

/// CPU0's exclusive storage peripheral, acquired with the board.
#[derive(Debug)]
pub struct StoragePort(Token);

static CLAIMED: AtomicBool = AtomicBool::new(false);

/// Let CPU0 use flash while this worker is between jobs.
///
/// Call in CPU1's idle/dispatch loop, after publishing a completed job and
/// before taking the next. Also poll while waiting for CPU0 to finish setup
/// if it needs to open storage then. On CPU0 or a host this does nothing.
/// On CPU1 it may block with interrupts masked until one raw flash transfer
/// completes. A sector erase can exceed an audio deadline.
#[inline(always)] // Keep the worker's return address in the native checkpoint's link register.
pub fn cpu1_checkpoint() {
    chip::cpu1_checkpoint();
}

impl Board {
    /// Acquire the idle SPI NOR port before moving board fields into tasks.
    /// Returns `None` while another handle owns it. Acquisition performs no I/O.
    #[must_use]
    pub fn take_storage(&self) -> Option<StoragePort> {
        (!CLAIMED.swap(true, Ordering::Acquire)).then(|| StoragePort(Token::new()))
    }
}

impl Drop for StoragePort {
    fn drop(&mut self) {
        CLAIMED.store(false, Ordering::Release);
    }
}

impl StoragePort {
    /// Identify the part and open this application's records. This only probes the chip.
    /// Waiting for a live CPU1 can mask CPU0 interrupts for up to 5 ms before
    /// the probe returns [`Error::Busy`] without issuing a flash command.
    ///
    /// # Safety
    /// The firmware integration must reserve the entire partition defined by
    /// `fm1-storage.x` exclusively for this store and copy the BSP's RAM
    /// routines at startup. Initialize the BSP's shared RAM before releasing
    /// a managed CPU1. During this call and every operation on the
    /// returned store, independently configured DMA, debug agents and
    /// unmaskable handlers must neither fetch from XIP nor use SPI0 or its
    /// pins. No independent agent may start, reset or redirect CPU1 during
    /// a transfer. The normal BSP display and audio DMA buffers are in SRAM.
    /// The driver masks CPU0 interrupts and requires a held/inactive peer or
    /// an acknowledgment from CPU1 inside the BSP's SRAM parking loop. A peer
    /// booted by the BSP requires this acknowledgment until its verified hold.
    /// With a custom bootstrap, the hardware must report RUN set and HOLD
    /// clear whenever the live peer could fetch from XIP during the operation.
    /// No condition extends past a completed call if the store is never
    /// used again. Dropping or forgetting the handle performs no I/O.
    ///
    /// # Errors
    /// Returns a controller or chip error if the bus cannot be used.
    pub unsafe fn open(&mut self, owner: [u8; 4]) -> Result<Store<'_>, Error> {
        // SAFETY: the caller supplies the system-wide exclusion and layout
        // contract for this probe and all subsequent uses of the borrowed store.
        let layout = unsafe { self.probe()? };
        Ok(Store {
            flash: self,
            owner,
            layout,
        })
    }
}

trait Nor: core::fmt::Debug {
    fn read(&mut self, offset: usize, out: &mut [u8]) -> Result<(), Error>;
    fn program(&mut self, offset: usize, bytes: &[u8]) -> Result<(), Error>;
    fn erase(&mut self, offset: usize) -> Result<(), Error>;

    // Busy must mean no command was issued. The board overrides these
    // methods to shorten only the wait for a CPU1 checkpoint.
    fn try_read(&mut self, offset: usize, out: &mut [u8]) -> Result<(), Error> {
        self.read(offset, out)
    }
    fn try_program(&mut self, offset: usize, bytes: &[u8]) -> Result<(), Error> {
        self.program(offset, bytes)
    }
}

#[derive(Clone, Copy, Debug)]
struct Layout {
    slots: u8,
    copy_sectors: u8,
}

impl Layout {
    fn copy_bytes(self) -> usize {
        usize::from(self.copy_sectors) * SECTOR
    }
}

/// A borrowed application store. Calls finish synchronously and retain no data buffers.
#[derive(Debug)]
pub struct Store<'a> {
    flash: &'a mut dyn Nor,
    owner: [u8; 4],
    layout: Layout,
}

#[cfg_attr(kani, derive(kani::Arbitrary))]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Record {
    generation: u32,
    len: usize,
    payload_crc: u32,
}

#[cfg_attr(kani, derive(kani::Arbitrary))]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Bank {
    Blank,
    Occupied,
    Incomplete,
    Valid(Record),
}

// A bad read can hide a commit or temporarily complete a torn one. On
// stable media with at most one faulty inspection, two matching results
// include at least one accurate observation. Never erase on a split vote.
fn confirm(
    first: Bank,
    second: Bank,
    retry: impl FnOnce() -> Result<Bank, Error>,
) -> Result<Bank, Error> {
    if first == second {
        return Ok(first);
    }
    // Only an independently confirmed commit can resolve a disagreement.
    // A conflict about free space or ownership requires a fresh scan.
    let candidate = match (first, second) {
        (Bank::Valid(_), Bank::Valid(_)) => return Err(Error::Io),
        (Bank::Valid(_), _) => first,
        (_, Bank::Valid(_)) => second,
        _ => return Err(Error::Io),
    };
    if retry()? == candidate {
        Ok(candidate)
    } else {
        Err(Error::Io)
    }
}

#[cfg(kani)]
#[kani::proof]
fn one_bad_inspection_cannot_change_the_selected_bank() {
    // Abstract one complete scan, including its header and payload reads.
    // At most one of the three observations can differ from stable NOR.
    let real: Bank = kani::any();
    let fault: Bank = kani::any();
    let bad: u8 = kani::any();
    let read = |i: u8| if i == bad { fault } else { real };
    let result = confirm(read(0), read(1), || Ok(read(2)));
    assert!(result == Ok(real) || result == Err(Error::Io));
    if matches!(real, Bank::Valid(_)) && matches!(fault, Bank::Occupied) {
        assert_eq!(result, Ok(real));
        kani::cover!(bad == 0);
    }
    kani::cover!(bad == 0 && matches!(real, Bank::Incomplete) && matches!(fault, Bank::Valid(_)));
}

fn newer(candidate: u32, current: u32) -> bool {
    (1..0x8000_0000).contains(&candidate.wrapping_sub(current))
}

fn newest(banks: [Bank; 2]) -> Option<(usize, Record)> {
    match banks {
        [Bank::Valid(a), Bank::Valid(b)] => Some(if newer(b.generation, a.generation) {
            (1, b)
        } else {
            (0, a)
        }),
        [Bank::Valid(a), _] => Some((0, a)),
        [_, Bank::Valid(b)] => Some((1, b)),
        _ => None,
    }
}

// F1S2 covers payload, ownership tag, then DONE, generation, and length.
// The checksum itself occupies the last word and is excluded.
fn record_crc(mut digest: Digest<'_, u32, NoTable>, tag: &[u8; 12], header: &[[u8; 4]; 4]) -> u32 {
    digest.update(tag);
    digest.update(header[..3].as_flattened());
    digest.finalize()
}

#[allow(
    clippy::arithmetic_side_effects,
    reason = "Validated linker geometry bounds all copy, page and sector offsets inside the 1 MiB flash."
)]
impl Store<'_> {
    /// Number of independently replaceable records in this firmware's reservation.
    #[must_use]
    pub fn slot_count(&self) -> u8 {
        self.layout.slots
    }

    /// Largest payload in bytes that one slot can store atomically.
    #[must_use]
    pub fn max_len(&self) -> usize {
        self.layout.copy_bytes() - 2 * PAGE
    }

    fn pair(&self, slot: u8) -> Result<([usize; 2], [u8; 12]), Error> {
        if slot >= self.slot_count() {
            return Err(Error::OutOfRange);
        }
        let copy = self.layout.copy_bytes();
        let start = usize::from(slot) * 2 * copy;
        let mut tag = [0; 12];
        tag[..4].copy_from_slice(b"F1S2");
        tag[4..8].copy_from_slice(&self.owner);
        tag[8..12].copy_from_slice(&[slot, self.layout.slots, self.layout.copy_sectors, 0]);
        Ok(([start, start + copy], tag))
    }

    fn blank(&mut self, base: usize, len: usize) -> Result<bool, Error> {
        let mut page = [0; PAGE];
        for offset in (0..len).step_by(PAGE) {
            self.flash.read(base + offset, &mut page)?;
            if page != [0xff; PAGE] {
                return Ok(false);
            }
        }
        Ok(true)
    }

    // Blocking scans only. A live save uses the prevalidated destinations.
    fn inspect(&mut self, base: usize, tag: &[u8; 12]) -> Result<Bank, Error> {
        let first = self.inspect_once(base, tag)?;
        let second = self.inspect_once(base, tag)?;
        confirm(first, second, || self.inspect_once(base, tag))
    }

    fn inspect_once(&mut self, base: usize, tag: &[u8; 12]) -> Result<Bank, Error> {
        let mut found = [0; 12];
        self.flash.read(base, &mut found)?;
        if found != *tag {
            let blank = found == [0xff; 12] && self.blank(base, self.layout.copy_bytes())?;
            return Ok(if blank { Bank::Blank } else { Bank::Occupied });
        }

        let mut header = [[0; 4]; 4];
        self.flash.read(
            base + self.layout.copy_bytes() - PAGE,
            header.as_flattened_mut(),
        )?;
        let [magic, generation, len, expected] = header;
        let Ok(len) = usize::try_from(u32::from_le_bytes(len)) else {
            return Ok(Bank::Incomplete);
        };
        if &magic != b"DONE" || len > self.max_len() {
            return Ok(Bank::Incomplete);
        }
        let mut digest = RECORD.digest();
        let mut page = [0; PAGE];
        for offset in (0..len).step_by(PAGE) {
            let part = &mut page[..PAGE.min(len - offset)];
            self.flash.read(base + PAGE + offset, part)?;
            digest.update(part);
        }
        // Keep the payload-only checksum to validate the bytes returned by load().
        let checksum = record_crc(digest.clone(), tag, &header);
        Ok(if checksum == u32::from_le_bytes(expected) {
            Bank::Valid(Record {
                generation: u32::from_le_bytes(generation),
                len,
                payload_crc: digest.finalize(),
            })
        } else {
            Bank::Incomplete
        })
    }

    fn banks(&mut self, bases: [usize; 2], tag: &[u8; 12]) -> Result<[Bank; 2], Error> {
        Ok([self.inspect(bases[0], tag)?, self.inspect(bases[1], tag)?])
    }

    /// Restore the newest intact record. On a blank slot returns `Ok(None)`.
    /// A saved zero-length record returns `Ok(Some(0))`.
    /// Each raw read can mask CPU0 interrupts for up to 5 ms waiting for CPU1.
    /// A single load can issue several reads.
    ///
    /// # Errors
    /// Reports an occupied or corrupt slot when neither copy can be loaded.
    /// A short output buffer is untouched. On a device read error discard the output.
    pub fn load(&mut self, slot: u8, out: &mut [u8]) -> Result<Option<usize>, Error> {
        let (bases, tag) = self.pair(slot)?;
        let banks = self.banks(bases, &tag)?;
        let Some((index, record)) = newest(banks) else {
            return match banks {
                [Bank::Blank, Bank::Blank] => Ok(None),
                [Bank::Occupied, _] | [_, Bank::Occupied] => Err(Error::Occupied),
                _ => Err(Error::Corrupt),
            };
        };
        self.load_record(bases[index], record, out).map(Some)
    }

    fn load_record(&mut self, base: usize, record: Record, out: &mut [u8]) -> Result<usize, Error> {
        if out.len() < record.len {
            return Err(Error::BufferTooSmall(record.len));
        }
        for (page, part) in out[..record.len].chunks_mut(PAGE).enumerate() {
            self.flash.read(base + (1 + page) * PAGE, part)?;
        }
        // A stale page can have the same checksum as the selected
        // payload. Confirm the caller's bytes against a fresh read.
        let bytes = &out[..record.len];
        if RECORD.checksum(bytes) != record.payload_crc || !self.matches(base + PAGE, bytes)? {
            return Err(Error::Io);
        }
        Ok(record.len)
    }

    fn matches(&mut self, offset: usize, bytes: &[u8]) -> Result<bool, Error> {
        let mut readback = [0; PAGE];
        for (page, part) in bytes.chunks(PAGE).enumerate() {
            let actual = &mut readback[..part.len()];
            self.flash.read(offset + page * PAGE, actual)?;
            if actual != part {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn write_verified(&mut self, offset: usize, bytes: &[u8]) -> Result<(), Error> {
        self.flash.program(offset, bytes)?;
        if self.matches(offset, bytes)? {
            Ok(())
        } else {
            Err(Error::Io)
        }
    }

    fn erase_verified(&mut self, base: usize) -> Result<(), Error> {
        // Keep the ownership tag until the other sectors are erased. A power
        // cut in a later sector then leaves a recognizable, incomplete copy.
        for offset in (0..self.layout.copy_bytes()).step_by(SECTOR).rev() {
            self.flash.erase(base + offset)?;
            if !self.blank(base + offset, SECTOR)? {
                return Err(Error::Io);
            }
        }
        Ok(())
    }

    /// Replace one record. An identical save performs no erase or program.
    /// The previous committed copy survives interruption while its peer is written.
    ///
    /// # Errors
    /// Rejects an invalid slot, oversized record, or an unrecognized destination.
    /// On an I/O error during the final commit, load the slot to resolve the outcome.
    pub fn save(&mut self, slot: u8, bytes: &[u8]) -> Result<(), Error> {
        if bytes.len() > self.max_len() {
            return Err(Error::OutOfRange);
        }
        let len = u32::try_from(bytes.len()).map_err(|_| Error::OutOfRange)?;
        let (bases, tag) = self.pair(slot)?;
        let banks = self.banks(bases, &tag)?;
        let (next, generation) = if let Some((current, record)) = newest(banks) {
            let payload = bases[current] + PAGE;
            if bytes.len() == record.len && self.matches(payload, bytes)? {
                // A false match would acknowledge bytes that were never
                // written. Confirm equality before skipping the write.
                if !self.matches(payload, bytes)? {
                    return Err(Error::Io);
                }
                return Ok(());
            }
            (1 - current, record.generation.wrapping_add(1))
        } else {
            (0, 0)
        };
        if banks.iter().any(|bank| matches!(bank, Bank::Occupied)) {
            return Err(Error::Occupied);
        }
        let base = bases[next];
        if !matches!(banks[next], Bank::Blank) {
            self.erase_verified(base)?;
        }
        self.write_verified(base, &tag)?;
        for (page, part) in bytes.chunks(PAGE).enumerate() {
            self.write_verified(base + (1 + page) * PAGE, part)?;
        }
        let mut header = [
            *b"DONE",
            generation.to_le_bytes(),
            len.to_le_bytes(),
            [0; 4],
        ];
        let mut digest = RECORD.digest();
        digest.update(bytes);
        header[3] = record_crc(digest, &tag, &header).to_le_bytes();
        self.write_verified(
            base + self.layout.copy_bytes() - PAGE,
            header.as_flattened(),
        )
    }

    /// Explicitly erase unrecognized copies in this slot. This destroys any
    /// foreign contents there. It preserves every valid record for this owner.
    /// Use after an intentional firmware change or a torn ownership tag/erase.
    /// Both inspections must agree that a copy is foreign before erasure.
    ///
    /// # Errors
    /// Reports invalid slot indices, bus errors, or an erase that failed verification.
    pub fn reclaim(&mut self, slot: u8) -> Result<(), Error> {
        let (bases, tag) = self.pair(slot)?;
        let banks = self.banks(bases, &tag)?;
        for (base, bank) in bases.into_iter().zip(banks) {
            if matches!(bank, Bank::Occupied) {
                self.erase_verified(base)?;
            }
        }
        Ok(())
    }
}

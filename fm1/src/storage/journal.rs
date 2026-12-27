//! A ring of F1S2 copies with separate preparation and publication.
//! The exclusive borrow keeps the blank-space proof valid between calls.
use super::{Bank, Error, PAGE, RECORD, Record, Store, newer, record_crc};
use core::ops::Range;

/// One rotating record in a dedicated, contiguous set of storage slots.
///
/// Use the same owner, layout, and range on every boot. Do not mix ordinary
/// slot saves or independent histories in the range. Generation order is
/// unambiguous because at most 510 consecutive copies can coexist.
#[derive(Debug)]
pub struct Journal<'a> {
    store: Store<'a>,
    first: u8,
    copies: usize,
    latest: Option<(usize, Record)>,
    ready: usize,
    empty: Result<(), Error>,
    dirty: bool,
}

/// Outcome of one attempt to advance a save.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Progress {
    /// Ask for another window before calling [`Save::try_step`] again.
    Pending,
    /// No prepared destination. Drop the save and call [`Journal::prepare_one`]
    /// with transport stopped before starting another save.
    NeedsErase,
    /// The bytes already matched or the new commit passed readback.
    Complete,
}

/// A fixed snapshot being published. Dropping or forgetting this handle
/// does no I/O. After cancelling a partially written save, drop the journal
/// and mount it again to discover which generation survived.
#[derive(Debug)]
#[must_use]
pub struct Save<'a, 's> {
    journal: &'a mut Journal<'s>,
    bytes: &'a [u8],
    target: usize,
    base: usize,
    tag: [u8; 12],
    header: [[u8; 4]; 4],
    record: Record,
    phase: Phase,
}

#[derive(Clone, Copy, Debug)]
enum Phase {
    Compare { offset: usize, confirming: bool },
    Program(Part),
    Verify(Part),
    Finished(Result<Progress, Error>),
}

// As in Store::save, a single stale read must not acknowledge an edit.
// Only a complete second pass may finish without programming (None).
fn compared(end: usize, len: usize, confirming: bool, equal: bool) -> Result<Option<Phase>, Error> {
    match (equal, confirming) {
        (false, false) => Ok(Some(Phase::Program(Part::Tag))),
        (false, true) => Err(Error::Io),
        (true, _) if end < len => Ok(Some(Phase::Compare {
            offset: end,
            confirming,
        })),
        (true, false) => Ok(Some(Phase::Compare {
            offset: 0,
            confirming: true,
        })),
        (true, true) => Ok(None),
    }
}

#[derive(Clone, Copy, Debug)]
enum Part {
    Tag,
    Payload(usize),
    Commit,
}

impl Part {
    // Advance only on successful readback. None means that DONE itself
    // was verified, the only transition that publishes the new record.
    fn verified(self, len: usize) -> Option<Self> {
        match self {
            Self::Tag if len == 0 => Some(Self::Commit),
            Self::Tag => Some(Self::Payload(0)),
            Self::Payload(offset) => {
                let next = offset.saturating_add(PAGE);
                Some(if next < len {
                    Self::Payload(next)
                } else {
                    Self::Commit
                })
            }
            Self::Commit => None,
        }
    }
}

// A full ring reserves its latest copy until a replacement is verified.
// Offsets from the next destination increase in physical erase order.
#[allow(
    clippy::arithmetic_side_effects,
    reason = "Both indices are below copies <= 510, and copies >= 2."
)]
fn position(latest: Option<usize>, copies: usize, skip: usize) -> usize {
    let index = latest.map_or(0, |i| i + 1) + skip;
    if index < copies {
        index
    } else {
        index - copies
    }
}

// The copy about to be erased must be strictly older even across wrap.
// Absence of a selected commit cannot justify erasing a valid one.
fn predates_latest(candidate: u32, latest: Option<u32>) -> bool {
    latest.is_some_and(|generation| newer(generation, candidate))
}

impl Store<'_> {
    /// Mount one logical record across both copies of every slot in `slots`.
    /// This blocking scan verifies the committed generations and counts
    /// consecutive blank destinations. Each copy needs two consistent
    /// inspections. Run it with playback stopped.
    ///
    /// # Errors
    /// Rejects empty or out-of-range reservations and propagates read errors.
    /// A damaged or foreign copy never prevents recovery of an intact record.
    #[allow(
        clippy::arithmetic_side_effects,
        reason = "Two copies per u8 slot bound all counts to 510."
    )]
    pub fn journal(&mut self, slots: Range<u8>) -> Result<Journal<'_>, Error> {
        if slots.is_empty() || slots.end > self.slot_count() {
            return Err(Error::OutOfRange);
        }
        let mut ring = Journal {
            first: slots.start,
            copies: slots.len() * 2,
            store: Store {
                flash: self.flash,
                owner: self.owner,
                layout: self.layout,
            },
            latest: None,
            ready: 0,
            empty: Ok(()),
            dirty: false,
        };
        // One bit per copy avoids a second blocking scan after finding
        // the newest generation, including when the free run wraps.
        let mut blank = [0u8; 64];
        for i in 0..ring.copies {
            let (base, tag) = ring.address(i)?;
            match ring.store.inspect(base, &tag)? {
                Bank::Blank => blank[i / 8] |= 1 << (i % 8),
                Bank::Valid(record) => {
                    if ring
                        .latest
                        .is_none_or(|(_, old)| newer(record.generation, old.generation))
                    {
                        ring.latest = Some((i, record));
                    }
                }
                Bank::Occupied => ring.empty = Err(Error::Occupied),
                Bank::Incomplete => ring.empty = ring.empty.and(Err(Error::Corrupt)),
            }
        }
        while ring.ready < ring.copies {
            let i = ring.next(ring.ready);
            if blank[i / 8] & (1 << (i % 8)) == 0 {
                break;
            }
            ring.ready += 1;
        }
        Ok(ring)
    }
}

#[allow(
    clippy::arithmetic_side_effects,
    reason = "Each index is within the validated slot range. At most 510 copies fit."
)]
impl<'s> Journal<'s> {
    fn next(&self, skip: usize) -> usize {
        position(self.latest.map(|(i, _)| i), self.copies, skip)
    }

    fn address(&self, index: usize) -> Result<(usize, [u8; 12]), Error> {
        let slot = self.first + u8::try_from(index / 2).map_err(|_| Error::OutOfRange)?;
        let (bases, tag) = self.store.pair(slot)?;
        Ok((bases[index % 2], tag))
    }

    fn check(&self) -> Result<(), Error> {
        if self.dirty { Err(Error::Io) } else { Ok(()) }
    }

    /// Number of consecutive replacements possible without an erase.
    #[must_use]
    pub fn prepared(&self) -> usize {
        if self.dirty { 0 } else { self.ready }
    }

    /// Read the latest committed bytes while transport is stopped.
    ///
    /// # Errors
    /// As for [`Store::load`]. After an interrupted write, remount on [`Error::Io`].
    pub fn load(&mut self, out: &mut [u8]) -> Result<Option<usize>, Error> {
        self.check()?;
        let Some((index, record)) = self.latest else {
            return self.empty.map(|()| None);
        };
        let (base, _) = self.address(index)?;
        self.store.load_record(base, record, out).map(Some)
    }

    /// Prepare at most one additional copy with transport stopped. Returns
    /// false when all destinations except the latest record are prepared.
    /// An erase can span multiple sectors and miss many audio deadlines.
    ///
    /// # Errors
    /// A partial tag or interrupted erase can look foreign and block
    /// access to later blank copies. On [`Error::Occupied`], only if
    /// the whole range is disposable apart from valid records of this
    /// owner, drop the journal, call [`Store::reclaim`] on each reserved
    /// slot while stopped, and remount. Otherwise preserve the data.
    /// Propagates controller and readback errors.
    /// Remount after an interrupted write, an erase error, or an unexpected
    /// valid generation ([`Error::Io`]).
    pub fn prepare_one(&mut self) -> Result<bool, Error> {
        self.check()?;
        if self.ready == self.copies - usize::from(self.latest.is_some()) {
            return Ok(false);
        }
        let (base, tag) = self.address(self.next(self.ready))?;
        let latest = self.latest.map(|(_, record)| record.generation);
        match self.store.inspect(base, &tag)? {
            Bank::Occupied => return Err(Error::Occupied),
            Bank::Blank => (),
            Bank::Valid(record) if !predates_latest(record.generation, latest) => {
                // This contradicts the mount. Discard its generation and
                // blank-space assumptions before allowing another save.
                self.dirty = true;
                return Err(Error::Io);
            }
            Bank::Incomplete | Bank::Valid(_) => {
                self.dirty = true;
                self.store.erase_verified(base)?;
                self.dirty = false;
            }
        }
        self.ready += 1;
        if self.ready == self.copies {
            self.empty = Ok(());
        }
        Ok(true)
    }

    /// Freeze a snapshot and compute its CRC without touching the peripheral.
    /// Do this outside the time-critical window. The snapshot stays borrowed
    /// for the entire save. Keep subsequent edits in a separate RAM buffer.
    ///
    /// # Errors
    /// Rejects oversized snapshots. Remount on [`Error::Io`] after cancellation.
    pub fn begin_save<'a>(&'a mut self, bytes: &'a [u8]) -> Result<Save<'a, 's>, Error> {
        self.check()?;
        if bytes.len() > self.store.max_len() {
            return Err(Error::OutOfRange);
        }
        let len = u32::try_from(bytes.len()).map_err(|_| Error::OutOfRange)?;
        let target = self.next(0);
        let (base, tag) = self.address(target)?;
        let generation = self.latest.map_or(0, |(_, r)| r.generation.wrapping_add(1));
        let mut header = [
            *b"DONE",
            generation.to_le_bytes(),
            len.to_le_bytes(),
            [0; 4],
        ];
        let mut digest = RECORD.digest();
        digest.update(bytes);
        let payload_crc = digest.clone().finalize();
        header[3] = record_crc(digest, &tag, &header).to_le_bytes();
        let record = Record {
            generation,
            len: bytes.len(),
            payload_crc,
        };
        // A matching checksum is only a hint. Compare every byte before
        // acknowledging an unchanged save, even on a full ring.
        let phase = if self
            .latest
            .is_some_and(|(_, r)| r.len == bytes.len() && r.payload_crc == payload_crc)
        {
            Phase::Compare {
                offset: 0,
                confirming: false,
            }
        } else {
            Phase::Program(Part::Tag)
        };
        Ok(Save {
            journal: self,
            bytes,
            target,
            base,
            tag,
            header,
            record,
            phase,
        })
    }
}

#[allow(
    clippy::arithmetic_side_effects,
    reason = "The immutable payload fits between the first and last pages. Only a successful commit consumes a prepared copy."
)]
impl Save<'_, '_> {
    /// Perform at most one read or program of at most 256 bytes, never an
    /// erase. CPU0 masks interrupts. A live CPU1 has a 250 us rendezvous
    /// budget, then the actual transfer and NOR busy time are additional.
    /// Admission, timing qualification, and retry pacing belong to the caller.
    ///
    /// # Errors
    /// On [`Error::Busy`] no command was issued. Retry this same save in
    /// a fresh window. All other errors are terminal. Remount to recover.
    pub fn try_step(&mut self) -> Result<Progress, Error> {
        let result = self.advance();
        if !matches!(result, Ok(Progress::Pending) | Err(Error::Busy)) {
            self.phase = Phase::Finished(result);
        }
        result
    }

    fn advance(&mut self) -> Result<Progress, Error> {
        let mut scratch = [0; PAGE];
        let part = match self.phase {
            Phase::Finished(result) => return result,
            Phase::Compare { offset, confirming } => {
                if offset == self.bytes.len() {
                    return Ok(Progress::Complete);
                }
                let (latest, _) = self.journal.latest.ok_or(Error::Io)?;
                let (base, _) = self.journal.address(latest)?;
                let end = self.bytes.len().min(offset + PAGE);
                let actual = &mut scratch[..end - offset];
                self.journal
                    .store
                    .flash
                    .try_read(base + PAGE + offset, actual)?;
                let equal = actual == &self.bytes[offset..end];
                let Some(next) = compared(end, self.bytes.len(), confirming, equal)? else {
                    return Ok(Progress::Complete);
                };
                self.phase = next;
                return Ok(Progress::Pending);
            }
            Phase::Program(part) | Phase::Verify(part) => part,
        };
        if self.journal.ready == 0 {
            return Ok(Progress::NeedsErase);
        }
        let (address, expected): (_, &[u8]) = match part {
            Part::Tag => (self.base, &self.tag),
            Part::Payload(offset) => {
                let end = self.bytes.len().min(offset + PAGE);
                (self.base + PAGE + offset, &self.bytes[offset..end])
            }
            Part::Commit => (
                self.base + self.journal.store.layout.copy_bytes() - PAGE,
                self.header.as_flattened(),
            ),
        };
        if matches!(self.phase, Phase::Program(_)) {
            // Invalidate the mount before the first possible mutation.
            // Even forgetting the save between DONE and its readback must
            // not allow another save to reuse the same page or generation.
            let dirty = self.journal.dirty;
            self.journal.dirty = true;
            let result = self.journal.store.flash.try_program(address, expected);
            if result == Err(Error::Busy) {
                self.journal.dirty = dirty;
            }
            result?;
            self.phase = Phase::Verify(part);
            return Ok(Progress::Pending);
        }
        let actual = &mut scratch[..expected.len()];
        self.journal.store.flash.try_read(address, actual)?;
        if actual != expected {
            return Err(Error::Io);
        }
        if let Some(next) = part.verified(self.bytes.len()) {
            self.phase = Phase::Program(next);
            Ok(Progress::Pending)
        } else {
            self.journal.latest = Some((self.target, self.record));
            self.journal.ready -= 1;
            self.journal.dirty = false;
            Ok(Progress::Complete)
        }
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    // An arbitrary page on stable media. Either pass may misread it.
    // Successful reads only, since Busy retries leave the phase intact.
    #[kani::proof]
    fn a_single_bad_comparison_cannot_skip_a_changed_page() {
        let end: usize = kani::any();
        let len: usize = kani::any();
        kani::assume(0 < end && end <= len);
        let same: bool = kani::any();
        let fault_on_first: bool = kani::any();
        let observed: bool = kani::any();
        let first = compared(
            end,
            len,
            false,
            if fault_on_first { observed } else { same },
        );
        match first {
            Ok(Some(Phase::Program(Part::Tag))) => return,
            Ok(Some(Phase::Compare { offset, confirming })) => {
                assert_eq!(confirming, end == len);
                assert_eq!(offset, if confirming { 0 } else { end });
            }
            _ => panic!("a first pass cannot acknowledge a save"),
        }
        // When the second pass revisits this page, it must catch a
        // previously hidden mismatch before advancing or completing.
        let second = compared(end, len, true, if fault_on_first { same } else { observed });
        kani::cover!(!same && end < len);
        kani::cover!(!same && end == len);
        kani::cover!(matches!(second, Ok(None)));
        match second {
            Err(Error::Io) => (),
            Ok(None) => assert!(same && end == len),
            Ok(Some(Phase::Compare { offset, confirming })) => {
                assert!(same && end < len && offset == end && confirming);
            }
            _ => panic!("unexpected confirmation result"),
        }
    }

    // One rotation step for any valid geometry. The caller stops preparing
    // after copies - 1 destinations if a committed copy exists.
    #[kani::proof]
    fn preparation_preserves_latest() {
        let copies = usize::from(kani::any::<u8>()) * 2;
        let latest = usize::from(kani::any::<u16>());
        let skip = usize::from(kani::any::<u16>());
        kani::assume(latest < copies && skip + 1 < copies);
        let target = position(Some(latest), copies, skip);
        assert!(target < copies && target != latest);
        let distance = if target < latest {
            copies - latest + target
        } else {
            target - latest
        };
        assert_eq!(distance, skip + 1);
        kani::cover!(target == 0 && latest > 0 && skip > 0);
    }

    #[kani::proof]
    fn reclamation_requires_a_strictly_older_commit() {
        let latest: u32 = kani::any();
        let distance: u32 = kani::any();
        kani::assume((1..0x8000_0000).contains(&distance));
        let older = latest.wrapping_sub(distance);
        let newer = latest.wrapping_add(distance);
        assert!(!predates_latest(latest, None));
        assert!(!predates_latest(latest, Some(latest)));
        assert!(!predates_latest(latest ^ 0x8000_0000, Some(latest)));
        assert!(!predates_latest(newer, Some(latest)));
        assert!(predates_latest(older, Some(latest)));
        kani::cover!(latest == 0 && older == u32::MAX);
        kani::cover!(latest == u32::MAX && newer == 0);
    }

    // One readback boundary. The host NOR replays independently check
    // the correspondence between verified pages and actual transfers.
    #[kani::proof]
    fn publication_follows_the_last_page() {
        let len: usize = kani::any();
        kani::assume(len <= 255 * super::super::SECTOR - 2 * PAGE);
        if len == 0 {
            assert!(matches!(Part::Tag.verified(len), Some(Part::Commit)));
        } else {
            assert!(matches!(Part::Tag.verified(len), Some(Part::Payload(0))));
            let offset = usize::from(kani::any::<u16>()) * PAGE;
            kani::assume(offset < len);
            let next = Part::Payload(offset).verified(len);
            if len - offset <= PAGE {
                assert!(matches!(next, Some(Part::Commit)));
                kani::cover!(len - offset == 1 && offset > 0);
            } else {
                assert!(matches!(next, Some(Part::Payload(i)) if i == offset + PAGE));
            }
        }
        assert!(Part::Commit.verified(len).is_none());
    }
}

use super::*;
extern crate alloc;
use alloc::{vec, vec::Vec};

const OWNER: [u8; 4] = *b"TEST";
const COMMIT: usize = SECTOR - PAGE;

#[derive(Clone, Debug)]
struct Model {
    bytes: Vec<u8>,
    layout: Layout,
    // Cut the nth mutation after k bytes, including k=0 and k=length.
    cut: Option<(usize, usize)>,
    ops: Vec<usize>,
    fail_read: Option<usize>,
    ignore_write: bool,
    // Address, number of matching reads to skip, then reads to distort.
    bad_reads: Option<(usize, u8, u8)>,
    // Address, matching reads to skip, then alternate source for one read.
    stale_page: Option<(usize, u8, usize)>,
}

impl Default for Model {
    fn default() -> Self {
        Self::with_layout(SLOT_COUNT, 1)
    }
}

impl Model {
    #[allow(
        clippy::arithmetic_side_effects,
        reason = "Tests use at most 35 slots and four sectors per copy."
    )]
    fn with_layout(slots: u8, copy_sectors: u8) -> Self {
        let layout = Layout {
            slots,
            copy_sectors,
        };
        Self {
            layout,
            bytes: vec![0xff; usize::from(slots) * 2 * layout.copy_bytes()],
            cut: None,
            ops: Vec::new(),
            fail_read: None,
            ignore_write: false,
            bad_reads: None,
            stale_page: None,
        }
    }

    fn store(&mut self) -> Store<'_> {
        Store {
            layout: self.layout,
            flash: self,
            owner: OWNER,
        }
    }

    fn mutation(&mut self, count: usize) -> (usize, Result<(), Error>) {
        let index = self.ops.len();
        self.ops.push(count);
        if let Some((when, prefix)) = self.cut
            && when == index
        {
            (prefix, Err(Error::Io))
        } else {
            (if self.ignore_write { 0 } else { count }, Ok(()))
        }
    }
}

#[allow(
    clippy::arithmetic_side_effects,
    reason = "The model intentionally traps out-of-bounds driver requests."
)]
impl Nor for Model {
    fn read(&mut self, off: usize, out: &mut [u8]) -> Result<(), Error> {
        assert!(out.len() <= PAGE);
        if self.fail_read == Some(off) {
            return Err(Error::Io);
        }
        if let Some((address, skip, source)) = self.stale_page
            && address == off
        {
            if skip == 0 {
                self.stale_page = None;
                out.copy_from_slice(&self.bytes[source..source + out.len()]);
                return Ok(());
            }
            self.stale_page = Some((address, skip - 1, source));
        }
        out.copy_from_slice(&self.bytes[off..off + out.len()]);
        // Corrupt only the bytes returned to the driver.
        if let Some((address, skip, remaining)) = &mut self.bad_reads
            && *address == off
            && *remaining != 0
            && !out.is_empty()
        {
            if *skip == 0 {
                *remaining -= 1;
                out[0] ^= 1;
            } else {
                *skip -= 1;
            }
        }
        Ok(())
    }

    fn program(&mut self, off: usize, bytes: &[u8]) -> Result<(), Error> {
        assert!(!bytes.is_empty() && off % PAGE + bytes.len() <= PAGE);
        let (prefix, status) = self.mutation(bytes.len());
        for (cell, &byte) in self.bytes[off..off + prefix].iter_mut().zip(bytes) {
            assert_eq!(*cell, 0xff, "one program per page between erases");
            *cell &= byte;
        }
        status
    }

    fn erase(&mut self, off: usize) -> Result<(), Error> {
        assert_eq!(off % SECTOR, 0);
        let (prefix, status) = self.mutation(SECTOR);
        self.bytes[off..off + prefix].fill(0xff);
        status
    }
}

#[cfg(not(fm1))]
#[test]
fn port_is_exclusive_and_can_be_reacquired() {
    let board = Board::init();
    let port = board.take_storage().expect("first owner");
    assert!(board.take_storage().is_none());
    drop(port);
    assert!(board.take_storage().is_some());
}

#[test]
fn loading_either_slot_never_programs_or_erases() {
    for slot in 0..SLOT_COUNT {
        let mut chip = Model::default();
        let mut out = [0; MAX_LEN];
        assert_eq!(chip.store().load(slot, &mut out), Ok(None));
        assert!(chip.ops.is_empty());

        chip.store().save(slot, b"patch").expect("seed");
        chip.ops.clear();
        assert_eq!(chip.store().load(slot, &mut out), Ok(Some(5)));
        let mut foreign = chip.store();
        foreign.owner = *b"DEMO";
        assert_eq!(foreign.load(slot, &mut out), Err(Error::Occupied));

        let base = usize::from(slot) * 2 * SECTOR;
        chip.bytes[base + PAGE] ^= 1;
        assert_eq!(chip.store().load(slot, &mut out), Err(Error::Corrupt));
        chip.fail_read = Some(base);
        assert_eq!(chip.store().load(slot, &mut out), Err(Error::Io));
        assert!(chip.ops.is_empty());
    }
}

#[test]
fn sizes_slots_and_identical_saves() {
    let mut m = Model::default();
    let mut out = [0x55; MAX_LEN + 1];
    assert_eq!(m.store().load(0, &mut out), Ok(None));
    let payload = [0x9a; MAX_LEN];
    for size in [0, 1, PAGE - 1, PAGE, PAGE + 1, MAX_LEN] {
        let bytes = &payload[..size];
        m.store().save(1, bytes).expect("save");
        let calls = m.ops.len();
        m.store().save(1, bytes).expect("skip duplicate");
        assert_eq!(m.ops.len(), calls);
        assert_eq!(m.store().load(1, &mut out), Ok(Some(size)));
        assert_eq!(&out[..size], bytes);
        assert_eq!(out[size], 0x55);
        assert_eq!(m.store().load(0, &mut out), Ok(None));
    }
    let mut short = [0xeb];
    assert_eq!(
        m.store().load(1, &mut short),
        Err(Error::BufferTooSmall(MAX_LEN))
    );
    assert_eq!(short, [0xeb]);
    let calls = m.ops.len();
    for index in [SLOT_COUNT, u8::MAX] {
        assert_eq!(m.store().save(index, b"bad"), Err(Error::OutOfRange));
        assert_eq!(m.store().load(index, &mut out), Err(Error::OutOfRange));
        assert_eq!(m.store().reclaim(index), Err(Error::OutOfRange));
    }
    assert_eq!(m.store().save(0, &out), Err(Error::OutOfRange));
    assert_eq!(m.ops.len(), calls);
}

#[test]
fn foreign_bytes_even_after_a_blank_header_require_explicit_reclamation() {
    let mut m = Model::default();
    m.store().save(0, b"patch").expect("seed");
    m.store().save(1, b"phrase").expect("seed neighbor");
    m.bytes[2 * SECTOR - 1] = 0x11;
    let before = m.bytes.clone();
    assert_eq!(m.store().save(0, b"new patch"), Err(Error::Occupied));
    let mut foreign = Store {
        layout: m.layout,
        flash: &mut m,
        owner: *b"UPDT",
    };
    assert_eq!(foreign.load(0, &mut []), Err(Error::Occupied));
    assert_eq!(foreign.save(1, b"foreign"), Err(Error::Occupied));
    assert_eq!(m.bytes, before);
    m.store().reclaim(0).expect("deliberate reclaim");
    assert_eq!(&m.bytes[..SECTOR], &before[..SECTOR]);
    assert_eq!(&m.bytes[2 * SECTOR..], &before[2 * SECTOR..]);
    assert!(m.bytes[SECTOR..2 * SECTOR].iter().all(|b| *b == 0xff));
    let mut out = [0; 5];
    assert_eq!(m.store().load(0, &mut out), Ok(Some(5)));
    assert_eq!(&out, b"patch");
}

#[test]
fn factory_record_matches_the_original_packager() {
    // Frozen generation-zero record from fm1-cli/tests/package.rs, including
    // its precomputed trailer. Do not generate the expected CRC with the BSP.
    let mut m = Model::with_layout(3, 2);
    let mut expected = vec![0xff; 2 * SECTOR];
    expected[..12].copy_from_slice(b"F1S2TEST\0\x03\x02\0");
    expected[256..262].copy_from_slice(b"preset");
    let at = 2 * SECTOR - PAGE;
    expected[at..at + 16].copy_from_slice(b"DONE\0\0\0\0\x06\0\0\0\xdb\x28\x51\x9c");
    m.bytes[..2 * SECTOR].copy_from_slice(&expected);
    let mut out = [0; 6];
    assert_eq!(m.store().load(0, &mut out), Ok(Some(6)));
    assert_eq!(&out, b"preset");
    assert!(m.ops.is_empty());

    let mut blank = Model::with_layout(3, 2);
    blank
        .store()
        .save(0, b"preset")
        .expect("write first record");
    assert_eq!(&blank.bytes[..2 * SECTOR], expected);
}

#[test]
fn crc_covers_generation_length_and_payload_and_can_fall_back() {
    assert_eq!(RECORD.checksum(b"123456789"), 0xcbf4_3926);
    let mut m = Model::default();
    m.store().save(0, b"old").expect("old");
    m.store().save(0, b"new").expect("new");
    for at in [PAGE, COMMIT, COMMIT + 4, COMMIT + 8, COMMIT + 12] {
        let mut bad = m.clone();
        bad.bytes[SECTOR + at] ^= 0x80;
        let mut out = [0; 3];
        assert_eq!(bad.store().load(0, &mut out), Ok(Some(3)));
        assert_eq!(&out, b"old");
        bad.bytes[PAGE] ^= 0x80;
        assert_eq!(bad.store().load(0, &mut out), Err(Error::Corrupt));
    }
    let mut out = [0; 3];
    m.fail_read = Some(SECTOR + COMMIT);
    assert_eq!(m.store().load(0, &mut out), Err(Error::Io));
    assert_eq!(m.store().save(0, b"X"), Err(Error::Io));
}

#[test]
fn load_checks_the_bytes_actually_returned() {
    let mut chip = Model::default();
    chip.store().save(0, b"patch").expect("save");
    // Skip both inspections and corrupt only the caller's buffer.
    chip.bad_reads = Some((PAGE, 2, 1));
    assert_eq!(chip.store().load(0, &mut [0; 5]), Err(Error::Io));
}

#[test]
fn a_single_false_match_cannot_acknowledge_a_changed_save() {
    let mut chip = Model::default();
    chip.store().save(0, b"A").expect("seed");
    // The first direct comparison sees '@', one bit away from 'A'.
    chip.bad_reads = Some((PAGE, 2, 1));
    chip.ops.clear();
    assert_eq!(chip.store().save(0, b"@"), Err(Error::Io));
    assert!(chip.ops.is_empty());
    let mut out = [0];
    assert_eq!(chip.store().load(0, &mut out), Ok(Some(1)));
    assert_eq!(&out, b"A");
    chip.store().save(0, b"@").expect("retry");
    assert_eq!(chip.store().load(0, &mut out), Ok(Some(1)));
    assert_eq!(&out, b"@");
}

#[test]
fn generation_rollover() {
    let rec = |generation| {
        Bank::Valid(Record {
            generation,
            len: 0,
            payload_crc: 0,
        })
    };
    for (a, b, winner) in [(u32::MAX, 0, 1), (0, u32::MAX, 0), (41, 42, 1), (42, 41, 0)] {
        assert_eq!(newest([rec(a), rec(b)]).map(|(i, _)| i), Some(winner));
    }
}

#[test]
fn a_silent_program_or_erase_failure_never_commits() {
    let mut m = Model {
        ignore_write: true,
        ..Model::default()
    };
    assert_eq!(m.store().save(0, b"first"), Err(Error::Io));
    assert_eq!(m.store().load(0, &mut []), Ok(None));
    m.ignore_write = false;
    m.store().save(0, b"old").expect("old");
    m.store().save(0, b"now").expect("current");
    m.ignore_write = true;
    assert_eq!(m.store().save(0, b"bad"), Err(Error::Io));
    let mut out = [0; 3];
    assert_eq!(m.store().load(0, &mut out), Ok(Some(3)));
    assert_eq!(&out, b"now");
}

#[test]
fn power_cut_at_every_changed_byte() {
    let next = [0x51; PAGE + 11];
    let mut initial = Model::default();
    initial.store().save(1, b"unrelated").expect("neighbor");
    for replace in [false, true] {
        if replace {
            initial.store().save(0, b"older").expect("seed old target");
            initial.store().save(0, b"latest").expect("seed current");
        }
        initial.ops.clear();
        let mut complete = initial.clone();
        complete.store().save(0, &next).expect("measure writes");
        for (op, count) in complete.ops.into_iter().enumerate() {
            for prefix in 0..=count {
                let mut chip = initial.clone();
                chip.cut = Some((op, prefix));
                assert_eq!(chip.store().save(0, &next), Err(Error::Io));
                chip.cut = None; // cold mount: only the flash contents survive
                let mut out = [0; PAGE + 11];
                let recovered = chip.store().load(0, &mut out);
                let intact = match recovered {
                    Ok(Some(n)) => out[..n] == next || (replace && &out[..n] == b"latest"),
                    Ok(None) | Err(Error::Corrupt | Error::Occupied) => !replace,
                    _ => false,
                };
                assert!(intact, "cut {op} at {prefix} recovered {recovered:?}");
                assert_eq!(&chip.bytes[2 * SECTOR..], &initial.bytes[2 * SECTOR..]);
                // A torn erase/ownership tag is indistinguishable from foreign
                // data. Explicit reclamation must preserve the committed peer.
                if chip.store().save(0, &next) == Err(Error::Occupied) {
                    chip.store()
                        .reclaim(0)
                        .expect("recover interrupted ownership");
                }
                chip.store().save(0, &next).expect("retry");
                assert_eq!(chip.store().load(0, &mut out), Ok(Some(next.len())));
                assert_eq!(out, next);
            }
        }
    }
}

#[test]
fn large_banks_commit_reboot_and_retry_without_touching_other_slots() {
    let mut chip = Model::with_layout(3, 4);
    let copy = 4 * SECTOR;
    let size = copy - 2 * PAGE;
    assert_eq!(chip.store().slot_count(), 3);
    assert_eq!(chip.store().max_len(), size);
    let first = vec![0x31; size];
    let previous = vec![0x42; size - PAGE];
    let next = vec![0x53; size];
    let mut restored = vec![0; size];
    chip.store().save(0, b"left").expect("previous slot");
    chip.store().save(2, b"right").expect("next slot");
    assert_eq!(chip.store().save(3, &first), Err(Error::OutOfRange));
    assert_eq!(
        chip.store().save(1, &vec![0; size + 1]),
        Err(Error::OutOfRange)
    );
    chip.store().save(1, &first).expect("first copy");
    chip.store().save(1, &previous).expect("second copy");
    assert_eq!(
        chip.store().load(1, &mut []),
        Err(Error::BufferTooSmall(previous.len()))
    );
    chip.ops.clear();
    let mut success = chip.clone();
    success.store().save(1, &next).expect("replace full bank");
    let operations = success.ops.clone();
    assert_eq!(operations.iter().filter(|&&len| len == SECTOR).count(), 4);
    assert_eq!(success.store().load(1, &mut restored), Ok(Some(size)));
    assert_eq!(restored, next);
    success.store().save(1, &next).expect("unchanged bank");
    assert_eq!(success.ops, operations);
    // Corrupt the last data page of the new copy. The entire previous bank wins.
    success.bytes[3 * copy - PAGE - 1] ^= 1;
    assert_eq!(
        success.store().load(1, &mut restored),
        Ok(Some(previous.len()))
    );
    assert_eq!(&restored[..previous.len()], &previous);
    // Cut every erase, data program and commit, including sector boundaries.
    for (op, &length) in operations.iter().enumerate() {
        for prefix in [0, length / 2, length] {
            let mut cut = chip.clone();
            cut.cut = Some((op, prefix));
            assert_eq!(cut.store().save(1, &next), Err(Error::Io));
            cut.cut = None;
            let len = cut
                .store()
                .load(1, &mut restored)
                .expect("read after reboot")
                .expect("committed bank");
            assert!(restored[..len] == previous || restored[..len] == next);
            cut.store()
                .reclaim(1)
                .expect("recover any torn ownership tag");
            cut.store().save(1, &next).expect("retry");
            assert_eq!(cut.store().load(1, &mut restored), Ok(Some(size)));
            assert_eq!(restored, next);
            assert_eq!(&cut.bytes[..2 * copy], &chip.bytes[..2 * copy]);
            assert_eq!(&cut.bytes[4 * copy..], &chip.bytes[4 * copy..]);
        }
    }
}

#[test]
fn legacy_records_require_explicit_reclamation() {
    let mut chip = Model::default();
    // fm1 0.2.1 used a four-byte LE slot index after the owner.
    chip.bytes[..12].copy_from_slice(b"F1S1TEST\0\0\0\0");
    chip.bytes[PAGE..PAGE + 3].copy_from_slice(b"old");
    chip.bytes[COMMIT..COMMIT + 16].copy_from_slice(b"DONE\0\0\0\0\x03\0\0\0\x10\x60\xa9\x18");
    chip.store().save(1, b"neighbor").expect("other slot");
    let before = chip.bytes.clone();
    assert_eq!(chip.store().load(0, &mut []), Err(Error::Occupied));
    assert_eq!(chip.store().save(0, b"new"), Err(Error::Occupied));
    assert_eq!(chip.bytes, before);
    chip.store().reclaim(0).expect("explicit reclaim");
    assert_eq!(chip.store().load(0, &mut []), Ok(None));
    chip.store().save(0, b"new").expect("replace legacy record");
    assert_eq!(&chip.bytes[2 * SECTOR..], &before[2 * SECTOR..]);
}

#[test]
fn later_sectors_and_other_geometries_require_explicit_reclamation() {
    let mut chip = Model::with_layout(2, 2);
    chip.bytes[2 * SECTOR - 1] = 7;
    assert_eq!(chip.store().load(0, &mut []), Err(Error::Occupied));
    assert_eq!(chip.store().save(0, b"bank"), Err(Error::Occupied));
    assert!(chip.ops.is_empty());
    chip.store().reclaim(0).expect("claim both sectors");
    chip.store().save(0, b"new bank").expect("first save");
    chip.layout = Layout {
        slots: 4,
        copy_sectors: 1,
    };
    assert_eq!(chip.store().load(0, &mut []), Err(Error::Occupied));
    assert_eq!(
        chip.store().save(0, b"wrong geometry"),
        Err(Error::Occupied)
    );
}

mod journal;

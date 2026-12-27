//! Model power loss independently of the driver's choice of phase.
#![allow(
    clippy::arithmetic_side_effects,
    reason = "Small, fixed NOR geometries, transfers, and bounded test histories."
)]
use super::*;
use core::cell::Cell;

fn finish(journal: &mut Journal<'_>, bytes: &[u8]) -> Result<Progress, Error> {
    let mut save = journal.begin_save(bytes)?;
    // A changed save can compare once before programming and verifying
    // the payload, tag and commit. An unchanged save only compares twice.
    for _ in 0..=4 + 3 * bytes.len().div_ceil(PAGE) {
        match save.try_step()? {
            Progress::Pending => (),
            terminal => {
                assert_eq!(save.try_step(), Ok(terminal));
                return Ok(terminal);
            }
        }
    }
    Err(Error::Io)
}

#[test]
fn rotates_only_inside_the_reservation_and_reboots() {
    let mut flash = Model::with_layout(4, 2);
    flash.store().save(0, b"other").expect("independent slot");
    let before = flash.bytes.clone();
    assert_eq!(
        flash
            .store()
            .journal(0..0)
            .expect_err("invalid reservation"),
        Error::OutOfRange
    );
    assert_eq!(
        flash
            .store()
            .journal(3..5)
            .expect_err("invalid reservation"),
        Error::OutOfRange
    );
    for n in 0..12u8 {
        let mut store = flash.store();
        let mut ring = store.journal(1..3).expect("mount");
        if n == 0 {
            assert_eq!(ring.prepared(), 4);
            assert_eq!(ring.load(&mut []), Ok(None));
            assert_eq!(
                ring.begin_save(&[0; 2 * SECTOR])
                    .expect_err("invalid reservation"),
                Error::OutOfRange
            );
        }
        let bytes = [n; SECTOR + 1];
        if n >= 4 {
            assert_eq!(ring.prepared(), 0);
            assert_eq!(finish(&mut ring, &bytes), Ok(Progress::NeedsErase));
            assert_eq!(ring.prepare_one(), Ok(true));
        }
        assert_eq!(finish(&mut ring, &bytes), Ok(Progress::Complete));
        let mut out = [0; SECTOR + 1];
        assert_eq!(
            store.journal(1..3).expect("mount").load(&mut out),
            Ok(Some(bytes.len()))
        );
        assert_eq!(out, bytes);
        let base = (2 + usize::from(n % 4)) * 2 * SECTOR;
        assert_eq!(&flash.bytes[base + PAGE..base + PAGE + bytes.len()], &bytes);
        assert_eq!(flash.bytes[..4 * SECTOR], before[..4 * SECTOR]);
        assert_eq!(flash.bytes[12 * SECTOR..], before[12 * SECTOR..]);
    }
    let mut store = flash.store();
    let mut ring = store.journal(1..3).expect("mount");
    while ring.prepare_one().expect("prepare") {}
    assert_eq!(ring.prepared(), 3);
    let mut short = [77; 4];
    assert_eq!(
        ring.load(&mut short),
        Err(Error::BufferTooSmall(SECTOR + 1))
    );
    assert_eq!(short, [77; 4]);
    let mut restored = [0; SECTOR + 1];
    assert_eq!(ring.load(&mut restored), Ok(Some(restored.len())));
    assert_eq!(restored, [11; SECTOR + 1]);
}

#[test]
fn empty_payload_and_identical_save_on_full_ring() {
    let mut flash = Model::default();
    let mut store = flash.store();
    let mut ring = store.journal(0..1).expect("mount");
    assert_eq!(finish(&mut ring, b""), Ok(Progress::Complete));
    assert_eq!(ring.load(&mut []), Ok(Some(0)));
    assert_eq!(finish(&mut ring, b""), Ok(Progress::Complete));
    assert_eq!(ring.prepared(), 1);
    let bytes = [3; MAX_LEN];
    assert_eq!(finish(&mut ring, &bytes), Ok(Progress::Complete));
    assert_eq!(finish(&mut ring, &bytes), Ok(Progress::Complete));
    assert_eq!(finish(&mut ring, b""), Ok(Progress::NeedsErase));
    assert_eq!(flash.ops.len(), 4 + MAX_LEN / PAGE);
}

#[test]
fn torn_tags_are_never_automatically_reclaimed() {
    let mut flash = Model::default();
    flash.store().save(0, b"old").expect("seed old copy");
    flash.bytes[SECTOR] = 0;
    let before = flash.bytes.clone();
    let mut store = flash.store();
    let mut ring = store.journal(0..1).expect("mount");
    assert_eq!(ring.prepare_one(), Err(Error::Occupied));
    assert_eq!(finish(&mut ring, b"new"), Ok(Progress::NeedsErase));
    let mut out = [0; 3];
    assert_eq!(ring.load(&mut out), Ok(Some(3)));
    assert_eq!(&out, b"old");
    assert_eq!(flash.bytes, before);
}

#[test]
fn reclaim_after_a_partial_tag_or_erase_preserves_the_latest() {
    for erase in [false, true] {
        let mut seed = Model::default();
        let mut store = seed.store();
        let mut ring = store.journal(0..2).expect("mount");
        let count = if erase { 4 } else { 1 };
        for n in 1..=count {
            assert_eq!(finish(&mut ring, &[n]), Ok(Progress::Complete));
        }
        for prefix in 1..12 {
            let mut flash = seed.clone();
            flash.cut = Some((flash.ops.len(), prefix));
            let mut store = flash.store();
            let mut ring = store.journal(0..2).expect("mount");
            if erase {
                assert_eq!(ring.prepare_one(), Err(Error::Io));
            } else {
                assert_eq!(finish(&mut ring, b"x"), Err(Error::Io));
            }

            // Losing part of the owner tag blocks the contiguous run.
            // Even two blank copies beyond the partial write cannot help.
            let mut reboot = store.journal(0..2).expect("restart");
            assert_eq!(finish(&mut reboot, b"y"), Ok(Progress::NeedsErase));
            assert_eq!(reboot.prepare_one(), Err(Error::Occupied));
            let mut out = [0];
            assert_eq!(reboot.load(&mut out), Ok(Some(1)));
            assert_eq!(out, [count]);

            // The application knows this entire range is dedicated.
            for slot in 0..2 {
                store.reclaim(slot).expect("authorized scratch");
            }
            let mut restored = store.journal(0..2).expect("remount");
            assert_eq!(restored.load(&mut out), Ok(Some(1)));
            assert_eq!(out, [count]);
            assert_eq!(finish(&mut restored, b"z"), Ok(Progress::Complete));
        }
    }
}

#[test]
fn cancellation_before_and_after_commit_requires_remount() {
    // Four programs for 257 bytes. Only the seventh step can publish DONE.
    for count in 1..=7 {
        let mut flash = Model::default();
        flash.store().save(0, b"old").expect("seed old copy");
        let mut store = flash.store();
        let mut ring = store.journal(0..1).expect("mount");
        let mut save = ring.begin_save(&[7; PAGE + 1]).expect("valid request");
        for _ in 0..count {
            assert_eq!(save.try_step(), Ok(Progress::Pending));
        }
        assert_eq!(ring.prepared(), 0);
        assert_eq!(ring.prepare_one(), Err(Error::Io));
        assert_eq!(
            ring.begin_save(b"oops").expect_err("invalid reservation"),
            Error::Io
        );
        let mut ring = store.journal(0..1).expect("mount");
        let mut out = [0; PAGE + 1];
        let len = ring.load(&mut out).expect("load").expect("committed");
        if count == 7 {
            assert_eq!(len, PAGE + 1);
            assert_eq!(out, [7; PAGE + 1]);
        } else {
            assert_eq!(&out[..len], b"old");
        }
        assert!(ring.prepare_one().expect("prepare"));
        assert_eq!(finish(&mut ring, b"retry"), Ok(Progress::Complete));
    }
}

#[test]
fn interrupted_programs_recover_exactly_old_or_new() {
    let mut seed = Model::default();
    seed.store().save(0, b"old").expect("seed old copy");
    seed.ops.clear();
    let bytes = [0x65; PAGE + 1];
    for (i, size) in [12, PAGE, 1, 16].into_iter().enumerate() {
        for prefix in 0..=size {
            let mut flash = seed.clone();
            flash.cut = Some((i, prefix));
            let mut store = flash.store();
            let mut ring = store.journal(0..1).expect("mount");
            assert_eq!(finish(&mut ring, &bytes), Err(Error::Io));
            assert_eq!(ring.prepare_one(), Err(Error::Io));
            let mut out = [0; PAGE + 1];
            let len = store
                .journal(0..1)
                .expect("reboot")
                .load(&mut out)
                .expect("read latest")
                .expect("committed record");
            assert!(&out[..len] == b"old" || (i == 3 && out == bytes));
            if i == 3 && prefix == size {
                assert_eq!(out, bytes);
            }
        }
    }
}

#[test]
fn lost_writes_fail_verification_and_never_publish() {
    let mut flash = Model::default();
    flash.store().save(0, b"old").expect("seed old copy");
    flash.ignore_write = true;
    let mut store = flash.store();
    let mut ring = store.journal(0..1).expect("mount");
    let mut save = ring.begin_save(b"new").expect("valid request");
    assert_eq!(save.try_step(), Ok(Progress::Pending));
    assert_eq!(save.try_step(), Err(Error::Io));
    assert_eq!(save.try_step(), Err(Error::Io));
    let mut out = [0; 3];
    assert_eq!(
        store.journal(0..1).expect("mount").load(&mut out),
        Ok(Some(3))
    );
    assert_eq!(&out, b"old");
}

#[derive(Debug)]
struct Meter<'a> {
    flash: Model,
    live: &'a Cell<bool>,
    calls: &'a Cell<usize>,
}

impl Meter<'_> {
    fn attempt(&self) -> Result<(), Error> {
        let n = self.calls.get();
        self.calls.set(n + 1);
        if n.is_multiple_of(2) {
            Err(Error::Busy)
        } else {
            Ok(())
        }
    }
}

impl Nor for Meter<'_> {
    fn read(&mut self, off: usize, out: &mut [u8]) -> Result<(), Error> {
        assert!(!self.live.get());
        self.flash.read(off, out)
    }
    fn program(&mut self, _: usize, _: &[u8]) -> Result<(), Error> {
        assert!(!self.live.get(), "blocking program");
        Err(Error::Io)
    }
    fn erase(&mut self, _: usize) -> Result<(), Error> {
        assert!(!self.live.get(), "live erase");
        Err(Error::Io)
    }
    fn try_read(&mut self, off: usize, out: &mut [u8]) -> Result<(), Error> {
        self.attempt()?;
        self.flash.read(off, out)
    }
    fn try_program(&mut self, off: usize, bytes: &[u8]) -> Result<(), Error> {
        self.attempt()?;
        self.flash.program(off, bytes)
    }
}

#[test]
fn six_page_snapshot_uses_one_short_transfer_per_step_even_after_busy() {
    let calls = Cell::new(0);
    let live = Cell::new(false);
    let mut meter = Meter {
        flash: Model::default(),
        live: &live,
        calls: &calls,
    };
    let mut store = Store {
        layout: meter.flash.layout,
        flash: &mut meter,
        owner: OWNER,
    };
    let mut ring = store.journal(0..1).expect("mount");
    live.set(true);
    // First write and verify tag, six payload pages and DONE. An
    // identical retry reads the six payload pages twice.
    let bytes = [42; 6 * PAGE];
    for steps in [16, 12] {
        let mut save = ring.begin_save(&bytes).expect("valid request");
        for n in 1..=steps {
            let before = calls.get();
            assert_eq!(save.try_step(), Err(Error::Busy));
            assert_eq!(calls.get(), before + 1);
            let expected = if n == steps {
                Progress::Complete
            } else {
                Progress::Pending
            };
            assert_eq!(save.try_step(), Ok(expected));
            assert_eq!(calls.get(), before + 2);
        }
        assert_eq!(save.try_step(), Ok(Progress::Complete));
    }
    assert_eq!(calls.get(), 56);
    assert_eq!(meter.flash.ops.len(), 8);
}

#[test]
fn interrupted_maintenance_preserves_the_current_snapshot() {
    let mut seed = Model::with_layout(1, 2);
    seed.store().save(0, b"first").expect("seed");
    seed.store().save(0, b"latest").expect("replace");
    seed.ops.clear();
    // Erase from the last sector back to the owner tag. Check both
    // sides of the metadata boundaries and both complete erases.
    for sector in 0..2 {
        for prefix in [0, 1, 11, 12, PAGE, SECTOR - PAGE, SECTOR - 1, SECTOR] {
            let mut flash = seed.clone();
            flash.cut = Some((sector, prefix));
            let mut store = flash.store();
            let mut ring = store.journal(0..1).expect("mount");
            assert_eq!(ring.prepare_one(), Err(Error::Io));
            assert_eq!(ring.begin_save(b"oops").expect_err("remount"), Error::Io);
            let mut out = [0; 6];
            let mut reboot = store.journal(0..1).expect("reboot");
            assert_eq!(reboot.load(&mut out), Ok(Some(6)));
            assert_eq!(&out, b"latest");
        }
    }
}

#[test]
fn wrap_through_zero_still_selects_the_newest_copy() {
    let mut flash = Model::default();
    flash.store().save(0, b"old").expect("seed");
    // Recompute the seeded CRC with the last generation before wrap.
    let mut digest = RECORD.digest();
    digest.update(b"old");
    digest.update(&flash.bytes[..12]);
    flash.bytes[COMMIT + 4..COMMIT + 8].copy_from_slice(&u32::MAX.to_le_bytes());
    digest.update(&flash.bytes[COMMIT..COMMIT + 12]);
    flash.bytes[COMMIT + 12..COMMIT + 16].copy_from_slice(&digest.finalize().to_le_bytes());
    let mut store = flash.store();
    let mut ring = store.journal(0..2).expect("mount");
    let mut out = [0; 3];
    assert_eq!(ring.load(&mut out), Ok(Some(3)));
    assert_eq!(&out, b"old");
    assert_eq!(finish(&mut ring, b"new"), Ok(Progress::Complete));
    assert_eq!(
        store.journal(0..2).expect("reboot").load(&mut out),
        Ok(Some(3))
    );
    assert_eq!(&out, b"new");
}

#[test]
fn a_valid_copy_missed_during_mount_survives_preparation() {
    for previous in [false, true] {
        let mut flash = Model::default();
        let mut store = flash.store();
        let mut ring = store.journal(0..1).expect("mount");
        if previous {
            assert_eq!(finish(&mut ring, b"old"), Ok(Progress::Complete));
        }
        assert_eq!(finish(&mut ring, b"new"), Ok(Progress::Complete));
        let base = if previous { SECTOR } else { 0 };
        let before = flash.bytes.clone();
        // Both reads during mount fail the CRC. Preparation sees the
        // intact commit, either the sole copy or newer than the selection.
        flash.bad_reads = Some((base + PAGE, 0, 2));
        let mut store = flash.store();
        let mut ring = store.journal(0..1).expect("mount");
        assert_eq!(ring.prepared(), 0);
        let result = ring.prepare_one();
        assert_eq!(ring.prepare_one(), Err(Error::Io));
        assert_eq!(ring.begin_save(b"retry").expect_err("remount"), Error::Io);
        let mut out = [0; 3];
        let mut reboot = store.journal(0..1).expect("remount");
        assert_eq!(reboot.load(&mut out), Ok(Some(3)));
        assert_eq!(&out, b"new");
        assert_eq!(result, Err(Error::Io));
        assert_eq!(flash.bytes, before);
    }
}

#[test]
fn a_bad_mount_read_cannot_hide_a_completed_save() {
    for offset in [PAGE, COMMIT, 0] {
        let mut flash = Model::default();
        let mut store = flash.store();
        let mut ring = store.journal(0..1).expect("mount");
        assert_eq!(finish(&mut ring, b"first"), Ok(Progress::Complete));
        assert_eq!(finish(&mut ring, b"second"), Ok(Progress::Complete));
        assert_eq!(ring.prepare_one(), Ok(true));

        // The first copy is blank. Missing the second would restart
        // generation numbering at zero, behind the on-flash generation.
        flash.bad_reads = Some((SECTOR + offset, 0, 1));
        let mut store = flash.store();
        let mut ring = store.journal(0..1).expect("mount");
        assert_eq!(finish(&mut ring, b"third"), Ok(Progress::Complete));
        let mut out = [0; 6];
        let mut reboot = store.journal(0..1).expect("remount");
        let len = reboot.load(&mut out).expect("read").expect("latest");
        assert_eq!(&out[..len], b"third");
    }
}

#[test]
fn reclaim_checks_a_suspect_tag_before_erasing() {
    for count in [1u8, 64] {
        let mut flash = Model::with_layout(35, 1);
        let mut store = flash.store();
        let mut journal = store.journal(0..32).expect("mount");
        for n in 1..=count {
            assert_eq!(finish(&mut journal, &[n]), Ok(Progress::Complete));
        }
        let mut out = [0];
        let mut reboot = store.journal(0..32).expect("boot");
        assert_eq!(reboot.load(&mut out), Ok(Some(1)));
        assert_eq!(out, [count]);

        // On the next SAVE, the diagnostic reclaims raw scratch first.
        // A single tag read now says the latest copy belongs to someone else.
        flash.ops.clear();
        flash.bad_reads = Some(((usize::from(count) - 1) * SECTOR, 0, 1));
        let mut store = flash.store();
        for slot in 0..32 {
            store.reclaim(slot).expect("authorized scratch");
        }
        let mut reboot = store.journal(0..32).expect("remount");
        assert_eq!(reboot.load(&mut out), Ok(Some(1)));
        assert_eq!(out, [count]);
        assert!(flash.ops.is_empty());
    }
}

#[test]
fn a_single_read_cannot_finish_a_torn_commit_and_displace_the_survivor() {
    for skip in [0, 1] {
        let mut flash = Model::default();
        let mut store = flash.store();
        let mut ring = store.journal(0..1).expect("mount");
        assert_eq!(finish(&mut ring, b"old"), Ok(Progress::Complete));
        assert_eq!(finish(&mut ring, b"new"), Ok(Progress::Complete));

        // One bit of the commit marker is still erased. The rest of the
        // header and the payload are intact. One read returns DONE.
        flash.bytes[SECTOR + COMMIT] |= 1;
        flash.bad_reads = Some((SECTOR + COMMIT, skip, 1));
        flash.ops.clear();
        let mut store = flash.store();
        let result = store.journal(0..1).and_then(|mut ring| ring.prepare_one());
        assert_eq!(result, Err(Error::Io));
        assert!(flash.ops.is_empty());
        let mut out = [0; 3];
        let mut store = flash.store();
        let mut reboot = store.journal(0..1).expect("clean mount");
        assert_eq!(reboot.load(&mut out), Ok(Some(3)));
        assert_eq!(&out, b"old");
    }
}

fn stale_page_case() -> (Model, [u8; 5], [u8; 5]) {
    // An application appending its own little-endian CRC to each message
    // naturally produces different payloads with the same outer checksum.
    let message = |value: u8| {
        let mut bytes = [value; 5];
        bytes[1..].copy_from_slice(&RECORD.checksum(&[value]).to_le_bytes());
        bytes
    };
    let a = message(b'A');
    let b = message(b'B');
    assert_ne!(a, b);
    assert_eq!(RECORD.checksum(&a), RECORD.checksum(&b));

    let mut flash = Model::default();
    let mut store = flash.store();
    let mut ring = store.journal(0..1).expect("mount");
    assert_eq!(finish(&mut ring, &a), Ok(Progress::Complete));
    assert_eq!(finish(&mut ring, &b), Ok(Progress::Complete));
    // Skip both accurate inspections of B. Return A in place of B
    // on the first payload read after inspection, exactly once.
    flash.stale_page = Some((SECTOR + PAGE, 2, PAGE));
    flash.ops.clear();
    (flash, a, b)
}

#[test]
fn a_stale_page_cannot_replace_the_latest_payload_on_load() {
    let (mut flash, _, b) = stale_page_case();
    let mut out = [0; 5];
    assert_eq!(flash.store().load(0, &mut out), Err(Error::Io));
    assert_eq!(flash.store().load(0, &mut out), Ok(Some(5)));
    assert_eq!(out, b);
    assert!(flash.ops.is_empty());
}

#[test]
fn a_stale_page_cannot_acknowledge_a_return_to_the_previous_value() {
    let (mut flash, a, b) = stale_page_case();
    let mut store = flash.store();
    let mut ring = store.journal(0..1).expect("mount");
    assert_eq!(ring.prepared(), 0);
    let result = finish(&mut ring, &a);
    let mut reboot = store.journal(0..1).expect("reboot");
    let mut out = [0; 5];
    assert_eq!(reboot.load(&mut out), Ok(Some(5)));
    assert_eq!(out, b);
    assert_eq!(result, Err(Error::Io));
    assert_eq!(finish(&mut reboot, &a), Ok(Progress::NeedsErase));
    assert!(flash.ops.is_empty());
}

//! Exercise the same filesystem and recording path as the board. Each
//! power-loss experiment starts from a fresh copy of the FAT32 image.
use super::*;
use crate::{
    instrument::Tones,
    stick::capture::{Capture, Queue},
};
use core::{
    pin::pin,
    task::{Context, Waker},
};
use sdmmc_async::testing::{FileSpec, RamCard, fat32_image};

mod cadence;

fn ready<T>(task: impl Future<Output = T>) -> T {
    let Poll::Ready(value) = pin!(task).poll(&mut Context::from_waker(Waker::noop())) else {
        panic!("RAM drive stalled")
    };
    value
}

impl Disk for RamCard {
    async fn barrier(&mut self) -> Result<()> {
        Ok(())
    }
}

// Simulate loss of confirmation after a successful physical write and
// failure of the cache barrier on either side of the first file edit.
struct Unreliable {
    card: RamCard,
    barriers: usize,
    fault: Fault,
}

#[derive(Clone, Copy)]
enum Fault {
    Barrier(usize),
    WriteAcknowledgement,
    Suspend,
}

impl BlockDevice for Unreliable {
    type Error = ();

    async fn read_block(&mut self, block: u32, data: &mut Sector) -> core::result::Result<(), ()> {
        self.card.read_block(block, data).await.unwrap();
        Ok(())
    }

    async fn num_blocks(&mut self) -> core::result::Result<u32, ()> {
        Ok(self.card.num_blocks().await.unwrap())
    }
}

impl BlockWrite for Unreliable {
    async fn write_block(&mut self, block: u32, data: &Sector) -> core::result::Result<(), ()> {
        self.card.write_block(block, data).await.unwrap();
        match self.fault {
            Fault::WriteAcknowledgement => Err(()),
            Fault::Suspend => core::future::pending().await,
            Fault::Barrier(_) => Ok(()),
        }
    }
}

impl Disk for Unreliable {
    async fn barrier(&mut self) -> Result<()> {
        self.barriers += 1;
        if matches!(self.fault, Fault::Barrier(n) if n == self.barriers) {
            return Err("Cache flush failed");
        }
        Ok(())
    }
}

#[test]
fn uncertain_writes_and_failed_barriers_stop_before_the_next_edit() {
    let mut drive = Unreliable {
        card: scratch(),
        barriers: 0,
        fault: Fault::Barrier(1),
    };
    assert_eq!(ready(probe(&mut drive)), Err("Cache flush failed"));
    assert_eq!(drive.card.writes(), 0);
    drive.barriers = 0;
    drive.fault = Fault::Barrier(2);
    assert_eq!(ready(probe(&mut drive)), Err("Cache flush failed"));
    assert_eq!(drive.barriers, 2);
    let mut volume = ready(mount(&mut drive.card)).unwrap();
    assert_eq!(ready(volume.open_file(PROBE)).unwrap().size(), 512);
    drive = Unreliable {
        card: scratch(),
        barriers: 0,
        fault: Fault::WriteAcknowledgement,
    };
    assert!(ready(probe(&mut drive)).is_err());
    assert_eq!(drive.card.writes(), 1);
    assert_eq!(drive.barriers, 1);
    check_other_files(&mut drive.card);
}

fn marker(data: &[u8]) -> FileSpec<'_> {
    FileSpec {
        name: MARKER,
        short: "FM1WRITETXT",
        long: false,
        data,
    }
}

fn scratch() -> RamCard {
    RamCard::new(fat32_image(
        true,
        &[
            marker(CONTENTS),
            FileSpec {
                name: "KEEP.TXT",
                short: "KEEP    TXT",
                long: false,
                data: b"unrelated",
            },
        ],
    ))
}

fn check_other_files(card: &mut RamCard) {
    let mut volume = ready(mount(card)).unwrap();
    for (name, expected) in [(MARKER, CONTENTS), ("KEEP.TXT", b"unrelated".as_slice())] {
        let mut file = ready(volume.open_file(name)).unwrap();
        let mut buf = [0; 32];
        let n = ready(volume.read_file(&mut file, &mut buf)).unwrap();
        assert_eq!(&buf[..n], expected);
    }
}

// Run the board's renderer and PCM conversion, supplying one DAC half
// on demand so no hardware clock or speaker is needed.
fn render(card: &mut impl Disk, limit: u32) -> Result<u32> {
    render_prefix(card, limit, limit)
}

fn render_prefix(card: &mut impl Disk, capacity: u32, limit: u32) -> Result<u32> {
    render_plan(card, Plan::Allocate(capacity), limit)
}

fn render_plan(card: &mut impl Disk, plan: Plan, limit: u32) -> Result<u32> {
    let mut queue = Queue::new();
    let capture = Capture::new(&mut queue);
    let mut tones = Tones::default();
    let mut count = 0;
    ready(record(
        card,
        &mut Stats::default(),
        &mut Run::new(),
        plan,
        || {
            if count == limit {
                capture.stop.set(true);
            } else {
                let mut block = [[0; 2]; 128];
                tones.render(&mut block, None, |frames| {
                    capture.push(frames).unwrap();
                    frames.len()
                });
                assert_eq!(block, [[0; 2]; 128]);
                count += 1;
            }
            capture.receive()
        },
    ))
}

#[test]
fn no_writes_without_the_exact_marker_and_free_names() {
    assert_eq!(include_bytes!("../../../FM1WRITE.TXT"), CONTENTS);
    for files in [
        vec![],
        vec![marker(b"")],
        vec![marker(b"FM-1 scratch drive!")],
        vec![
            marker(CONTENTS),
            FileSpec {
                name: PROBE,
                short: "FM1TEST BIN",
                long: false,
                data: b"keep",
            },
        ],
        vec![
            marker(CONTENTS),
            FileSpec {
                name: TAKE,
                short: "FM1TAKE WAV",
                long: false,
                data: &[7; 1024],
            },
        ],
    ] {
        let mut card = RamCard::new(fat32_image(false, &files));
        assert!(ready(probe(&mut card)).is_err());
        assert!(render(&mut card, 1).is_err());
        assert!(ready(finish(&mut card, 1)).is_err());
        assert_eq!(card.writes(), 0);
    }
}

#[test]
fn create_append_remove_and_recover_a_short_take_after_reconnect() {
    let mut card = scratch();
    ready(probe(&mut card)).unwrap();
    assert_eq!(ready(inspect(&mut card)), Ok(State::Fresh));
    // The first board overrun left 195,072 bytes. One sector is the
    // header, leaving 380 blocks or 48,640 stereo frames.
    const PREFIX: u32 = (195_072 / 512) - 1;
    assert_eq!(render_prefix(&mut card, PREFIX + 10, PREFIX), Ok(PREFIX));
    let mut reboot = RamCard::new(card.into_image());
    assert_eq!(ready(inspect(&mut reboot)), Ok(State::Pending(PREFIX)));
    assert!(ready(finish(&mut reboot, PREFIX + 1)).is_err());
    assert_eq!(reboot.writes(), 0);
    ready(finish(&mut reboot, PREFIX)).unwrap();
    let mut reboot = RamCard::new(reboot.into_image());
    assert_eq!(ready(inspect(&mut reboot)), Ok(State::Complete(PREFIX)));
    assert!(ready(probe(&mut reboot)).is_err());
    assert_eq!(reboot.writes(), 0);
    check_other_files(&mut reboot);
}

// Keep only occupied sectors so the full-length test can use realistic
// MBR volumes and FAT32 cluster counts without allocating a whole stick.
struct Sparse {
    blocks: u32,
    sectors: std::collections::BTreeMap<u32, Sector>,
    writes: usize,
}

impl Sparse {
    fn blank(blocks: u32, per_cluster: u8) -> Self {
        // Each FAT sector holds 128 entries. Counting the entire
        // partition as data gives a conservative upper bound.
        let fat_size = ((blocks - 2048) / u32::from(per_cluster) + 2).div_ceil(128);
        Self::with_fat_size(blocks, per_cluster, fat_size)
    }

    fn with_fat_size(blocks: u32, per_cluster: u8, fat_size: u32) -> Self {
        let mut sectors = std::collections::BTreeMap::new();
        let template = fat32_image(true, &[]);
        let mut mbr: Sector = template[..512].try_into().unwrap();
        let start = 2048u32;
        let len = blocks - start;
        mbr[454..458].copy_from_slice(&start.to_le_bytes());
        mbr[458..462].copy_from_slice(&len.to_le_bytes());
        sectors.insert(0, mbr);

        // The template has 32 sectors before the partition and 32
        // reserved sectors.
        let mut boot: Sector = template[32 * 512..33 * 512].try_into().unwrap();
        boot[13] = per_cluster;
        boot[28..32].copy_from_slice(&start.to_le_bytes());
        boot[32..36].copy_from_slice(&len.to_le_bytes());
        boot[36..40].copy_from_slice(&fat_size.to_le_bytes());
        sectors.insert(start, boot);
        sectors.insert(start + 6, boot);
        let fat: Sector = template[64 * 512..65 * 512].try_into().unwrap();
        sectors.insert(start + 32, fat);
        sectors.insert(start + 32 + fat_size, fat);
        Self {
            blocks,
            sectors,
            writes: 0,
        }
    }
}

impl BlockDevice for Sparse {
    type Error = ();

    async fn num_blocks(&mut self) -> core::result::Result<u32, ()> {
        Ok(self.blocks)
    }

    async fn read_block(&mut self, block: u32, data: &mut Sector) -> core::result::Result<(), ()> {
        assert!(block < self.blocks);
        *data = self.sectors.get(&block).copied().unwrap_or([0; 512]);
        Ok(())
    }
}

impl BlockWrite for Sparse {
    async fn write_block(&mut self, block: u32, data: &Sector) -> core::result::Result<(), ()> {
        assert!((2048..self.blocks).contains(&block));
        self.writes += 1;
        self.sectors.insert(block, *data);
        Ok(())
    }
}

impl Disk for Sparse {
    async fn barrier(&mut self) -> Result<()> {
        Ok(())
    }
}

fn marked_stick() -> Sparse {
    let mut card = Sparse::with_fat_size(31_266_816, 16, 15_252);
    let mut volume = ready(mount(&mut card)).unwrap();
    let mut marker = ready(volume.create_file(MARKER)).unwrap();
    ready(write(&mut volume, &mut marker, CONTENTS)).unwrap();
    ready(publish(volume, &mut marker)).unwrap();
    card
}

#[test]
fn approved_blank_cannot_turn_into_a_create_or_overwrite_dirty_audio() {
    let mut card = marked_stick();
    let before = card.writes;
    assert_eq!(
        render_plan(&mut card, Plan::Prepared, SECTORS),
        Err("Scratch check failed")
    );
    assert_eq!(card.writes, before);
    ready(reserve(&mut card, SECTORS)).unwrap();
    assert_eq!(ready(inspect(&mut card)), Ok(State::Prepared));
    let before = card.writes;
    assert_eq!(render(&mut card, SECTORS), Err("Scratch check failed"));
    assert_eq!(card.writes, before);

    // Change only the very last byte between the prompt and confirmation.
    // The second inspection must fail before the first write or DAC block.
    let mut volume = ready(mount(&mut card)).unwrap();
    let mut file = ready(volume.open_file(TAKE)).unwrap();
    ready(volume.seek(&mut file, length(SECTORS) - 1)).unwrap();
    ready(write(&mut volume, &mut file, &[1])).unwrap();
    ready(publish(volume, &mut file)).unwrap();
    let before = card.writes;
    assert_eq!(
        ready(record(
            &mut card,
            &mut Stats::default(),
            &mut Run::new(),
            Plan::Prepared,
            || panic!("unexpected DAC request")
        )),
        Err("PCM mismatch")
    );
    assert_eq!(card.writes, before);
}

#[test]
fn prepared_capture_verifies_all_frames_and_never_reuses_a_completed_file() {
    let mut card = marked_stick();
    ready(reserve(&mut card, SECTORS)).unwrap();
    let before = card.writes;
    assert_eq!(
        render_plan(&mut card, Plan::Prepared, 0),
        Err("Empty recording")
    );
    assert_eq!(card.writes, before);
    assert_eq!(ready(inspect(&mut card)), Ok(State::Prepared));
    assert_eq!(render_plan(&mut card, Plan::Prepared, SECTORS), Ok(SECTORS));
    ready(finish(&mut card, SECTORS)).unwrap();
    let mut reboot = Sparse { writes: 0, ..card };
    assert_eq!(ready(inspect(&mut reboot)), Ok(State::Complete(SECTORS)));
    assert_eq!(
        render_plan(&mut reboot, Plan::Prepared, SECTORS),
        Err("Scratch check failed")
    );
    assert_eq!(reboot.writes, 0);
}

#[test]
fn prepared_stop_preserves_the_extent_until_confirmed_recovery() {
    let mut card = marked_stick();
    ready(reserve(&mut card, SECTORS)).unwrap();
    assert_eq!(render_plan(&mut card, Plan::Prepared, 125), Ok(125));
    assert_eq!(ready(inspect(&mut card)), Ok(State::Pending(125)));
    {
        let mut volume = ready(mount(&mut card)).unwrap();
        assert_eq!(
            ready(volume.open_file(TAKE)).unwrap().size(),
            length(SECTORS)
        );
    }
    ready(finish(&mut card, 125)).unwrap();
    assert_eq!(ready(inspect(&mut card)), Ok(State::Complete(125)));
}

#[test]
fn a_run_without_its_original_lba_cannot_write() {
    let mut card = marked_stick();
    let before = card.writes;
    let mut stats = Stats::default();
    let mut run = Run::new();
    run.push([42; 512]).unwrap();
    let mut disk = batch::Batch::new(&mut card, &mut stats, &mut run);
    assert!(ready(disk.write_block(1, &[0; 512])).is_err());
    assert!(ready(disk.barrier()).is_err());
    assert_eq!(card.writes, before);
}

#[test]
fn full_length_stereo_take_survives_remount() {
    // Use 4 KiB clusters on a small volume, 8 KiB on a 16 GB stick,
    // and 32 KiB on 128 GB and 512 GB drives. Sizes count sectors.
    for (blocks, cluster) in [
        (646_484, 8),
        (31_264_768 + 2048, 16),
        (250_000_000, 64),
        (1_000_000_000, 64),
    ] {
        round_trip(Sparse::blank(blocks, cluster));
    }
}

fn round_trip(mut card: Sparse) {
    let mut volume = ready(mount(&mut card)).unwrap();
    let mut file = ready(volume.create_file(MARKER)).unwrap();
    ready(write(&mut volume, &mut file, CONTENTS)).unwrap();
    ready(publish(volume, &mut file)).unwrap();
    ready(probe(&mut card)).unwrap();
    assert_eq!(render(&mut card, SECTORS), Ok(SECTORS));
    ready(finish(&mut card, SECTORS)).unwrap();
    let mut reboot = Sparse { writes: 0, ..card };
    assert_eq!(ready(inspect(&mut reboot)), Ok(State::Complete(SECTORS)));
    assert_eq!(reboot.writes, 0);
    let mut volume = ready(mount(&mut reboot)).unwrap();
    let mut take = ready(volume.open_file(TAKE)).unwrap();
    assert_eq!(take.size(), 2_097_664);
    let mut h = [0; 512];
    ready(read(&mut volume, &mut take, &mut h)).unwrap();
    assert_eq!(&h[0..4], b"RIFF");
    assert_eq!(&h[4..8], &2_097_656u32.to_le_bytes());
    assert_eq!(&h[24..28], &44100u32.to_le_bytes());
    assert_eq!(&h[504..508], b"data");
    assert_eq!(&h[508..], &2_097_152u32.to_le_bytes());
}

#[test]
fn run_boundaries_preserve_order_and_update_cached_reads() {
    let mut drive = Sparse::blank(31_264_768 + 2048, 16);
    let mut stats = Stats::default();
    let mut data = [0; 512];
    {
        let mut run = Run::new();
        let mut disk = batch::Batch::new(&mut drive, &mut stats, &mut run);
        ready(disk.read_block(9000, &mut data)).unwrap();
        assert_eq!(data, [0; 512]);
        // Fill a run, start a partial run, jump to another extent, then
        // overwrite a sector near the middle of the original extent.
        for i in 0..batch::RUN as u32 + 3 {
            ready(disk.write_block(8998 + i, &[i as u8; 512])).unwrap();
        }
        ready(disk.write_block(10000, &[42; 512])).unwrap();
        ready(disk.read_block(9000, &mut data)).unwrap();
        assert_eq!(data, [2; 512]);
        ready(disk.write_block(9000, &[91; 512])).unwrap();
        ready(disk.read_block(9000, &mut data)).unwrap();
        assert_eq!(data, [91; 512]);
        ready(disk.write_block(10001, &[64; 512])).unwrap();
        ready(disk.barrier()).unwrap();
    }
    assert_eq!((stats.writes, stats.grouped, stats.reads), (5, 2, 1));
    assert_eq!(drive.writes, batch::RUN + 6);
    assert_eq!(drive.sectors[&9000], [91; 512]);
    let last = 8998 + batch::RUN as u32 + 2;
    assert_eq!(drive.sectors[&last], [batch::RUN as u8 + 2; 512]);
    assert_eq!(drive.sectors[&10000], [42; 512]);
    assert_eq!(drive.sectors[&10001], [64; 512]);
    assert!(!drive.sectors.contains_key(&(last + 1)));
}

#[test]
fn cached_links_can_join_runs_but_pending_data_supersedes_the_cache() {
    let mut drive = Sparse::blank(31_266_816, 16);
    let mut stats = Stats::default();
    let mut data = [0; 512];
    {
        let mut run = Run::new();
        let mut disk = batch::Batch::new(&mut drive, &mut stats, &mut run);
        ready(disk.read_block(2200, &mut data)).unwrap();
        ready(disk.read_block(41000, &mut data)).unwrap();
        ready(disk.write_block(41000, &[42; 512])).unwrap();
        ready(disk.read_block(2200, &mut data)).unwrap();
        ready(disk.write_block(41001, &[9; 512])).unwrap();
        ready(disk.read_block(41000, &mut data)).unwrap();
        assert_eq!(data, [42; 512]);
        ready(disk.barrier()).unwrap();
    }
    assert_eq!((stats.writes, stats.grouped, stats.reads), (1, 1, 2));
}

#[test]
fn lost_or_cancelled_run_must_not_replay_or_serve_a_stale_sector() {
    for fault in [Fault::WriteAcknowledgement, Fault::Suspend] {
        let mut drive = Unreliable {
            card: scratch(),
            barriers: 0,
            fault,
        };
        let mut stats = Stats::default();
        {
            let mut run = Run::new();
            let mut disk = batch::Batch::new(&mut drive, &mut stats, &mut run);
            let mut data = [0; 512];
            ready(disk.read_block(100, &mut data)).unwrap();
            ready(disk.write_block(100, &[1; 512])).unwrap();
            ready(disk.write_block(101, &[2; 512])).unwrap();
            {
                let mut flush = pin!(disk.barrier());
                let state = flush.as_mut().poll(&mut Context::from_waker(Waker::noop()));
                assert!(matches!(
                    (fault, state),
                    (Fault::Suspend, Poll::Pending)
                        | (Fault::WriteAcknowledgement, Poll::Ready(Err(_)))
                ));
            }
            assert!(ready(disk.read_block(100, &mut data)).is_err());
            assert!(ready(disk.write_block(102, &[3; 512])).is_err());
            assert!(ready(disk.barrier()).is_err());
        }
        assert_eq!(stats.writes, 0);
        assert_eq!(drive.card.writes(), 1);
        assert_eq!(drive.barriers, 0);
    }
}

#[test]
fn audio_failure_discards_empty_take_or_preserves_verified_prefix() {
    let mut card = scratch();
    let problem = "Audio clock gap";
    assert_eq!(
        ready(record(
            &mut card,
            &mut Stats::default(),
            &mut Run::new(),
            Plan::Allocate(10),
            || Poll::Ready(Err(problem))
        )),
        Err(problem)
    );
    assert_eq!(ready(inspect(&mut card)), Ok(State::Fresh));
    let mut audio = [[0; 2]; 128];
    let mut queue = Queue::new();
    let capture = Capture::new(&mut queue);
    Tones::default().render(&mut audio, None, |frames| {
        capture.push(frames).unwrap();
        frames.len()
    });
    assert_eq!(
        ready(record(
            &mut card,
            &mut Stats::default(),
            &mut Run::new(),
            Plan::Allocate(10),
            || {
                match capture.receive() {
                    Poll::Pending => Poll::Ready(Err(problem)),
                    data => data,
                }
            }
        )),
        Err(problem)
    );
    let mut card = RamCard::new(card.into_image());
    assert_eq!(ready(inspect(&mut card)), Ok(State::Pending(1)));
    ready(finish(&mut card, 1)).unwrap();
    check_other_files(&mut card);
}

#[test]
fn refused_recovery_preserves_unrecognized_pcm() {
    let mut card = scratch();
    render(&mut card, 2).unwrap();
    let mut volume = ready(mount(&mut card)).unwrap();
    let mut file = ready(volume.open_file(TAKE)).unwrap();
    ready(volume.seek(&mut file, 716)).unwrap();
    ready(write(&mut volume, &mut file, &[0x55])).unwrap();
    ready(publish(volume, &mut file)).unwrap();
    let n = card.writes();
    assert_eq!(ready(inspect(&mut card)), Err("PCM mismatch"));
    assert!(ready(finish(&mut card, 2)).is_err());
    assert_eq!(card.writes(), n);
}

#[test]
fn failed_allocation_or_flush_never_starts_capture() {
    let mut full = scratch();
    let mut stats = Stats::default();
    assert_eq!(
        ready(record(
            &mut full,
            &mut stats,
            &mut Run::new(),
            Plan::Allocate(SECTORS),
            || panic!("no space")
        )),
        Err("Disk full")
    );
    assert_eq!(stats.sectors, 0);
    check_other_files(&mut full);

    let mut drive = Unreliable {
        card: scratch(),
        barriers: 0,
        fault: Fault::Barrier(1),
    };
    assert_eq!(
        ready(record(
            &mut drive,
            &mut stats,
            &mut Run::new(),
            Plan::Allocate(8),
            || panic!("unflushed reservation")
        )),
        Err("Cache flush failed")
    );
    assert_eq!(drive.barriers, 1);
    assert_eq!(stats.sectors, 0);
    assert_eq!(ready(inspect(&mut drive.card)), Err("Empty prepared WAV"));
    check_other_files(&mut drive.card);
}

#[test]
fn recovery_never_trims_a_gap_or_an_old_take_with_a_zero_tail() {
    for (signature, silent) in [(reserved_header(), 1), (header(0), 2), (header(3), 2)] {
        let mut card = scratch();
        render(&mut card, 3).unwrap();
        let mut volume = ready(mount(&mut card)).unwrap();
        let mut take = ready(volume.open_file(TAKE)).unwrap();
        ready(write(&mut volume, &mut take, &signature)).unwrap();
        ready(volume.seek(&mut take, length(silent))).unwrap();
        ready(write(&mut volume, &mut take, &[0; 512])).unwrap();
        ready(publish(volume, &mut take)).unwrap();
        let writes = card.writes();
        assert_eq!(ready(inspect(&mut card)), Err("PCM mismatch"));
        assert!(ready(finish(&mut card, silent)).is_err());
        assert_eq!(card.writes(), writes);
    }
}

#[test]
fn every_whole_sector_cut_during_file_operations_preserves_other_files() {
    let mut normal = scratch();
    ready(probe(&mut normal)).unwrap();
    for cut in 0..=normal.writes() {
        let mut card = scratch();
        card.lose_power_after(cut);
        let _ = ready(probe(&mut card));
        let mut reboot = RamCard::new(card.into_image());
        check_other_files(&mut reboot);
        // A leftover probe must prevent a new run, even with a valid marker.
        if ready(inspect(&mut reboot)).is_err() {
            assert!(ready(probe(&mut reboot)).is_err());
            assert_eq!(reboot.writes(), 0);
        }
    }
}

#[test]
fn every_sector_cut_across_reservation_capture_and_header_commit() {
    // Cut before and after each ordered whole-sector write, including
    // individual sectors in a run. This does not model torn flash pages.
    let limit = batch::RUN as u32 + 1;
    let mut normal = scratch();
    render(&mut normal, limit).unwrap();
    ready(finish(&mut normal, limit)).unwrap();
    let mut salvaged = false;
    for cut in 0..=normal.writes() {
        let mut card = scratch();
        card.lose_power_after(cut);
        if render(&mut card, limit).is_ok() {
            let _ = ready(finish(&mut card, limit));
        }
        let mut reboot = RamCard::new(card.into_image());
        check_other_files(&mut reboot);
        match ready(inspect(&mut reboot)) {
            Ok(State::Pending(n)) => {
                assert!((1..=limit).contains(&n));
                ready(finish(&mut reboot, n)).unwrap();
                assert_eq!(ready(inspect(&mut reboot)), Ok(State::Complete(n)));
                salvaged |= n < limit;
            }
            Ok(State::Complete(n)) => assert_eq!(n, limit),
            Ok(State::Fresh) | Err("Check FM1TAKE.WAV" | "Empty prepared WAV") => {}
            state => panic!("unexpected state at {cut}: {state:?}"),
        }
    }
    assert!(salvaged);
}

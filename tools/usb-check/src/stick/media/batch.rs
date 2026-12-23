//! A small RAM disk overlay scoped to one recording. The FAT driver
//! addresses individual sectors. Keep their order and group only adjacent
//! LBAs into a single WRITE(10). Flush before physical reads and barriers.
//! Dropping this private overlay discards unpublished work. Only a completed
//! barrier permits the caller to report a saved take.
#![forbid(unsafe_code)]

use super::{BlockDevice, BlockWrite, Disk, Result, Sector};
use fm1::time::{Timers, cycles};
use heapless::Vec;

// One 32 KiB run covers 64 x 128 / 44100 s, about 186 ms of audio.
// A discontinuity, a read miss, or a flush can end a run earlier.
pub(super) const RUN: usize = 64;
pub(crate) type Run = Vec<Sector, RUN>;

#[derive(Default)]
pub struct Stats {
    pub prepare_ms: u32,
    pub prepare_writes: u32,
    pub prepare_max: u32,
    pub sectors: u32,
    pub writes: u32,
    pub grouped: u32,
    pub reads: u32,
    pub longest: u32,
    pub ms: u32,
}

impl Stats {
    fn observe(&mut self, start: u32) {
        let ticks = cycles().wrapping_sub(start);
        self.longest = self.longest.max(ticks.div_ceil(Timers::CRYSTAL_HZ / 1000));
    }
}

pub(super) struct Batch<'a, D> {
    disk: &'a mut D,
    stats: &'a mut Stats,
    first: u32,
    pending: &'a mut Run,
    // The allocator alternates between two FAT copies, the directory,
    // and FSInfo. Retain only sectors that were actually read. A stream
    // of PCM writes must not evict the allocation tables.
    recent: [Option<(u32, Sector)>; 4],
    replace: usize,
    ready: bool,
}

impl<'a, D: Disk> Batch<'a, D> {
    pub(super) fn new(disk: &'a mut D, stats: &'a mut Stats, pending: &'a mut Run) -> Self {
        // Reborrow only after a successful drain. The first LBA belonged
        // to the previous batch, so a leftover run must never be replayed.
        let ready = pending.is_empty();
        Self {
            disk,
            stats,
            first: 0,
            pending,
            recent: [None; 4],
            replace: 0,
            ready,
        }
    }

    async fn drain(&mut self) -> core::result::Result<(), ()> {
        if !self.ready {
            return Err(());
        }
        if self.pending.is_empty() {
            return Ok(());
        }

        // A lost completion can mean that the whole run reached the
        // medium. Invalidate before the await and never replay that run.
        self.ready = false;
        let start = cycles();
        let result = self.disk.write_run(self.first, self.pending).await;
        self.stats.observe(start);
        result.map_err(|_| ())?;
        self.stats.writes += 1;
        self.stats.grouped += u32::from(self.pending.len() > 1);

        // No read can run concurrently. Replace matching cached sectors
        // only after the complete command succeeds, before permitting reads.
        for (lba, data) in self.recent.iter_mut().flatten() {
            if let Some(offset) = lba.checked_sub(self.first)
                && let Some(written) = self.pending.get(offset as usize)
            {
                *data = *written;
            }
        }
        self.pending.clear();
        self.ready = true;
        Ok(())
    }
}

impl<D: Disk> BlockDevice for Batch<'_, D> {
    type Error = ();

    async fn num_blocks(&mut self) -> core::result::Result<u32, ()> {
        if !self.ready {
            return Err(());
        }
        self.ready = false;
        let blocks = self.disk.num_blocks().await.map_err(|_| ())?;
        self.ready = true;
        Ok(blocks)
    }

    async fn read_block(&mut self, lba: u32, dst: &mut Sector) -> core::result::Result<(), ()> {
        if !self.ready {
            return Err(());
        }
        // The FAT reader follows a link at each cluster boundary. A
        // cached link outside the pending write needs no I/O and lets
        // one contiguous run span several clusters. Never return the
        // previous contents of a sector in the pending run.
        let overlaps = lba
            .checked_sub(self.first)
            .is_some_and(|i| (i as usize) < self.pending.len());
        if overlaps {
            self.drain().await?;
        }
        for (key, data) in self.recent.iter().flatten() {
            if *key == lba {
                *dst = *data;
                return Ok(());
            }
        }
        if !overlaps {
            self.drain().await?;
        }

        self.ready = false;
        let start = cycles();
        let result = self.disk.read_block(lba, dst).await;
        self.stats.observe(start);
        result.map_err(|_| ())?;
        self.stats.reads += 1;
        self.recent[self.replace] = Some((lba, *dst));
        self.replace = (self.replace + 1) % self.recent.len();
        self.ready = true;
        Ok(())
    }
}

impl<D: Disk> BlockWrite for Batch<'_, D> {
    async fn write_block(&mut self, lba: u32, src: &Sector) -> core::result::Result<(), ()> {
        if !self.ready {
            return Err(());
        }
        if self.first.checked_add(self.pending.len() as u32) != Some(lba) {
            self.drain().await?;
        }
        if self.pending.is_empty() {
            self.first = lba;
        }
        self.pending.push(*src).map_err(|_| ())?;
        if self.pending.is_full() {
            self.drain().await?;
        }
        Ok(())
    }
}

impl<D: Disk> Disk for Batch<'_, D> {
    async fn barrier(&mut self) -> Result<()> {
        self.drain().await.map_err(|_| "Run write failed")?;
        self.ready = false;
        self.disk.barrier().await?;
        self.ready = true;
        Ok(())
    }
}

//! Time raw reads and browser cache misses at the block device boundary.
//! Keep this state outside the FAT volume so even a failed mount has a report.

use super::stress::{Sector, Stats};
use fm1::{
    time::{Timers, cycles, ticks},
    usb_host::{Diagnostics, Error},
};
use fm1_fat32::{BlockDevice, usb::Drive};

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Report {
    pub single: Stats,
    pub bulk: Stats,
    pub browser: Stats,
    pub transport: Diagnostics,
    pub lba: u32,
    pub sectors: u32,
    pub elapsed: u32,
    pub gap_ms: u32,
    pub verified: u32,
}

pub(super) struct Monitor<'a, 'd, 'h> {
    disk: Drive<'a, 'd, 'h>,
    last_finish: u32,
    pub blocks: u32,
    pub report: Report,
}

impl<'a, 'd, 'h> Monitor<'a, 'd, 'h> {
    pub fn new(disk: Drive<'a, 'd, 'h>) -> Self {
        Self {
            blocks: disk.blocks(),
            report: Report {
                transport: disk.diagnostics(),
                ..Report::default()
            },
            disk,
            last_finish: ticks(),
        }
    }

    fn start(&mut self) -> u32 {
        // The drive may have been idle for minutes. Use the 100 Hz clock
        // for the interval between requests, including a user pause.
        self.report.gap_ms = ticks()
            .wrapping_sub(self.last_finish)
            .saturating_mul(1000 / Timers::TICK_HZ);
        cycles()
    }

    fn finish(&mut self, start: u32, lba: u32, sectors: u32) {
        // TIMER4 wraps in about 179 s. Each sample spans one bounded
        // 512-byte or 4 KiB request, never a pause or a whole test run.
        self.report.elapsed = cycles().wrapping_sub(start);
        self.last_finish = ticks();
        self.report.lba = lba;
        self.report.sectors = sectors;
        self.report.transport = self.disk.diagnostics();
    }

    pub async fn read(&mut self, lba: u32, dst: &mut [Sector]) -> Result<(), Error> {
        let sectors = u32::try_from(dst.len()).expect("one or eight sectors");
        let start = self.start();
        let result = self.disk.read(lba, dst).await;
        self.finish(start, lba, sectors);
        result?;
        let stats = if sectors == 1 {
            &mut self.report.single
        } else {
            &mut self.report.bulk
        };
        stats.record(sectors, self.report.elapsed);
        Ok(())
    }
}

impl BlockDevice for Monitor<'_, '_, '_> {
    type Error = Error;

    async fn read_block(&mut self, lba: u32, dst: &mut Sector) -> Result<(), Error> {
        let start = self.start();
        let result = self.disk.read_block(lba, dst).await;
        self.finish(start, lba, 1);
        result?;
        self.report.browser.record(1, self.report.elapsed);
        Ok(())
    }

    async fn num_blocks(&mut self) -> Result<u32, Error> {
        Ok(self.blocks)
    }
}

//! Read the same aligned 4 KiB twice through different SCSI request sizes.
//! Swap which size reads first, so neither size always gets a warm cache.
//! Only the I/O interval counts towards the rate. Screens and comparisons
//! run between requests. A group counts as verified only after a byte match.

#![forbid(unsafe_code)]

use fm1::{time::Timers, usb_host::Error};
use fm1_fat32::BLOCK_SIZE;

pub(super) type Sector = [u8; BLOCK_SIZE];
pub(super) type Group = [Sector; 8];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Stats {
    pub reads: u32,
    pub worst: u32,
    cycles: u64,
    sectors: u64,
}

impl Stats {
    pub fn record(&mut self, sectors: u32, elapsed: u32) {
        self.reads = self.reads.saturating_add(1);
        self.worst = self.worst.max(elapsed);
        self.cycles = self.cycles.saturating_add(u64::from(elapsed));
        self.sectors = self.sectors.saturating_add(u64::from(sectors));
    }

    pub fn kib_per_second(self) -> u64 {
        // Each sector contributes half a KiB. Divide their combined size
        // by total seconds (cycles / crystal Hz), rounding only at the end.
        self.sectors
            .saturating_mul(u64::from(Timers::CRYSTAL_HZ / 2))
            .checked_div(self.cycles)
            .unwrap_or(0)
    }
}

pub(super) fn micros(cycles: u32) -> u32 {
    cycles / (Timers::CRYSTAL_HZ / 1_000_000)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Fault {
    Usb(Error),
    Mismatch { lba: u32, byte: u16 },
}

#[derive(Debug, Default)]
pub(super) struct Pass {
    pub verified: u32,
    index: u32,
}

impl Pass {
    fn base(&self, groups: u32) -> u32 {
        // Alternate the ends of the disk to exercise non-contiguous
        // reads. Pair k visits groups k and N - 1 - k. Stop at N visits
        // so the middle group of an odd-sized range appears only once.
        let pair = self.index / 2;
        let group = if self.index.is_multiple_of(2) {
            pair
        } else {
            groups.wrapping_sub(1).wrapping_sub(pair)
        };
        group << 3
    }

    /// Use one pass per attachment. Ignore a final partial group.
    pub async fn check(
        &mut self,
        blocks: u32,
        [single, bulk]: &mut [Group; 2],
        mut read: impl AsyncFnMut(u32, &mut [Sector]) -> Result<(), Error>,
    ) -> Result<(), Fault> {
        let groups = blocks / 8;
        if self.index >= groups {
            return Err(Fault::Usb(Error::Unsupported));
        }
        let start = self.base(groups);
        let bulk_first = !self.verified.is_multiple_of(2);
        if bulk_first {
            read(start, bulk).await.map_err(Fault::Usb)?;
        }
        for (lba, sector) in (start..).zip(single.iter_mut()) {
            read(lba, core::slice::from_mut(sector))
                .await
                .map_err(Fault::Usb)?;
        }
        if !bulk_first {
            read(start, bulk).await.map_err(Fault::Usb)?;
        }

        // Both transfers completed with a valid status. Neither is an
        // oracle, so identify the first disagreement without exposing data.
        if single != bulk {
            for (lba, (a, b)) in (start..).zip(single.iter().zip(bulk.iter())) {
                if let Some(byte) = a.iter().zip(b).position(|(x, y)| x != y) {
                    return Err(Fault::Mismatch {
                        lba,
                        byte: u16::try_from(byte).expect("byte within a sector"),
                    });
                }
            }
        }
        self.verified = self.verified.saturating_add(1);
        self.index = self.index.wrapping_add(1);
        if self.index == groups {
            self.index = 0;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::task::{Context, Poll, Waker};

    fn ready<T>(task: impl Future<Output = T>) -> T {
        let Poll::Ready(value) =
            core::pin::pin!(task).poll(&mut Context::from_waker(Waker::noop()))
        else {
            unreachable!("simulated disk completes immediately")
        };
        value
    }

    #[test]
    fn rate_uses_total_read_time_and_handles_timer_rollover() {
        let mut stats = Stats::default();
        assert_eq!(stats.kib_per_second(), 0);
        stats.record(1, 12_000_u32.wrapping_sub(u32::MAX - 11_999));
        stats.record(8, 48_000);
        assert_eq!(stats.reads, 2);
        assert_eq!(stats.kib_per_second(), 1500);
        assert_eq!(micros(stats.worst), 2000);
    }

    #[test]
    fn covers_both_ends_and_wraps_without_reading_past_capacity() {
        let mut pass = Pass::default();
        let mut data = [[[0; 512]; 8]; 2];
        for (round, first) in [0, 32, 8, 24, 16, 0].into_iter().enumerate() {
            let mut calls = Vec::new();
            ready(pass.check(43, &mut data, async |lba, dst| {
                calls.push((lba, dst.len()));
                for (address, sector) in (lba..).zip(dst) {
                    sector.fill(address.to_le_bytes()[0]);
                }
                Ok(())
            }))
            .expect("all sectors identical");
            assert_eq!(calls.len(), 9);
            assert_eq!(
                calls.remove(if round.is_multiple_of(2) { 8 } else { 0 }),
                (first, 8)
            );
            assert!(
                calls
                    .into_iter()
                    .eq((first..).take(8).map(|addr| (addr, 1)))
            );
        }
        assert_eq!(pass.verified, 6);
        assert_eq!(
            ready(pass.check(7, &mut data, async |_, _| unreachable!())),
            Err(Fault::Usb(Error::Unsupported))
        );
        let last = Pass {
            index: 1,
            ..Pass::default()
        }
        .base(u32::MAX / 8);
        assert_eq!(last, u32::MAX - 15);
    }

    #[test]
    fn failed_or_inconsistent_reads_do_not_advance() {
        let mut pass = Pass::default();
        let mut data = [[[0; 512]; 8]; 2];
        let mut calls = 0;
        let fault = ready(pass.check(16, &mut data, async |_, _| {
            calls += 1;
            Err(Error::Disconnected)
        }));
        assert_eq!(fault, Err(Fault::Usb(Error::Disconnected)));
        assert_eq!(calls, 1);
        let mismatch = ready(pass.check(16, &mut data, async |_, dst| {
            if dst.len() > 1 {
                dst[7][511] = 1;
            }
            Ok(())
        }));
        assert_eq!(mismatch, Err(Fault::Mismatch { lba: 7, byte: 511 }));
        assert_eq!(pass.verified, 0);
        assert_eq!(pass.index, 0);
    }
}

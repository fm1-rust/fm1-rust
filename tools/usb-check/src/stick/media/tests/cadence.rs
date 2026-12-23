//! Compare the two writers against the same synthetic command cost.
//! The original RAM test produced a sector only after the preceding
//! write completed, so it could never detect an overrun.
use super::*;
use core::cell::Cell;

struct Timed<'a> {
    card: Sparse,
    us: &'a Cell<u64>,
    commands: u32,
    cost: u64,
    delay_us: u64,
    streamed: u32,
    runs: u32,
}

impl Timed<'_> {
    // Charge a fixed setup and completion time plus a payload cost.
    // Neither is a measurement of the actual stick.
    fn advance(&mut self, blocks: usize) {
        self.commands += 1;
        self.us.set(self.us.get() + self.cost + 600 * blocks as u64);
    }
}

impl BlockDevice for Timed<'_> {
    type Error = ();
    async fn num_blocks(&mut self) -> core::result::Result<u32, ()> {
        self.card.num_blocks().await
    }
    async fn read_block(&mut self, block: u32, data: &mut Sector) -> core::result::Result<(), ()> {
        self.advance(1);
        self.card.read_block(block, data).await
    }
}

impl BlockWrite for Timed<'_> {
    async fn write_block(&mut self, block: u32, data: &Sector) -> core::result::Result<(), ()> {
        self.write_run(block, core::slice::from_ref(data)).await
    }
}

impl Disk for Timed<'_> {
    async fn write_run(&mut self, block: u32, data: &[Sector]) -> core::result::Result<(), ()> {
        self.advance(data.len());
        // Inject a single late completion during PCM, after a few
        // successful runs. The driver keeps the same request pending.
        if data.len() > 1 {
            self.runs += 1;
            self.streamed += data.len() as u32;
            if self.runs == 7 {
                self.us.set(self.us.get() + self.delay_us);
            }
        }
        self.card.write_run(block, data).await
    }
    async fn barrier(&mut self) -> Result<()> {
        self.advance(0);
        Ok(())
    }
}

fn simulate(grouped: bool, cost: u64, delay_us: u64) -> (u32, Option<&'static str>, usize, u32) {
    let us = Cell::new(0);
    let mut disk = Timed {
        // The observed FAT pair was 17,336 - 2,084 sectors apart.
        // With 32 reserved sectors the root starts at LBA 32,584.
        card: Sparse::with_fat_size(31_266_816, 16, 15_252),
        us: &us,
        commands: 0,
        cost,
        delay_us,
        streamed: 0,
        runs: 0,
    };
    let mut volume = ready(mount(&mut disk.card)).unwrap();
    let mut file = ready(volume.create_file(MARKER)).unwrap();
    ready(write(&mut volume, &mut file, CONTENTS)).unwrap();
    ready(publish(volume, &mut file)).unwrap();
    // Reconstruct a layout consistent with the failed run. A take
    // starting at cluster 428 reaches LBA 41,192 after 1,792 sectors.
    let mut info = [0; 512];
    info[..4].copy_from_slice(&0x4161_5252u32.to_le_bytes());
    info[484..488].copy_from_slice(&0x6141_7272u32.to_le_bytes());
    info[488..492].copy_from_slice(&u32::MAX.to_le_bytes());
    info[492..496].copy_from_slice(&428u32.to_le_bytes());
    info[508..].copy_from_slice(&0xaa55_0000u32.to_le_bytes());
    disk.card.sectors.insert(2049, info);
    // As on the board, finish the allocation and device flush with no
    // DAC running. Charge only the subsequent capture to the audio clock.
    ready(reserve(&mut disk.card, SECTORS)).unwrap();
    assert_eq!(disk.card.sectors[&39400], reserved_header());
    let mut queue = Queue::new();
    let capture = Capture::new(&mut queue);
    let mut tones = Tones::default();
    let mut next = None;
    let mut produced = 0;
    let source = || {
        // Advance to the next half-buffer boundary if idle. Otherwise
        // enqueue every release that happened during the last I/O.
        let deadline = next.get_or_insert(us.get());
        if *deadline > us.get() {
            if let Poll::Ready(queued) = capture.receive() {
                return Poll::Ready(queued);
            }
            us.set(*deadline);
        }
        while *deadline <= us.get() && produced < SECTORS {
            let mut pushed = Ok(());
            tones.render(&mut [[0; 2]; 128], None, |frames| {
                pushed = capture.push(frames);
                frames.len()
            });
            pushed?;
            *deadline += 2901; // 128 frames / 44118 frames per second
            produced += 1;
        }
        capture.receive()
    };
    let (saved, fault) = if grouped {
        let mut stats = Stats::default();
        let result = ready(stream(
            &mut batch::Batch::new(&mut disk, &mut stats, &mut Run::new()),
            Plan::Prepared,
            source,
        ))
        .unwrap();
        // A slow initial clean-bit update can overflow before any
        // multiple-sector command. Count only those actually issued.
        assert_eq!(stats.grouped, disk.runs);
        result
    } else {
        ready(stream(&mut disk, Plan::Prepared, source)).unwrap()
    };
    let commands = disk.commands;
    if grouped && saved == SECTORS {
        assert!(disk.streamed >= SECTORS - 2);
        assert!(disk.runs < 80);
    }
    // Use the reboot parser on the physical image, outside the cache.
    assert_eq!(ready(inspect(&mut disk.card)), Ok(State::Pending(saved)));
    (saved, fault, capture.peak.get(), commands)
}

#[test]
fn same_fifo_and_clock_with_nonzero_storage_latency() {
    // With preallocation the previous 1.95 ms setup cost is now
    // sustainable even for single-sector writes. Increase the cost
    // above the 2.9 ms production period to distinguish the paths.
    assert_eq!(simulate(false, 1950, 0).1, None);
    let single = simulate(false, 3200, 0);
    let grouped = simulate(true, 3200, 0);
    eprintln!("single {single:?} grouped {grouped:?}");
    assert_eq!(single.1, Some("Audio FIFO full"));
    assert_eq!(single.2, crate::stick::FIFO_BLOCKS);
    assert_eq!((grouped.0, grouped.1), (SECTORS, None));
    assert!(grouped.2 < crate::stick::FIFO_BLOCKS);
    assert!(
        u64::from(grouped.3) * u64::from(single.0) < u64::from(single.3) * u64::from(grouped.0)
    );
    // Grouping can't make an arbitrarily slow medium usable. Retain a
    // verified prefix and report the error instead of losing samples.
    let slow = simulate(true, 250_000, 0);
    assert_eq!(slow.1, Some("Audio FIFO full"));
    assert!(slow.0 < SECTORS);
}

#[test]
fn preallocated_runs_tolerate_slow_commands_and_one_late_status() {
    // Stress the whole take at roughly the cost of the slow commands
    // in the hardware trace. The full trace only retains eight commands.
    let delayed = simulate(true, 35_000, 520_000);
    eprintln!("35 ms commands and a delayed status {delayed:?}");
    assert_eq!((delayed.0, delayed.1), (SECTORS, None));
    assert!((129..crate::stick::FIFO_BLOCKS).contains(&delayed.2));
    assert!(delayed.3 < 100);
    // Test the extra headroom with a completion that would exceed the
    // previous 256-block queue even with no other commands in flight.
    let longer = simulate(true, 35_000, 850_000);
    eprintln!("35 ms commands and an extra 850 ms {longer:?}");
    assert_eq!((longer.0, longer.1), (SECTORS, None));
    assert!((257..crate::stick::FIFO_BLOCKS).contains(&longer.2));
}

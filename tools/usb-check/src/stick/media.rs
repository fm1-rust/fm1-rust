//! A scratch-only FAT32 workload. Every readback mounts afresh, after the
//! filesystem has published its directory entry and the stick has flushed.
//! Only a recognized unfinished take can be repaired. Never format media.
#![forbid(unsafe_code)]

use core::{future::poll_fn, task::Poll};
use fm1::time::{Timers, cycles};
use fm1_fat32::{BlockDevice, BlockWrite, Error, File, Volume};

mod batch;
mod wave;
pub(crate) use batch::{Run, Stats};
pub(super) use wave::SECTORS;
use wave::{header, length, reserved_header};

#[cfg(test)]
mod tests;

pub(super) type Sector = [u8; 512];
pub(super) type Result<T> = core::result::Result<T, &'static str>;

const MARKER: &str = "FM1WRITE.TXT";
const CONTENTS: &[u8] = b"FM-1 scratch drive\n";
const PROBE: &str = "FM1TEST.BIN";
const TAKE: &str = "FM1TAKE.WAV";

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(super) enum State {
    ReadOnly,
    Fresh,
    Prepared,
    Pending(u32),
    Complete(u32),
}

/// FAT sync and hardware cache flush are separate operations.
pub(super) trait Disk: BlockWrite {
    // The RAM model persists each sector separately, even for a group.
    // This lets the power-cut tests stop anywhere inside a USB command.
    async fn write_run(
        &mut self,
        first: u32,
        data: &[Sector],
    ) -> core::result::Result<(), Self::Error> {
        for (i, block) in data.iter().enumerate() {
            self.write_block(first + i as u32, block).await?;
        }
        Ok(())
    }

    async fn barrier(&mut self) -> Result<()>;
}

async fn mount<D: BlockDevice>(disk: &mut D) -> Result<Volume<&mut D>> {
    Volume::mount(disk).await.map_err(|_| "FAT32 mount failed")
}

async fn commit<D: Disk>(mut volume: Volume<&mut D>) -> Result<()> {
    volume.sync().await.map_err(|_| "FAT sync failed")?;
    volume.into_device().barrier().await
}

async fn publish<D: Disk>(mut volume: Volume<&mut D>, file: &mut File) -> Result<()> {
    volume
        .flush_file(file)
        .await
        .map_err(|_| "File flush failed")?;
    commit(volume).await
}

async fn write<D: BlockWrite>(volume: &mut Volume<D>, file: &mut File, src: &[u8]) -> Result<()> {
    match volume.write_file(file, src).await {
        Ok(n) if n == src.len() => Ok(()),
        Ok(_) | Err(Error::NoSpace) => Err("Disk full"),
        Err(_) => Err("Write failed"),
    }
}

async fn read<D: BlockDevice>(
    volume: &mut Volume<D>,
    file: &mut File,
    data: &mut [u8],
) -> Result<()> {
    let n = volume
        .read_file(file, data)
        .await
        .map_err(|_| "Read failed")?;
    if n != data.len() {
        return Err("Short file");
    }
    Ok(())
}

async fn existing<D: BlockDevice>(volume: &mut Volume<D>, name: &str) -> Result<Option<File>> {
    match volume.open_file(name).await {
        Ok(file) => Ok(Some(file)),
        Err(Error::NotFound) => Ok(None),
        Err(_) => Err("File lookup failed"),
    }
}

// Independently reproduce the USB instrument's 441/882 Hz reference.
// Its Q23 peak of 2^18 becomes 2^10 in signed 16-bit PCM. Derive phase
// from the absolute frame index to catch dropped or repeated blocks.
fn matches_tone(sector: u32, pcm: &Sector) -> bool {
    let mut phase = sector * 128 % 100;
    for &frame in pcm.as_chunks::<4>().0 {
        let sample = |positive| if positive { 4 } else { 252 };
        if frame != [0, sample(phase < 50), 0, sample(phase % 50 < 25)] {
            return false;
        }
        phase = (phase + 1) % 100;
    }
    true
}

/// A missing marker is an ordinary browse-only drive. Check *all* bytes
/// before offering recovery, including our exact JUNK signature and padding.
pub(super) async fn inspect<D: BlockDevice>(disk: &mut D) -> Result<State> {
    let mut volume = mount(disk).await?;
    let mut root = volume.open_root();
    volume
        .next_entry(&mut root)
        .await
        .map_err(|_| "Root read failed")?;
    let Some(mut marker) = existing(&mut volume, MARKER).await? else {
        return Ok(State::ReadOnly);
    };
    let mut token = [0; CONTENTS.len()];
    if marker.size() != token.len() as u64 {
        return Err("Wrong scratch marker");
    }
    read(&mut volume, &mut marker, &mut token).await?;
    if token != CONTENTS {
        return Err("Wrong scratch marker");
    }
    if existing(&mut volume, PROBE).await?.is_some() {
        return Err("FM1TEST.BIN exists");
    }
    let Some(mut take) = existing(&mut volume, TAKE).await? else {
        return Ok(State::Fresh);
    };
    let len = take.size();
    if len % 512 != 0 || !(1024..=u64::from(SECTORS + 1) * 512).contains(&len) {
        return Err("Check FM1TAKE.WAV");
    }
    let sectors = (len / 512 - 1) as u32;
    let mut data = [0; 512];
    read(&mut volume, &mut take, &mut data).await?;
    let reserved = data == reserved_header();
    let state = if data == header(sectors) {
        State::Complete(sectors)
    } else if reserved || data == header(0) {
        State::Pending(sectors)
    } else {
        return Err("Unknown WAV header");
    };
    // Both square waves have nonzero magnitude at every frame. An all-zero
    // sector can only be unused space in a reserved take. After the first
    // such sector require every remaining byte to be zero before offering
    // to shorten the file. Reject gaps, torn sectors, and unrelated data.
    let mut prefix = 0;
    for index in 0..sectors {
        read(&mut volume, &mut take, &mut data).await?;
        if index == prefix && matches_tone(index, &data) {
            prefix += 1;
        } else if !reserved || data != [0; 512] {
            return Err("PCM mismatch");
        }
    }
    if prefix == 0 {
        // Only a whole, known reservation with an entirely blank body
        // can be offered for recording. In particular, a partial file
        // from an interrupted allocation is never an input template.
        if reserved && sectors == SECTORS {
            return Ok(State::Prepared);
        }
        return Err("Empty prepared WAV");
    }
    if prefix < sectors {
        return Ok(State::Pending(prefix));
    }
    Ok(state)
}

/// Exercise sector reads, a partial-sector append, and deletion only
/// through a newly created file. Never borrow an arbitrary raw LBA.
pub(super) async fn probe<D: Disk>(disk: &mut D) -> Result<()> {
    if inspect(disk).await? != State::Fresh {
        return Err("Scratch check failed");
    }
    // A rejected SYNCHRONIZE CACHE must fail before the first edit.
    disk.barrier().await?;
    let pattern: Sector = core::array::from_fn(|i| i as u8);
    let mut volume = mount(disk).await?;
    let mut file = volume
        .create_file(PROBE)
        .await
        .map_err(|_| "Probe create failed")?;
    write(&mut volume, &mut file, &pattern).await?;
    publish(volume, &mut file).await?;

    let tail = [0xa5; 37];
    for appended in [false, true] {
        let mut volume = mount(disk).await?;
        let mut file = volume.open_file(PROBE).await.map_err(|_| "Probe missing")?;
        let mut buf = [0; 512];
        read(&mut volume, &mut file, &mut buf).await?;
        if buf != pattern || file.size() != if appended { 549 } else { 512 } {
            return Err("Sector mismatch");
        }
        if appended {
            read(&mut volume, &mut file, &mut buf[..tail.len()]).await?;
            if buf[..tail.len()] != tail {
                return Err("Append mismatch");
            }
            volume
                .remove_file(PROBE)
                .await
                .map_err(|_| "Delete failed")?;
            commit(volume).await?;
        } else {
            write(&mut volume, &mut file, &tail).await?;
            publish(volume, &mut file).await?;
        }
    }
    if inspect(disk).await? != State::Fresh {
        return Err("Check after delete");
    }
    Ok(())
}

/// Build and flush the entire FAT chain before the first DAC request.
/// Each new cluster can cost four single-sector writes on a mirrored
/// volume. Moving them out of capture leaves only sequential overwrites
/// and the reads needed to follow an existing, possibly fragmented chain.
async fn reserve<D: Disk>(disk: &mut D, capacity: u32) -> Result<()> {
    let mut volume = mount(disk).await?;
    let mut take = volume
        .create_file(TAKE)
        .await
        .map_err(|_| "WAV create failed")?;
    write(&mut volume, &mut take, &reserved_header()).await?;
    volume
        .set_len(&mut take, length(capacity))
        .await
        .map_err(|error| match error {
            Error::NoSpace => "Disk full",
            _ => "WAV allocation failed",
        })?;
    publish(volume, &mut take).await
}

/// Keep the action fixed across confirmation. Swapping a prepared drive
/// for an empty one must never turn an overwrite into a file creation.
#[derive(Clone, Copy)]
pub(super) enum Plan {
    Allocate(u32),
    Prepared,
}

/// Use separate mounts for checking the scratch file, capturing the
/// tones, and verifying the result. Start the DAC only after preparation.
pub(super) async fn record<D: Disk>(
    disk: &mut D,
    stats: &mut Stats,
    run: &mut Run,
    plan: Plan,
    receive: impl FnMut() -> Poll<Result<Option<Sector>>>,
) -> Result<u32> {
    let start = cycles();
    let mut prep = Stats::default();
    let allocated = match (plan, inspect(disk).await?) {
        (Plan::Prepared, State::Prepared) => disk.barrier().await,
        (Plan::Allocate(n @ 1..=SECTORS), State::Fresh) => {
            let mut batch = batch::Batch::new(disk, &mut prep, run);
            reserve(&mut batch, n).await
        }
        _ => return Err("Scratch check failed"),
    };
    stats.prepare_ms = cycles().wrapping_sub(start) / (Timers::CRYSTAL_HZ / 1000);
    stats.prepare_writes = prep.writes;
    stats.prepare_max = prep.longest;
    allocated?;

    let start = cycles();
    let result = stream(&mut batch::Batch::new(disk, stats, run), plan, receive).await;
    stats.ms = cycles().wrapping_sub(start) / (Timers::CRYSTAL_HZ / 1000);
    // Only advertise the prefix after the directory, FAT, and device
    // cache have all acknowledged it, even when the source failed.
    let (count, source_error) = result?;
    stats.sectors = count;
    source_error.map_or(Ok(count), Err)
}

/// Recheck the reservation and leave the cursor exactly one sector in.
/// The data itself marks progress, so no directory updates are needed
/// between DAC blocks. Only a later verification can finalize the header.
async fn stream<D: Disk>(
    disk: &mut D,
    plan: Plan,
    mut receive: impl FnMut() -> Poll<Result<Option<Sector>>>,
) -> Result<(u32, Option<&'static str>)> {
    let capacity = match plan {
        Plan::Allocate(n) => n,
        Plan::Prepared => SECTORS,
    };
    let mut volume = mount(disk).await?;
    let mut take = volume
        .open_file(TAKE)
        .await
        .map_err(|_| "Prepared WAV missing")?;
    let mut h = [0; 512];
    read(&mut volume, &mut take, &mut h).await?;
    if h != reserved_header() || take.size() != length(capacity) {
        return Err("Reservation mismatch");
    }
    let mut count = 0;
    let mut source_error = None;
    while count < capacity {
        let block = match poll_fn(|_| receive()).await {
            Ok(Some(block)) => block,
            Ok(None) => break,
            Err(problem) => {
                source_error = Some(problem);
                break;
            }
        };
        if !matches_tone(count, &block) {
            source_error = Some("Source mismatch");
            break;
        }
        write(&mut volume, &mut take, &block).await?;
        count += 1;
    }
    // Only remove or trim a file created in this session. Leave the
    // prepared file at its original length with a verified zero suffix.
    // A later recovery can trim it after a fresh confirmation.
    if count == 0 {
        if matches!(plan, Plan::Allocate(_)) {
            volume
                .remove_file(TAKE)
                .await
                .map_err(|_| "Delete failed")?;
            commit(volume).await?;
        }
        return Err(source_error.unwrap_or("Empty recording"));
    }
    if count < capacity && matches!(plan, Plan::Allocate(_)) {
        volume
            .set_len(&mut take, length(count))
            .await
            .map_err(|_| "WAV trim failed")?;
    }
    publish(volume, &mut take).await?;
    Ok((count, source_error))
}

/// Finalize only a verified prefix of our own take. This does not repair
/// torn sectors, broken allocation chains, or unrelated filesystem damage.
pub(super) async fn finish<D: Disk>(disk: &mut D, sectors: u32) -> Result<()> {
    if inspect(disk).await? != State::Pending(sectors) {
        return Err("WAV not recoverable");
    }
    disk.barrier().await?;
    let mut volume = mount(disk).await?;
    let mut take = volume.open_file(TAKE).await.map_err(|_| "WAV missing")?;
    // A power cut can leave unused reserved space after the verified
    // prefix. A normal stop already trimmed it. Never extend a short file.
    if take.size() < length(sectors) {
        return Err("WAV length changed");
    }
    if take.size() > length(sectors) {
        volume
            .set_len(&mut take, length(sectors))
            .await
            .map_err(|_| "WAV trim failed")?;
        volume
            .seek(&mut take, 0)
            .await
            .map_err(|_| "WAV seek failed")?;
    }
    write(&mut volume, &mut take, &header(sectors)).await?;
    publish(volume, &mut take).await?;
    if inspect(disk).await? != State::Complete(sectors) {
        return Err("WAV verify failed");
    }
    Ok(())
}

//! Exercise the streaming adapter against sector images without an FM-1.
#![cfg(not(target_os = "none"))]
#![forbid(unsafe_code)]

use core::{
    cell::Cell,
    future::pending,
    pin::pin,
    task::{Context, Poll, Waker},
};
use fm1_fat32::{
    BLOCK_SIZE, BlockDevice, Error, ReadError, Reader, Volume,
    embedded_io_async::{Error as _, ErrorKind, Read, Seek, SeekFrom},
};
use sdmmc_async::testing::{FileSpec, RamCard, fat32_image};

fn poll_once<T>(future: impl Future<Output = T>) -> Poll<T> {
    pin!(future).poll(&mut Context::from_waker(Waker::noop()))
}

// Only the simulated removal test can suspend a read.
fn ready<T>(future: impl Future<Output = T>) -> T {
    let Poll::Ready(value) = poll_once(future) else {
        unreachable!("RAM disk deferred I/O");
    };
    value
}

const TITLE: &str = "Café after midnight.wav";

fn image(mbr: bool) -> RamCard {
    let mut track = [0x41; BLOCK_SIZE + 4];
    track[BLOCK_SIZE..].copy_from_slice(b"tail");
    RamCard::new(fat32_image(
        mbr,
        &[
            FileSpec {
                name: TITLE,
                short: "CAFEAF~1WAV",
                long: true,
                data: &track,
            },
            FileSpec {
                name: "GRID.DAT",
                short: "GRID    DAT",
                long: false,
                data: b"grid",
            },
        ],
    ))
}

#[test]
fn interleaved_files_keep_independent_positions() {
    for mbr in [false, true] {
        let mut volume = ready(Volume::mount(image(mbr))).expect("mount FAT32");
        let mut root = volume.open_root();
        let entry = ready(volume.next_entry(&mut root))
            .expect("list root")
            .expect("track");
        assert_eq!(entry.name.as_str(), TITLE);
        let mut a = ready(volume.open_file(entry.name.as_str())).expect("long name");
        let mut b = ready(volume.open_file("/grid.dat")).expect("short name");

        let mut track = Reader::new(&mut volume, &mut a);
        assert_eq!(ready(track.seek(SeekFrom::End(-6))), Ok(510));
        let mut buf = [0; 4];
        assert_eq!(ready(track.read(&mut [])), Ok(0));
        assert_eq!(ready(track.read(&mut buf)), Ok(2));
        assert_eq!(ready(track.seek(SeekFrom::Current(-2))), Ok(510));
        ready(track.read_exact(&mut buf)).expect("cross cluster boundary");
        assert_eq!(&buf, b"AAta");

        let mut grid = Reader::new(&mut volume, &mut b);
        ready(grid.read_exact(&mut buf)).expect("read second stream");
        assert_eq!(&buf, b"grid");
        assert_eq!(ready(grid.read(&mut buf)), Ok(0));

        let mut track = Reader::new(&mut volume, &mut a);
        assert_eq!(ready(track.stream_position()), Ok(514));
        assert_eq!(ready(track.seek(SeekFrom::Current(-2))), Ok(512));
        ready(track.read_exact(&mut buf)).expect("resume first stream");
        assert_eq!(&buf, b"tail");
        ready(track.rewind()).expect("rewind");
        assert_eq!(a.position(), 0);
        assert_eq!(b.position(), 4);
    }
}

#[test]
fn invalid_seeks_do_not_move_the_cursor() {
    let mut volume = ready(Volume::mount(image(false))).expect("mount FAT32");
    let mut file = ready(volume.open_file(TITLE)).expect("track");
    let mut reader = Reader::new(&mut volume, &mut file);
    assert_eq!(ready(reader.seek(SeekFrom::Start(1))), Ok(1));
    for position in [
        SeekFrom::Current(i64::MIN),
        SeekFrom::End(1),
        SeekFrom::Start(u64::MAX),
    ] {
        let error = ready(reader.seek(position)).expect_err("invalid position");
        assert_eq!(error, ReadError(Error::InvalidPosition));
        assert_eq!(error.kind(), ErrorKind::InvalidInput);
        assert_eq!(ready(reader.stream_position()), Ok(1));
    }
}

#[test]
fn a_truncated_chain_is_not_a_clean_eof() {
    // Make the size in the short directory entry claim two clusters while
    // leaving GRID.DAT's actual, single-cluster chain intact.
    let mut bytes = image(false).into_image();
    let (entries, _) = bytes.as_chunks_mut::<32>();
    let entry = entries
        .iter_mut()
        .find(|slot| slot.starts_with(b"GRID    DAT"))
        .expect("short directory entry");
    entry[28..32].copy_from_slice(&513_u32.to_le_bytes());

    let mut volume = ready(Volume::mount(RamCard::new(bytes))).expect("mount FAT32");
    let mut file = ready(volume.open_file("GRID.DAT")).expect("grid");
    let mut reader = Reader::new(&mut volume, &mut file);
    let error = ready(reader.read(&mut [0; BLOCK_SIZE])).expect_err("missing second cluster");
    assert_eq!(error, ReadError(Error::TruncatedFile));
    assert_eq!(error.kind(), ErrorKind::InvalidData);
    assert_eq!(file.position(), 0);
}

struct Removable<'a> {
    card: RamCard,
    reads_left: &'a Cell<usize>,
    stall: bool,
}

impl BlockDevice for Removable<'_> {
    type Error = ErrorKind;

    async fn read_block(
        &mut self,
        block: u32,
        buf: &mut [u8; BLOCK_SIZE],
    ) -> Result<(), Self::Error> {
        let Some(left) = self.reads_left.get().checked_sub(1) else {
            return if self.stall {
                pending().await
            } else {
                Err(ErrorKind::NotConnected)
            };
        };
        self.reads_left.set(left);
        self.card.read_block(block, buf).await.expect("RAM sector");
        Ok(())
    }

    async fn num_blocks(&mut self) -> Result<u32, Self::Error> {
        Ok(self.card.num_blocks().await.expect("RAM capacity"))
    }
}

#[test]
fn cancellation_or_removal_during_cluster_lookup_preserves_position() {
    for stall in [false, true] {
        let reads_left = Cell::new(usize::MAX);
        let disk = Removable {
            card: image(false),
            reads_left: &reads_left,
            stall,
        };
        let mut volume = ready(Volume::mount(disk)).expect("mount FAT32");
        let mut file = ready(volume.open_file(TITLE)).expect("track");
        let mut reader = Reader::new(&mut volume, &mut file);

        // Supply the data sector, then fail or pause the FAT read needed to
        // advance to the next cluster. Drop the pending future in poll_once.
        reads_left.set(1);
        let mut buf = [0; BLOCK_SIZE];
        let result = poll_once(reader.read(&mut buf));
        if stall {
            assert!(result.is_pending());
        } else {
            assert_eq!(
                result,
                Poll::Ready(Err(ReadError(Error::Device(ErrorKind::NotConnected))))
            );
        }
        assert_eq!(buf, [0x41; BLOCK_SIZE]);
        assert_eq!(file.position(), 0);
    }
}

#[test]
fn interrupted_seek_keeps_the_previous_cursor() {
    for stall in [false, true] {
        let reads_left = Cell::new(usize::MAX);
        let disk = Removable {
            card: image(false),
            reads_left: &reads_left,
            stall,
        };
        let mut volume = ready(Volume::mount(disk)).expect("mount FAT32");
        let mut file = ready(volume.open_file(TITLE)).expect("track");
        let mut reader = Reader::new(&mut volume, &mut file);
        assert_eq!(ready(reader.seek(SeekFrom::Start(12))), Ok(12));

        // Seeking into the next cluster requires an uncached FAT lookup.
        // Simulate removal or drop the suspended seek before that completes.
        reads_left.set(0);
        let result = poll_once(reader.seek(SeekFrom::Start(513)));
        if stall {
            assert!(result.is_pending());
        } else {
            assert_eq!(
                result,
                Poll::Ready(Err(ReadError(Error::Device(ErrorKind::NotConnected))))
            );
        }
        assert_eq!(ready(reader.stream_position()), Ok(12));
    }
}

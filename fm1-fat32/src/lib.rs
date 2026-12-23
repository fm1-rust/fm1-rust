//! Read FAT32 files asynchronously from a USB stick, a microSD card, or another
//! 512-byte block device.
//!
//! [`Volume`] owns the device and its sector cache. Keep one [`File`] cursor per
//! stream, and borrow the volume for one operation at a time with [`Reader`].
//! File and directory handles belong to the mount that opened them. Discard
//! them together with the volume on removal, even if the same drive returns.
//!
//! The default `usb` feature provides a read-only Embassy mass-storage
//! driver. Pass the drive returned by `usb::Device::open` directly to
//! [`Volume::mount`]. The optional `m-card` feature does the same for a microSD
//! card on the m-card adapter, with `sd::open`. With default features disabled,
//! the filesystem and reader work on any [`BlockDevice`] without linking the
//! FM-1 BSP.
//!
//! With `usb-write`, an explicit `usb::Drive::into_writable` conversion
//! enables FAT32 updates. Read-only handles never implement the write trait.

#![no_std]
#![forbid(unsafe_code)]

use core::fmt;
pub use embedded_io_async;
use embedded_io_async::{ErrorKind, ErrorType, Read, Seek, SeekFrom};
#[cfg(feature = "usb-write")]
pub use sdmmc_async::BlockWrite;
pub use sdmmc_async::{BLOCK_SIZE, BlockDevice, DirEntry, Directory, Error, File, Name, Volume};

#[cfg(feature = "m-card")]
pub mod sd;
#[cfg(feature = "usb")]
pub mod usb;

/// An [`embedded_io_async`] error retaining the underlying filesystem or device error.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ReadError<E>(pub Error<E>);

impl<E: fmt::Debug> fmt::Display for ReadError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "FAT32 read or seek failed ({:?})", self.0)
    }
}

impl<E: fmt::Debug> core::error::Error for ReadError<E> {}

impl<E: fmt::Debug> embedded_io_async::Error for ReadError<E> {
    fn kind(&self) -> ErrorKind {
        match self.0 {
            Error::InvalidPosition => ErrorKind::InvalidInput,
            Error::TruncatedFile | Error::InvalidCluster | Error::BadGeometry => {
                ErrorKind::InvalidData
            }
            _ => ErrorKind::Other,
        }
    }
}

/// A temporary [`Read`] and [`Seek`] adapter for one file on a mounted volume.
///
/// [`Read::read`] stops at the next sector boundary so a large destination
/// does not tie up the volume across several data sectors. [`Read::read_exact`]
/// can make several such reads, committing progress after each success.
///
/// A failed or cancelled `read` or `seek` leaves the file position unchanged.
/// Discard any partial bytes in the destination. If a USB transfer was
/// interrupted, reconnect and remount before issuing any further I/O.
pub struct Reader<'a, D: BlockDevice> {
    volume: &'a mut Volume<D>,
    file: &'a mut File,
}

impl<D: BlockDevice> fmt::Debug for Reader<'_, D> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Reader")
            .field("file", self.file)
            .finish_non_exhaustive()
    }
}

impl<'a, D: BlockDevice> Reader<'a, D> {
    /// Borrow the volume that opened `file`, resuming at its current byte position.
    #[must_use]
    pub fn new(volume: &'a mut Volume<D>, file: &'a mut File) -> Self {
        Self { volume, file }
    }
}

impl<D: BlockDevice<Error: fmt::Debug>> ErrorType for Reader<'_, D> {
    type Error = ReadError<D::Error>;
}

impl<D: BlockDevice<Error: fmt::Debug>> Read for Reader<'_, D> {
    async fn read(&mut self, buf: &mut [u8]) -> Result<usize, Self::Error> {
        // Even a fragmented file starts a sector every 512 = 2^9 bytes.
        // The low nine bits of the cursor therefore give its offset.
        const OFFSET_MASK: u64 = (BLOCK_SIZE - 1) as u64;
        let offset = usize::try_from(self.file.position() & OFFSET_MASK)
            .expect("a sector offset fits in usize");
        let limit = buf.len().min(BLOCK_SIZE.saturating_sub(offset));

        // The filesystem can advance the cursor before it fetches the next
        // cluster number. Commit both changes only after the last await.
        let mut next = *self.file;
        let count = self
            .volume
            .read_file(&mut next, &mut buf[..limit])
            .await
            .map_err(ReadError)?;
        *self.file = next;
        Ok(count)
    }
}

impl<D: BlockDevice<Error: fmt::Debug>> Seek for Reader<'_, D> {
    async fn seek(&mut self, pos: SeekFrom) -> Result<u64, Self::Error> {
        let position = match pos {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::Current(n) => self.file.position().checked_add_signed(n),
            SeekFrom::End(n) => self.file.size().checked_add_signed(n),
        }
        .ok_or(ReadError(Error::InvalidPosition))?;

        // A position query must not walk the cluster chain from the start.
        if position != self.file.position() {
            let mut next = *self.file;
            self.volume
                .seek(&mut next, position)
                .await
                .map_err(ReadError)?;
            *self.file = next;
        }
        Ok(position)
    }
}

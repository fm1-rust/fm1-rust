//! A read-only FAT16 snapshot for an Embassy mass storage device.
//!
//! A computer sees a small removable disk. The data comes exclusively
//! from the three slices passed to [`ExportVolume::new`]. Each read builds
//! just the requested sectors, including both copies of the allocation
//! table. No image buffer, physical flash access, or allocator is needed.
//!
//! The layout follows Microsoft's [FAT specification][fat], in particular
//! the BIOS parameter block, cluster count, and short directory entries.
//!
//! [fat]: https://www.pcjs.org/documents/papers/microsoft/MS_FAT_OVERVIEW_103-2000-12-06.pdf

#![forbid(unsafe_code)]

use core::fmt;
use embassy_usb::class::msc::device::BlockDevice;

// One 512-byte sector per cluster on a 4 MiB disk. Each FAT needs
// 8192 entries of two bytes each, including space for reserved entries.
const SECTOR: usize = 512;
const SECTORS: u16 = 8192;
const FAT_SECTORS: u16 = SECTORS / 256;
// The boot sector and both FATs precede one sector of 16 directory
// entries. The remaining 8126 clusters are in the FAT16 range.
const ROOT: u16 = 1 + 2 * FAT_SECTORS;
const DATA: u16 = ROOT + 1;
const FIRST: u16 = 2;
const LIMIT: u16 = FIRST + SECTORS - DATA;
const _: () = assert!(SECTORS - DATA >= 4085 && SECTORS - DATA < 65525);
const LABEL: &[u8; 11] = b"FM1        ";

/// Failure to construct or access the export snapshot.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ExportError {
    /// The three files, each rounded up to a sector, exceed the data area.
    TooLarge,
    /// A read is empty, misaligned, or outside the volume.
    InvalidRead,
    /// All write requests are rejected.
    ReadOnly,
}

impl fmt::Display for ExportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::TooLarge => "files exceed the export volume",
            Self::InvalidRead => "invalid export sector range",
            Self::ReadOnly => "export volume is read-only",
        })
    }
}

impl core::error::Error for ExportError {}

#[derive(Clone, Copy)]
struct File<'a> {
    bytes: &'a [u8],
    first: u16,
    end: u16,
}

/// Three immutable files on a write-protected 4 MiB volume named `FM1`.
///
/// Pass the volume to [`MscClass::run`](embassy_usb::class::msc::device::MscClass::run)
/// with at least 512 bytes of transfer storage. Keep the same snapshot
/// while mounted. Eject and disconnect before replacing the backing data
/// because the computer may cache directory entries and sectors.
#[derive(Clone, Copy)]
pub struct ExportVolume<'a> {
    files: [File<'a>; 3],
}

impl fmt::Debug for ExportVolume<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ExportVolume")
            .field("file_sizes", &self.files.map(|file| file.bytes.len()))
            .finish()
    }
}

impl<'a> ExportVolume<'a> {
    /// Borrow the exact contents of `INFO.TXT`, `LOGS.TXT`, and `PRESETS.BIN`.
    /// Empty files are visible but consume no clusters.
    ///
    /// # Errors
    /// Returns [`ExportError::TooLarge`] if the files require more than
    /// 8126 sectors after rounding each size up to a multiple of 512.
    pub fn new(info: &'a [u8], log: &'a [u8], presets: &'a [u8]) -> Result<Self, ExportError> {
        // Pack files in order. The same half-open ranges drive the directory,
        // cluster links, and data reads, even if the host reads out of order.
        let mut first = FIRST;
        let mut allocate = |bytes: &'a [u8]| {
            let count = u16::try_from(bytes.len().div_ceil(SECTOR)).ok()?;
            let end = first.checked_add(count).filter(|&end| end <= LIMIT)?;
            let file = File { bytes, first, end };
            first = end;
            Some(file)
        };
        Ok(Self {
            files: [
                allocate(info).ok_or(ExportError::TooLarge)?,
                allocate(log).ok_or(ExportError::TooLarge)?,
                allocate(presets).ok_or(ExportError::TooLarge)?,
            ],
        })
    }

    fn boot(buf: &mut [u8; SECTOR]) {
        // Standard FAT16 BIOS parameter block. The filesystem starts at
        // LBA zero, so there are no hidden sectors or partition table.
        buf[..11].copy_from_slice(b"\xeb\x3c\x90MSWIN4.1");
        buf[11..13].copy_from_slice(&512_u16.to_le_bytes());
        buf[13] = 1; // sectors per cluster
        buf[14] = 1; // reserved sectors
        buf[16] = 2; // mirrored FATs
        buf[17] = 16; // maximum root entries
        buf[19..21].copy_from_slice(&SECTORS.to_le_bytes());
        buf[21] = 0xf8; // media byte, also stored in FAT[0]
        buf[22..24].copy_from_slice(&FAT_SECTORS.to_le_bytes());
        buf[24] = 32; // logical sectors per track
        buf[26] = 8; // heads
        buf[36] = 0x80;
        buf[38] = 0x29; // extended boot signature
        buf[39..43].copy_from_slice(b"FM1X");
        buf[43..54].copy_from_slice(LABEL);
        buf[54..62].copy_from_slice(b"FAT16   ");
        buf[510..].copy_from_slice(&[0x55, 0xaa]);
    }

    fn root(&self, buf: &mut [u8; SECTOR]) {
        buf[..11].copy_from_slice(LABEL);
        buf[11] = 0x08; // volume label
        let names = [b"INFO    TXT", b"LOGS    TXT", b"PRESETS BIN"];
        for ((name, file), entry) in names
            .into_iter()
            .zip(self.files)
            .zip(buf[32..].as_chunks_mut::<32>().0)
        {
            entry[..11].copy_from_slice(name);
            entry[11] = 0x21; // read-only, archive
            entry[24] = 0x21; // 1980-01-01, the FAT epoch
            if !file.bytes.is_empty() {
                entry[26..28].copy_from_slice(&file.first.to_le_bytes());
                // Construction limits every file to less than 4 MiB.
                entry[28..32].copy_from_slice(&file.bytes.len().to_le_bytes()[..4]);
            }
        }
    }

    #[allow(
        clippy::arithmetic_side_effects,
        reason = "validated LBA is below 8192, FAT page below 32, file offset below 4 MiB"
    )]
    fn sector(&self, lba: u16, buf: &mut [u8; SECTOR]) {
        // Unused sectors and the padding after each file must always read
        // as zero, even when Embassy recycles a previous transfer buffer.
        buf.fill(0);
        match lba {
            0 => Self::boot(buf),
            ROOT => self.root(buf),
            DATA.. => {
                let cluster = lba - DATA + FIRST;
                if let Some(file) = self
                    .files
                    .iter()
                    .find(|f| (f.first..f.end).contains(&cluster))
                {
                    let at = usize::from(cluster - file.first) * SECTOR;
                    let tail = &file.bytes[at..];
                    let len = tail.len().min(SECTOR);
                    buf[..len].copy_from_slice(&tail[..len]);
                }
            }
            _ => {
                // Both FATs start at entry zero. FFF8 and FFFF identify
                // the medium and a clean volume. Link each allocated cluster
                // to its successor unless that would cross a file boundary.
                let page = (lba - 1) % FAT_SECTORS;
                let first = page * 256;
                for (cluster, slot) in (first..).zip(buf.as_chunks_mut::<2>().0) {
                    let next = cluster + 1;
                    let value = match cluster {
                        0 => 0xfff8,
                        1 => 0xffff,
                        _ if cluster >= self.files[2].end => break,
                        _ if self.files.iter().any(|f| f.end == next) => 0xffff,
                        _ => next,
                    };
                    slot.copy_from_slice(&value.to_le_bytes());
                }
            }
        }
    }
}

impl BlockDevice for ExportVolume<'_> {
    type Error = ExportError;

    fn block_size(&self) -> u32 {
        512
    }

    fn block_count(&self) -> u32 {
        SECTORS.into()
    }

    fn is_write_protected(&self) -> bool {
        true
    }

    fn read_blocks(&mut self, lba: u32, buf: &mut [u8]) -> Result<(), Self::Error> {
        let start = u16::try_from(lba).map_err(|_| ExportError::InvalidRead)?;
        let (sectors, remainder) = buf.as_chunks_mut::<SECTOR>();
        if sectors.is_empty()
            || !remainder.is_empty()
            || sectors.len() > usize::from(SECTORS.saturating_sub(start))
        {
            return Err(ExportError::InvalidRead);
        }
        for (sector, dest) in (start..SECTORS).zip(sectors) {
            self.sector(sector, dest);
        }
        Ok(())
    }

    fn write_blocks(&mut self, _: u32, _: &[u8]) -> Result<(), Self::Error> {
        Err(ExportError::ReadOnly)
    }

    fn flush(&mut self) -> Result<(), Self::Error> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    extern crate std;

    #[test]
    fn host_sees_separate_files_and_no_padding_from_old_transfers() {
        let mut volume = ExportVolume::new(&[0xab; 513], &[], b"FM").expect("test snapshot");
        let mut bpb = [0; 512];
        volume.read_blocks(0, &mut bpb).expect("boot sector");
        assert_eq!(volume.block_size(), 512);
        assert_eq!(volume.block_count(), 8192);
        assert_eq!(&bpb[11..17], &[0, 2, 1, 1, 0, 2]);
        assert_eq!(&bpb[17..24], &[16, 0, 0, 32, 0xf8, 32, 0]);
        assert_eq!(&bpb[510..], &[0x55, 0xaa]);

        // FAT[2] points to 3. Clusters 3 and 4 end the two nonempty files.
        for sector in [1, 33] {
            let mut fat = [0xaa; 512];
            volume.read_blocks(sector, &mut fat).expect("FAT");
            assert_eq!(&fat[..10], &[0xf8, 255, 255, 255, 3, 0, 255, 255, 255, 255]);
            assert_eq!(&fat[10..], &[0; 502]);
        }

        // Read across the directory/data boundary, through both files,
        // and into unallocated space with a single SCSI command.
        let mut out = [[0x77; 512]; 5];
        volume
            .read_blocks(65, out.as_flattened_mut())
            .expect("directory and data");
        assert_eq!(&out[0][..11], &bpb[43..54]);
        assert_eq!(&out[0][32..43], b"INFO    TXT");
        assert_eq!(&out[0][58..64], &[2, 0, 1, 2, 0, 0]);
        assert_eq!(&out[0][64..75], b"LOGS    TXT");
        assert_eq!(&out[0][90..96], &[0; 6]);
        assert_eq!(&out[0][96..107], b"PRESETS BIN");
        assert_eq!(&out[0][122..128], &[4, 0, 2, 0, 0, 0]);
        assert_eq!(out[1], [0xab; 512]);
        assert_eq!(out[2][0], 0xab);
        assert_eq!(&out[2][1..], &[0; 511]);
        assert_eq!(&out[3][..2], b"FM");
        assert_eq!(&out[3][2..], &[0; 510]);
        assert_eq!(out[4], [0; 512]);
    }

    #[test]
    fn capacity_accounts_for_sector_rounding() {
        let bytes = std::vec![0x5a; 8125 * 512];
        assert!(matches!(
            ExportVolume::new(&bytes, b"a", b"b"),
            Err(ExportError::TooLarge)
        ));
        let mut volume = ExportVolume::new(&[], &bytes, b"b").expect("last cluster fits");
        let mut buf = [0; 512];
        volume.read_blocks(8191, &mut buf).expect("last sector");
        assert_eq!(&buf[..2], &[b'b', 0]);
        volume.read_blocks(32, &mut buf).expect("last FAT sector");
        // Clusters 8126 and 8127 each terminate a file. All later entries
        // lie outside the data area.
        assert_eq!(&buf[380..384], &[255; 4]);
        assert_eq!(&buf[384..], &[0; 128]);
    }

    #[test]
    fn failed_requests_cannot_modify_the_snapshot_or_read_buffer() {
        let mut volume = ExportVolume::new(b"ok", &[], &[]).expect("test snapshot");
        let mut buf = [0xcc; 1024];
        assert!(volume.is_write_protected());
        assert_eq!(volume.write_blocks(66, &buf), Err(ExportError::ReadOnly));
        for (lba, len) in [(0, 0), (0, 1), (8191, 1024), (8192, 512), (u32::MAX, 512)] {
            assert_eq!(
                volume.read_blocks(lba, &mut buf[..len]),
                Err(ExportError::InvalidRead)
            );
        }
        assert_eq!(buf, [0xcc; 1024]);
        volume.read_blocks(66, &mut buf).expect("reread");
        assert_eq!(&buf[..2], b"ok");
    }
}

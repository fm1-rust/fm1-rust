extern crate alloc;

use super::{CRC, Host, Storage, decode, install, seal};
use alloc::{vec, vec::Vec};
use core::convert::Infallible;

struct Package {
    bytes: Vec<u8>,
    confirm: bool,
}

fn package() -> Package {
    // The two directory entries point to flash.bin and ota.bin. Felucca
    // must recognize its own writer and skip reading the boot area.
    let mut bytes = vec![0; 0x650];
    bytes[8] = 2;
    bytes[0x48..0x50].copy_from_slice(&[0, 0x10, 0, 0, 0, 0x40, 0, 0]);
    bytes[0x90] = 100;
    bytes[0x98..0xa0].copy_from_slice(&[0, 4, 0, 0, 0x50, 2, 0, 0]);
    for entry in bytes[0x40..0xe0].as_chunks_mut::<0x50>().0 {
        decode(entry);
    }
    let entries = CRC.checksum(&bytes[0x40..0xe0]);
    bytes[2..4].copy_from_slice(&entries.to_le_bytes());
    seal(&mut bytes[..0x40]);
    decode(&mut bytes[..0x40]);

    // The 560-byte loader exercises a full chunk followed by a short one.
    let loader = &mut bytes[0x400..];
    loader[0x24..0x28].copy_from_slice(&0x14000u32.to_le_bytes());
    loader[0x28..0x2c].copy_from_slice(&0x01c0_a800u32.to_le_bytes());
    seal(&mut loader[0x20..0x40]);
    loader[0x78..0x88].copy_from_slice(b"FELUCCA-LOADER-1");
    loader[0x88..].fill(0xa5);
    let body = CRC.checksum(&loader[0x20..]);
    loader[2..4].copy_from_slice(&body.to_le_bytes());
    loader[4] = 0x20;
    loader[8..12].copy_from_slice(&560u32.to_le_bytes());
    loader[12] = 0x41;
    seal(&mut loader[..32]);
    Package {
        bytes,
        confirm: true,
    }
}

fn package_with_boot_image(board: &[u8; 4]) -> Package {
    let mut pkg = package();
    // Replace the marker so this writer requires boot validation.
    let loader = &mut pkg.bytes[0x400..];
    loader[0x78] = 0;
    let checksum = CRC.checksum(&loader[32..]);
    loader[2..4].copy_from_slice(&checksum.to_le_bytes());
    seal(&mut loader[..32]);

    // Start the BANKCB payload 16 bytes into the first read. A second
    // chunk must continue the same ENC stream and both rolling checksums.
    pkg.bytes.resize(0x5000, 0);
    let image = &mut pkg.bytes[0x1000..];
    let file = &mut image[0xa0..0x2b0];
    let (header, data) = file.split_at_mut(16);
    data[0x40..0x48].copy_from_slice(b"AC79BLID");
    data[0x48..0x4c].copy_from_slice(board);
    header[..4].copy_from_slice(&[1, 0, 0, 2]);
    header[4..8].copy_from_slice(&0x01c0_2000u32.to_le_bytes());
    header[8] = 16;
    header[12..14].copy_from_slice(&CRC.checksum(data).to_le_bytes());
    let header_crc = CRC.checksum(&header[..14]);
    header[14..].copy_from_slice(&header_crc.to_le_bytes());
    let file_crc = CRC.checksum(file);
    decode(&mut file[..16]);
    decode(&mut file[16..]);

    image[34..36].copy_from_slice(&file_crc.to_le_bytes());
    image[36] = 0xa0;
    image[40..44].copy_from_slice(&0x210u32.to_le_bytes());
    for block in image[..64].as_chunks_mut::<32>().0 {
        seal(block);
        decode(block);
    }
    pkg
}

#[test]
fn other_writers_require_a_bootable_fm1_image() {
    let mut flash = Nor::default();
    let mut other = package_with_boot_image(b"fm2\0");
    assert_eq!(install(&mut other, &mut flash), Err(-5));
    let mut host = package_with_boot_image(b"fm1\0");
    host.bytes[0x12af] ^= 1;
    assert_eq!(install(&mut host, &mut flash), Err(-5));
    assert!(flash.erases.is_empty());
    host.bytes[0x12af] ^= 1;
    assert_eq!(install(&mut host, &mut flash), Err(-17));
    assert!(flash.hold_attempted);
}

impl Host for Package {
    fn read(&mut self, address: u32, bytes: &mut [u8]) -> Result<(), ()> {
        assert!(bytes.len() <= 512);
        if address == 0xe000_0000 {
            bytes.copy_from_slice(if self.confirm {
                b"success\0"
            } else {
                b"success!"
            });
        } else {
            bytes.copy_from_slice(&self.bytes[address as usize..][..bytes.len()]);
        }
        Ok(())
    }
}

const SECTORS: [u32; 5] = [0xe4000, 0xe3000, 0xe2000, 0xe1000, 0xe0000];

#[derive(Default)]
struct Nor {
    bytes: Vec<u8>,
    erases: Vec<u32>,
    writes: Vec<u32>,
    corrupt_read: Option<u32>,
    hold_attempted: bool,
    fail_cleanup: bool,
}

impl Nor {
    fn region(&mut self, offset: u32, len: usize) -> &mut [u8] {
        let index = offset.checked_sub(0xe0000).expect("in staging area") as usize;
        &mut self.bytes[index..][..len]
    }
}

impl Storage for Nor {
    fn erase(&mut self, offset: u32) -> Result<(), ()> {
        self.erases.push(offset);
        if self.fail_cleanup && self.hold_attempted {
            return Err(());
        }
        self.bytes.resize(0x5000, 0);
        self.region(offset, 0x1000).fill(0xff);
        Ok(())
    }

    fn program(&mut self, offset: u32, bytes: &[u8]) -> Result<(), ()> {
        self.writes.push(offset);
        let dst = self.region(offset, bytes.len());
        assert!(dst.iter().all(|&b| b == 0xff));
        dst.copy_from_slice(bytes);
        Ok(())
    }

    fn read(&mut self, offset: u32, bytes: &mut [u8]) -> Result<(), ()> {
        bytes.copy_from_slice(self.region(offset, bytes.len()));
        if self.corrupt_read == Some(offset) {
            bytes[0] ^= 1;
        }
        Ok(())
    }

    fn commit(&mut self, record: &[u8; 112]) -> Result<Infallible, ()> {
        assert_eq!(self.region(0xe4f00, 112), record);
        self.hold_attempted = true;
        Err(()) // Model CPU1 refusing the terminal hold.
    }
}

#[test]
fn failed_record_invalidation_preserves_the_loader_for_recovery() {
    let mut host = package();
    let mut flash = Nor {
        fail_cleanup: true,
        ..Nor::default()
    };
    assert_eq!(install(&mut host, &mut flash), Err(-17));
    assert!(flash.hold_attempted);
    assert_eq!(flash.erases[..5], SECTORS);
    assert_eq!(flash.erases[5..], [0xe4000]);
    assert_eq!(flash.writes, [0xe0020, 0xe0220, 0xe0000, 0xe4f00]);
    assert_eq!(flash.bytes[32..0x250], host.bytes[0x420..]);

    // Fixed JLFS and SPL record bytes, including both little-endian CRCs.
    let mut header = [0; 32];
    header[..16].copy_from_slice(&[
        0xac, 0xe3, 255, 255, 0, 0, 14, 0, 0x50, 2, 0, 0, 0x41, 255, 255, 255,
    ]);
    header[16..26].copy_from_slice(b"LOADER.BIN");
    assert_eq!(flash.bytes[..32], header);
    let mut record = [0; 112];
    record[..8].copy_from_slice(&[0x1d, 0xb7, 13, 0x5a, 1, 0x5a, 0x41, 0x54]);
    record[8..20].copy_from_slice(b"ota-FM-1_015");
    record[72..76].copy_from_slice(&0xe0000u32.to_le_bytes());
    assert_eq!(flash.region(0xe4f00, 112), &record);
}

#[test]
fn reject_bad_headers_before_any_erase() {
    for (offset, code) in [(0, -2), (0x40, -2), (0x400, -7), (0x420, -7)] {
        let mut host = package();
        host.bytes[offset] ^= 1;
        let mut flash = Nor::default();
        assert_eq!(install(&mut host, &mut flash), Err(code));
        assert!(flash.erases.is_empty());
        assert!(flash.writes.is_empty());
    }
}

#[test]
fn reject_a_changed_loader_before_erasing() {
    struct Changing(Package);
    impl Host for Changing {
        fn read(&mut self, address: u32, bytes: &mut [u8]) -> Result<(), ()> {
            self.0.read(address, bytes)?;
            if address == 0x400 {
                // The second JLFS header is valid but names a different body CRC.
                self.0.bytes[0x402] ^= 1;
                seal(&mut self.0.bytes[0x400..0x420]);
            }
            Ok(())
        }
    }

    let mut flash = Nor::default();
    assert_eq!(install(&mut Changing(package()), &mut flash), Err(-7));
    assert!(flash.erases.is_empty());
}

#[test]
fn failures_after_staging_erase_the_record_sector_first() {
    for (corrupt_read, code) in [
        (Some(0xe0220), -11),
        (Some(0xe0000), -12),
        (None, -13),
        (Some(0xe4f00), -14),
        (None, -17),
    ] {
        let mut host = package();
        host.confirm = code != -13;
        let mut flash = Nor {
            corrupt_read,
            ..Nor::default()
        };
        assert_eq!(install(&mut host, &mut flash), Err(code));
        assert_eq!(flash.writes.contains(&0xe4f00), matches!(code, -14 | -17));
        assert_eq!(flash.hold_attempted, code == -17);
        assert_eq!(flash.erases[..5], SECTORS);
        assert_eq!(flash.erases[5..], SECTORS);
        assert!(flash.bytes.iter().all(|&b| b == 0xff));
    }
}

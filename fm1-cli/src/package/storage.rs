//! Factory records for the BSP's two-copy SPI NOR store.

use super::{SECTOR, invalid, named_section};
use core::str::FromStr;
use crc::{CRC_32_ISO_HDLC, Crc};
use elf::{ElfBytes, abi, endian::LittleEndian};
use std::io;

const PAGE: usize = 256;
static RECORD_CRC: Crc<u32> = Crc::<u32>::new(&CRC_32_ISO_HDLC);
// Physical end of the reservation in fm1-storage.x.
const STORAGE_END: usize = 0xdc000;

#[derive(Clone, Debug)]
pub(crate) struct StorageSeed {
    owner: [u8; 4],
    section: String,
}

impl FromStr for StorageSeed {
    type Err = &'static str;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let (owner, section) = value
            .split_at_checked(4)
            .ok_or("expected four ASCII owner bytes and :SECTION")?;
        let section = section
            .strip_prefix(':')
            .filter(|s| !s.is_empty())
            .ok_or("expected OWNER:SECTION")?;
        if !owner.bytes().all(|b| (b' '..=b'~').contains(&b)) {
            return Err("storage owner must be four printable ASCII bytes");
        }
        Ok(Self {
            owner: owner
                .as_bytes()
                .try_into()
                .map_err(|_| "expected four owner bytes")?,
            section: section.to_owned(),
        })
    }
}

pub(super) struct StorageImage {
    pub(super) start: usize,
    pub(super) bytes: Vec<u8>,
}

struct Layout {
    start: usize,
    slots: u8,
    sectors: u8,
}

impl Layout {
    fn copy_bytes(&self) -> usize {
        usize::from(self.sectors) * SECTOR
    }

    #[expect(
        clippy::arithmetic_side_effects,
        reason = "two byte-sized counts and two 4 KiB sectors fit in usize on all supported hosts"
    )]
    fn read(elf: &ElfBytes<'_, LittleEndian>) -> io::Result<Self> {
        let (symbols, names) = elf
            .symbol_table()
            .map_err(invalid)?
            .ok_or_else(|| invalid("storage seeding requires the fm1-storage.x linker symbols"))?;
        let value = |name: &str| -> io::Result<usize> {
            let mut found = None;
            for symbol in symbols.iter() {
                if names.get_raw(symbol.st_name as usize).map_err(invalid)? != name.as_bytes() {
                    continue;
                }
                if symbol.st_shndx != abi::SHN_ABS || found.replace(symbol.st_value).is_some() {
                    return Err(invalid(format!("expected one absolute {name} symbol")));
                }
            }
            usize::try_from(found.ok_or_else(|| invalid(format!("missing linker symbol {name}")))?)
                .map_err(invalid)
        };
        let count = |name| -> io::Result<u8> {
            u8::try_from(value(name)?)
                .ok()
                .filter(|&n| n != 0)
                .ok_or_else(|| invalid(format!("{name} must be in 1..=255")))
        };
        let layout = Self {
            start: value("__fm1_storage_start")?,
            slots: count("__fm1_storage_slots")?,
            sectors: count("__fm1_storage_copy_sectors")?,
        };
        let size = usize::from(layout.slots) * 2 * layout.copy_bytes();
        if STORAGE_END.checked_sub(size) != Some(layout.start) {
            return Err(invalid("inconsistent fm1-storage.x reservation"));
        }
        Ok(layout)
    }
}

impl StorageImage {
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "the validated reservation bounds every slot and each copy contains at least one sector"
    )]
    pub(super) fn from_elf(
        elf: &ElfBytes<'_, LittleEndian>,
        seeds: &[StorageSeed],
        app_end: usize,
    ) -> io::Result<Self> {
        let layout = Layout::read(elf)?;
        if app_end > layout.start {
            return Err(invalid(
                "application overlaps the writable storage reservation",
            ));
        }
        if seeds.len() > usize::from(layout.slots) {
            return Err(invalid(format!(
                "{} seeds exceed {} storage slots",
                seeds.len(),
                layout.slots
            )));
        }

        // A firmware install writes a contiguous range. Include both copies
        // of every seeded slot, then stop before the first unseeded slot.
        let copy = layout.copy_bytes();
        let pair = 2 * copy;
        let capacity = copy - 2 * PAGE;
        let mut bytes = vec![0xff; seeds.len() * pair];
        for ((slot, seed), dest) in (0..layout.slots)
            .zip(seeds)
            .zip(bytes.chunks_exact_mut(pair))
        {
            let section = named_section(elf, &seed.section)?;
            if section.sh_type != abi::SHT_PROGBITS
                || section.sh_flags & u64::from(abi::SHF_ALLOC | abi::SHF_COMPRESSED) != 0
            {
                return Err(invalid(format!(
                    "{} must be an uncompressed, non-allocated PROGBITS section",
                    seed.section
                )));
            }
            let (payload, _) = elf.section_data(&section).map_err(invalid)?;
            if payload.len() > capacity {
                return Err(invalid(format!(
                    "{} ({} bytes) exceeds slot {slot} capacity {capacity}",
                    seed.section,
                    payload.len()
                )));
            }
            let first = &mut dest[..copy];
            first[..4].copy_from_slice(b"F1S2");
            first[4..8].copy_from_slice(&seed.owner);
            first[8..12].copy_from_slice(&[slot, layout.slots, layout.sectors, 0]);
            first[PAGE..PAGE + payload.len()].copy_from_slice(payload);

            // Store::save commits generation zero to copy A on a blank slot.
            // Store::load checks CRC-32/ISO-HDLC over payload, tag, then header.
            let length = u32::try_from(payload.len()).map_err(invalid)?;
            let mut header = [*b"DONE", 0u32.to_le_bytes(), length.to_le_bytes(), [0; 4]];
            let mut crc = RECORD_CRC.digest();
            crc.update(payload);
            crc.update(&first[..12]);
            crc.update(header[..3].as_flattened());
            header[3] = crc.finalize().to_le_bytes();
            first[copy - PAGE..][..16].copy_from_slice(header.as_flattened());
        }
        Ok(Self {
            start: layout.start,
            bytes,
        })
    }
}

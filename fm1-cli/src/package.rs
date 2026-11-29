//! Package the layout produced by fm1-assets.ld for M-Flasher and the emulator.

#[cfg(test)]
mod flash_layout;
mod fwsc;

use core::ops::Range;
use elf::{ElfBytes, abi, endian::LittleEndian, file::Class, section::SectionHeader};
use std::{
    fs,
    io::{self, Write},
    path::Path,
};
use tempfile::NamedTempFile;

const BOOT_AREA: usize = 0x4000;
const FLASH_WINDOW: u32 = 0x0200_0000;
const APP_OFFSET: u32 = 0x120;
const APP_AT: usize = APP_OFFSET as usize;
const ENTRY: u32 = FLASH_WINDOW + APP_OFFSET;
const SECTOR: usize = 0x1000;
const AREA_LIMIT: usize = 0xe0000 - BOOT_AREA;

fn invalid(message: impl core::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.to_string())
}

fn asset_section(elf: &ElfBytes<'_, LittleEndian>) -> io::Result<SectionHeader> {
    let (sections, names) = elf.section_headers_with_strtab().map_err(invalid)?;
    let names = names.ok_or_else(|| invalid("missing ELF section names"))?;
    let mut assets = None;
    for section in sections.into_iter().flatten() {
        if names.get_raw(section.sh_name as usize).map_err(invalid)? != b".fm1_assets" {
            continue;
        }
        if assets.replace(section).is_some() {
            return Err(invalid("duplicate .fm1_assets section"));
        }
    }
    let assets = assets.ok_or_else(|| invalid("missing .fm1_assets section"))?;
    if assets.sh_type != abi::SHT_PROGBITS
        || assets.sh_size == 0
        || assets.sh_flags & 7 != u64::from(abi::SHF_ALLOC)
    {
        return Err(invalid("expected nonempty read-only .fm1_assets"));
    }
    Ok(assets)
}

struct Regions<'a> {
    app: Vec<u8>,
    assets_at: usize,
    assets: &'a [u8],
}

// Translate ELF load addresses to byte ranges before using them as indices.
fn flash_range(address: u64, size: u64) -> io::Result<Range<usize>> {
    let start = address
        .checked_sub(u64::from(FLASH_WINDOW))
        .ok_or_else(|| invalid("load address below flash window"))?;
    let end = start
        .checked_add(size)
        .filter(|&end| end <= AREA_LIMIT as u64)
        .ok_or_else(|| invalid("load segment exceeds application flash"))?;
    Ok(usize::try_from(start).map_err(invalid)?..usize::try_from(end).map_err(invalid)?)
}

fn load_regions(bytes: &[u8]) -> io::Result<Regions<'_>> {
    let elf = ElfBytes::<LittleEndian>::minimal_parse(bytes).map_err(invalid)?;
    // The pi32v2 toolchain uses ELF machine number 0xf1.
    if elf.ehdr.class != Class::ELF32
        || elf.ehdr.e_type != abi::ET_EXEC
        || elf.ehdr.e_machine != 0xf1
        || elf.ehdr.e_entry != u64::from(ENTRY)
    {
        return Err(invalid(
            "expected a pi32v2 executable with entry 0x02000120",
        ));
    }
    let section = asset_section(&elf)?;
    let assets_at = flash_range(section.sh_addr, section.sh_size)?.start;
    if assets_at <= APP_AT || !assets_at.is_multiple_of(SECTOR) {
        return Err(invalid(
            "asset section is unaligned or outside application flash",
        ));
    }
    let mut loads: Vec<_> = elf
        .segments()
        .into_iter()
        .flatten()
        .filter(|p| p.p_type == abi::PT_LOAD && p.p_filesz != 0)
        .collect();
    loads.sort_unstable_by_key(|p| p.p_paddr);
    let mut app = Vec::new();
    let mut assets = None;
    for p in loads {
        let payload = elf.segment_data(&p).map_err(invalid)?;
        if p.p_paddr == section.sh_addr {
            if assets.is_some()
                || p.p_vaddr != p.p_paddr
                || p.p_flags & 7 != abi::PF_R
                || p.p_offset != section.sh_offset
                || p.p_filesz != section.sh_size
                || p.p_memsz != p.p_filesz
            {
                return Err(invalid("expected a dedicated read-only asset segment"));
            }
            assets = Some(payload);
        } else {
            // Initialized RAM and RAM-resident code have flash load addresses.
            let range = flash_range(p.p_paddr, p.p_filesz)?;
            let at = range
                .start
                .checked_sub(APP_AT)
                .ok_or_else(|| invalid("flash load precedes the application"))?;
            if at < app.len() || range.end > assets_at || p.p_filesz > p.p_memsz {
                return Err(invalid(format!(
                    "invalid flash load segment at {:#x}",
                    p.p_paddr
                )));
            }
            if app.is_empty()
                && (p.p_paddr != u64::from(ENTRY)
                    || p.p_vaddr != p.p_paddr
                    || p.p_flags & abi::PF_X == 0)
            {
                return Err(invalid("first executable segment must start at the entry"));
            }
            app.resize(at, 0xff);
            app.extend_from_slice(payload);
        }
    }
    let next_sector = APP_AT
        .checked_add(app.len())
        .and_then(|end| end.checked_next_multiple_of(SECTOR));
    if app.is_empty() || next_sector != Some(assets_at) {
        return Err(invalid(
            "assets must follow the last application load byte at the next sector",
        ));
    }
    Ok(Regions {
        app,
        assets_at,
        assets: assets.ok_or_else(|| invalid("missing asset load segment"))?,
    })
}

fn stage(path: &Path, bytes: &[u8]) -> io::Result<NamedTempFile> {
    let mut file = NamedTempFile::new_in(path.parent().unwrap_or(Path::new(".")))?;
    file.write_all(bytes)?;
    Ok(file)
}

#[expect(
    clippy::arithmetic_side_effects,
    reason = "load_regions bounds the installation to AREA_LIMIT, a whole number of sectors"
)]
pub(super) fn run(elf: &Path) -> io::Result<()> {
    let bin = elf.with_extension("bin");
    let fwsc = elf.with_extension("fwsc");
    if elf
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("bin") || ext.eq_ignore_ascii_case("fwsc"))
    {
        return Err(invalid(
            "input ELF must have a different name from its outputs",
        ));
    }
    let bytes = fs::read(elf)?;
    let regions = load_regions(&bytes)?;
    let (raw, package) = fwsc::build(&regions);
    let raw_file = stage(&bin, &raw)?;
    let package_file = stage(&fwsc, &package)?;
    raw_file.persist(bin)?;
    package_file.persist(fwsc)?;
    let end = (regions.assets_at + regions.assets.len()).next_multiple_of(SECTOR);
    println!(
        "app.bin {} bytes, assets.bin {} bytes at physical {:#x}, installation ends at {:#x}, {} whole-sector bytes free",
        regions.app.len(),
        regions.assets.len(),
        BOOT_AREA + regions.assets_at,
        BOOT_AREA + end,
        AREA_LIMIT - end
    );
    Ok(())
}

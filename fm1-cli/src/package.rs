//! Package linked FM-1 firmware for M-Flasher and the emulator.

#[cfg(test)]
mod flash_layout;
mod fwsc;
mod hub;
mod storage;

pub(super) use storage::StorageSeed;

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
const STOCK_LIMIT: usize = 0x93000 - BOOT_AREA;

fn invalid(message: impl core::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.to_string())
}

fn named_section(elf: &ElfBytes<'_, LittleEndian>, name: &str) -> io::Result<SectionHeader> {
    let (sections, names) = elf.section_headers_with_strtab().map_err(invalid)?;
    let names = names.ok_or_else(|| invalid("missing ELF section names"))?;
    let mut found = None;
    for section in sections.into_iter().flatten() {
        if names.get_raw(section.sh_name as usize).map_err(invalid)? != name.as_bytes() {
            continue;
        }
        if found.replace(section).is_some() {
            return Err(invalid(format!("duplicate {name} section")));
        }
    }
    found.ok_or_else(|| invalid(format!("missing {name} section")))
}

fn asset_section(elf: &ElfBytes<'_, LittleEndian>) -> io::Result<SectionHeader> {
    let assets = named_section(elf, ".fm1_assets")?;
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
    assets: Option<(usize, &'a [u8])>,
    storage: Option<storage::StorageImage>,
}

#[expect(
    clippy::arithmetic_side_effects,
    reason = "load_regions bounds each region to AREA_LIMIT"
)]
impl Regions<'_> {
    fn app_area_len(&self) -> usize {
        self.assets
            .map_or(APP_AT + self.app.len(), |(at, data)| at + data.len())
    }

    fn app_flash_end(&self) -> usize {
        BOOT_AREA + self.app_area_len().next_multiple_of(SECTOR)
    }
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

fn load_regions<'a>(
    bytes: &'a [u8],
    app_only: bool,
    seeds: &[StorageSeed],
) -> io::Result<Regions<'a>> {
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
    let section = if app_only {
        if elf
            .section_header_by_name(".fm1_assets")
            .map_err(invalid)?
            .is_some()
        {
            return Err(invalid("ELF contains XIP assets; omit --app-only"));
        }
        None
    } else {
        Some(asset_section(&elf)?)
    };
    let app_limit = if let Some(s) = section {
        let at = flash_range(s.sh_addr, s.sh_size)?.start;
        if at <= APP_AT || !at.is_multiple_of(SECTOR) {
            return Err(invalid(
                "asset section is unaligned or outside application flash",
            ));
        }
        at
    } else {
        STOCK_LIMIT
    };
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
        if let Some(section) = section.filter(|s| p.p_paddr == s.sh_addr) {
            if assets.is_some()
                || p.p_vaddr != p.p_paddr
                || p.p_flags & 7 != abi::PF_R
                || p.p_offset != section.sh_offset
                || p.p_filesz != section.sh_size
                || p.p_memsz != p.p_filesz
            {
                return Err(invalid("expected a dedicated read-only asset segment"));
            }
            assets = Some((app_limit, payload));
        } else {
            // Initialized RAM and RAM-resident code have flash load addresses.
            let range = flash_range(p.p_paddr, p.p_filesz)?;
            let at = range
                .start
                .checked_sub(APP_AT)
                .ok_or_else(|| invalid("flash load precedes the application"))?;
            if at < app.len() || range.end > app_limit || p.p_filesz > p.p_memsz {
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
    if app.is_empty() {
        return Err(invalid("missing application load segment"));
    }
    if section.is_some() && (assets.is_none() || next_sector != Some(app_limit)) {
        return Err(invalid(
            "assets must follow the last application load byte at the next sector",
        ));
    }
    let mut regions = Regions {
        app,
        assets,
        storage: None,
    };
    if !seeds.is_empty() {
        regions.storage = Some(storage::StorageImage::from_elf(
            &elf,
            seeds,
            regions.app_flash_end(),
        )?);
    }
    Ok(regions)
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
pub(super) fn run(
    elf: &Path,
    product_id: Option<&str>,
    hub_source: Option<&Path>,
    app_only: bool,
    seeds: &[StorageSeed],
) -> io::Result<()> {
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
    let regions = load_regions(&bytes, app_only, seeds)?;
    let elf = ElfBytes::<LittleEndian>::minimal_parse(&bytes).map_err(invalid)?;
    let embedded = elf
        .section_header_by_name(".fm1_product_id")
        .map_err(invalid)?
        .map(|s| {
            elf.section_data(&s)
                .map_err(invalid)
                .and_then(|(bytes, _)| core::str::from_utf8(bytes).map_err(invalid))
        })
        .transpose()?;
    if product_id.zip(embedded).is_some_and(|(a, b)| a != b) {
        return Err(invalid(
            "--product-id differs from the firmware's FM1_PRODUCT_ID",
        ));
    }
    if hub_source.is_some() && embedded.is_none() {
        return Err(invalid(
            "Firmware Hub packaging requires a linked firmware-update service built with FM1_PRODUCT_ID set",
        ));
    }
    let id = embedded.or(product_id).unwrap_or("FM-1_901");
    fwsc::validate_product_id(id)?;
    let (raw, flash) = fwsc::flash(&regions, hub_source.is_some());
    let loader = hub_source
        .map(|src| hub::loader(src, flash.len()))
        .transpose()?;
    let package = fwsc::wrap(&flash, id, loader.as_deref());
    let raw_file = stage(&bin, &raw)?;
    let package_file = stage(&fwsc, &package)?;
    raw_file.persist(bin)?;
    package_file.persist(fwsc)?;
    if let Some((at, assets)) = regions.assets {
        let end = regions.app_flash_end();
        let (limit, installed) = regions
            .storage
            .as_ref()
            .map_or((BOOT_AREA + AREA_LIMIT, end), |s| {
                (s.start, s.start + s.bytes.len())
            });
        println!(
            "app.bin {} bytes, assets.bin {} bytes at physical {:#x}, installation ends at {installed:#x}, {} whole-sector bytes free",
            regions.app.len(),
            assets.len(),
            BOOT_AREA + at,
            limit - end
        );
    } else {
        println!("app.bin {} bytes, entry {ENTRY:#x}", regions.app.len());
    }
    if let Some(s) = &regions.storage {
        println!(
            "{} factory slot(s) at physical {:#x}..{:#x}",
            seeds.len(),
            s.start,
            s.start + s.bytes.len()
        );
    }
    Ok(())
}

pub(super) fn unpack(package: &Path, output: &Path) -> io::Result<()> {
    if output.try_exists()? && fs::canonicalize(package)? == fs::canonicalize(output)? {
        return Err(invalid("the raw output must differ from the input package"));
    }
    let (product_id, app) = fwsc::application(&fs::read(package)?)?;
    stage(output, &app)?.persist(output)?;
    println!(
        "{}: {} application bytes ({product_id})",
        package.display(),
        app.len()
    );
    Ok(())
}

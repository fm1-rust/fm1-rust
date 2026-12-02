//! M-Flasher format from Julius Vitkauskas's pi32v2-isa FM-1 packager (MIT-0).

use super::{APP_AT, APP_OFFSET, BOOT_AREA, ENTRY, Regions, SECTOR, invalid};
use std::io;

fn step(state: u16) -> u16 {
    (state << 1) ^ if state & 0x8000 != 0 { 0x1021 } else { 0 }
}

pub(super) fn crc16(bytes: &[u8]) -> u16 {
    let mut crc = 0;
    for &byte in bytes {
        crc ^= u16::from(byte) << 8;
        for _ in 0..8 {
            crc = step(crc);
        }
    }
    crc
}

fn enc(bytes: &mut [u8], mut key: u16) {
    for byte in bytes {
        *byte ^= key.to_le_bytes()[0];
        key = step(key);
    }
}

fn area_crypt(area: &mut [u8]) {
    // The key uses the low 16 bits of each 32-byte line's word address.
    let mut word_address = 0u16;
    for line in area.chunks_mut(32) {
        enc(line, 0x980f ^ word_address);
        word_address = word_address.wrapping_add(8);
    }
}

const MARKER_PADDING: u8 = 0x7d;

pub(super) fn validate_product_id(id: &str) -> io::Result<()> {
    if id.strip_prefix("FM-1_").is_some_and(|digits| {
        (3..=8).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit())
    }) {
        Ok(())
    } else {
        Err(invalid(
            "expected product ID FM-1_ followed by 3 to 8 ASCII digits",
        ))
    }
}

fn identity_markers(id: &str) -> impl Iterator<Item = u8> {
    id.bytes()
        .zip(1u8..)
        .map(|(c, n)| c.wrapping_add(n))
        .chain(core::iter::repeat(MARKER_PADDING))
}

fn record(name: &[u8], address: u32, len: usize, attribute: u8, data_crc: u16) -> [u8; 32] {
    let mut record = [0; 32];
    record[2..4].copy_from_slice(&data_crc.to_le_bytes());
    record[4..8].copy_from_slice(&address.to_le_bytes());
    let len = u32::try_from(len).expect("record fits in application flash");
    record[8..12].copy_from_slice(&len.to_le_bytes());
    record[12] = attribute;
    record[13] = 0xff;
    record[16..][..name.len()].copy_from_slice(name);
    let crc = crc16(&record[2..]);
    record[..2].copy_from_slice(&crc.to_le_bytes());
    record
}

#[expect(
    clippy::arithmetic_side_effects,
    reason = "load_regions bounds both regions to the sector-aligned application flash limit"
)]
pub(super) fn flash(regions: &Regions<'_>, hub: bool) -> (Vec<u8>, Vec<u8>) {
    let app = &regions.app;
    let end = regions.app_area_len();
    let mut flash = vec![0xff; BOOT_AREA + end.next_multiple_of(SECTOR)];
    if hub {
        flash[..BOOT_AREA].copy_from_slice(super::hub::BOOT);
    }
    let installed_end = regions
        .storage
        .as_ref()
        .map_or(flash.len(), |s| s.start + s.bytes.len());
    let area = &mut flash[BOOT_AREA..];
    if let Some((at, assets)) = regions.assets {
        // XIP assets leave sector slack physically erased. The stock single-file
        // format encrypts the erased padding along with the rest of the area.
        area_crypt(area);
        area[at..end].copy_from_slice(assets);
    }
    area[..APP_AT].fill(0xff);
    area[APP_AT..][..app.len()].copy_from_slice(app);
    area[32..64].copy_from_slice(&record(b"app.bin", APP_OFFSET, app.len(), 0x82, crc16(app)));
    if let Some((at, assets)) = regions.assets {
        area[64..96].copy_from_slice(&record(
            b"assets.bin",
            u32::try_from(at).expect("assets fit in flash"),
            assets.len(),
            0x82,
            crc16(assets),
        ));
    }
    if hub {
        // Stock firmware consults VM in the incoming directory to stage ota.bin.
        // End VM at V15's BTIF boundary, above the last installable byte.
        let start = installed_end.max(0x93000);
        let mut vm = record(
            b"VM\0\xff\xff\xff\xff\xff\xff\xff\xff\xff\0\x80\0\0",
            u32::try_from(start).expect("flash offset"),
            0xe9000 - start,
            0x12,
            0xffff,
        );
        vm[13] = 0x80;
        vm[14] = 1; // last directory entry
        let crc = crc16(&vm[2..]);
        vm[..2].copy_from_slice(&crc.to_le_bytes());
        let at = if regions.assets.is_some() { 96 } else { 64 };
        area[at..at + 32].copy_from_slice(&vm);
    }
    let head = record(b"app_area_head", ENTRY, end, 0x83, crc16(&area[32..end]));
    area[..32].copy_from_slice(&head);

    let mut raw = area[APP_AT..end].to_vec();
    area_crypt(area);
    if let Some(storage) = &regions.storage {
        // Writes to the BSP store are physical SPI NOR writes. Append their
        // plaintext after encrypting the application and sealing its directory.
        flash.resize(storage.start, 0xff);
        raw.resize(storage.start - BOOT_AREA - APP_AT, 0xff);
        flash.extend_from_slice(&storage.bytes);
        raw.extend_from_slice(&storage.bytes);
    }
    (raw, flash)
}

// Validate each enclosing record before trusting an inner length or emitting bytes.
pub(super) fn application(package: &[u8]) -> io::Result<(String, Vec<u8>)> {
    let (blocks, rest) = package
        .split_at_checked(20 * 48)
        .ok_or_else(|| invalid("short FWSC"))?;
    let mut image = Vec::with_capacity(package.len());
    let mut product_id = String::new();
    let mut padding = false;
    for (block, n) in blocks.as_chunks::<48>().0.iter().zip(1u8..) {
        let marker = block[47];
        if marker == MARKER_PADDING {
            padding = true;
        } else if padding {
            return Err(invalid("unexpected product ID marker after padding"));
        } else {
            product_id.push(char::from(marker.wrapping_sub(n)));
        }
        image.extend_from_slice(&block[..47]);
    }
    validate_product_id(&product_id)?;
    image.extend_from_slice(rest);
    let image_size = image.len();
    let (head, body) = image.split_at_mut(64);
    enc(head, 0xffff);
    let count = usize::from(word(head, 8));
    if !(1..=2).contains(&count) {
        return Err(invalid("expected a flash package with at most one updater"));
    }
    let files = &mut body[..count * 80];
    if &head[16..22] != b"AC791N"
        || word(head, 0) != crc16(&head[2..])
        || word(head, 2) != crc16(files)
        || address(head, 4) != image_size
    {
        return Err(invalid("bad package header"));
    }
    let mut end = 0x400usize;
    let mut flash_range = 0..0;
    for (i, file) in files.as_chunks_mut::<80>().0.iter_mut().enumerate() {
        enc(file, 0xffff);
        let start = address(file, 8);
        let size = address(file, 12);
        let (kind, name): (u16, &[u8]) = if i == 0 {
            (0, b"flash.bin")
        } else {
            (100, b"ota.bin")
        };
        let valid = if count == 1 {
            // Legacy single-member containers can place flash.bin anywhere
            // after the directory and may carry trailing padding.
            file[64..].starts_with(name) && start >= 144 && size == address(file, 16)
        } else {
            word(file, 0) == kind
                && usize::from(word(file, 2)) == i
                && file[64..]
                    .strip_prefix(name)
                    .is_some_and(|p| p.iter().all(|&b| b == 0))
                && start == end
                && size != 0
                && size.checked_next_multiple_of(32) == Some(address(file, 16))
        };
        if !valid {
            return Err(invalid("bad package member"));
        }
        end = start
            .checked_add(size)
            .filter(|&e| e <= image_size)
            .ok_or_else(|| invalid("short package payload"))?;
        if i == 0 {
            flash_range = start..end;
        }
    }
    if count == 2 && end != image_size {
        return Err(invalid("unexpected package tail"));
    }
    for (i, file) in image[64..]
        .as_chunks::<80>()
        .0
        .iter()
        .take(count)
        .enumerate()
    {
        let start = address(file, 8);
        let member = &image[start..][..address(file, 12)];
        if crc16(member) != word(file, 4) {
            return Err(invalid("bad package payload CRC"));
        }
        if i == 1 {
            super::hub::check_loader(member)?;
        }
    }
    let flash = &mut image[flash_range];
    let (boot, area) = flash
        .split_at_mut_checked(BOOT_AREA)
        .ok_or_else(|| invalid("short boot area"))?;
    if (count == 1 && !boot.iter().all(|&b| b == 0xff)) || (count == 2 && boot != super::hub::BOOT)
    {
        return Err(invalid("unexpected boot-area contents"));
    }
    area_crypt(area);
    let records = area.get(..64).ok_or_else(|| invalid("short app records"))?;
    let (head, file) = records.split_at(32);
    let area = area
        .get(..address(head, 8))
        .filter(|b| b.len() >= APP_AT)
        .ok_or_else(|| invalid("bad app area length"))?;
    if !valid_record(head, b"app_area_head")
        || address(head, 4) != ENTRY as usize
        || crc16(&area[32..]) != word(head, 2)
    {
        return Err(invalid("bad app area"));
    }
    if !valid_record(file, b"app.bin") || address(file, 4) != APP_AT {
        return Err(invalid("bad app record"));
    }
    let app = area[APP_AT..]
        .get(..address(file, 8))
        .ok_or_else(|| invalid("short application"))?;
    if crc16(app) != word(file, 2) {
        return Err(invalid("bad application CRC"));
    }
    Ok((product_id, app.to_vec()))
}

fn valid_record(record: &[u8], name: &[u8]) -> bool {
    word(record, 0) == crc16(&record[2..])
        && record[16..]
            .strip_prefix(name)
            .is_some_and(|pad| pad.iter().all(|&b| b == 0))
}

fn word(record: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes(
        record[offset..][..2]
            .try_into()
            .expect("complete fixed-length record"),
    )
}

fn address(record: &[u8], offset: usize) -> usize {
    u32::from_le_bytes(
        record[offset..][..4]
            .try_into()
            .expect("complete fixed-length record"),
    ) as usize
}

fn member(kind: u16, index: u16, offset: u32, name: &[u8], bytes: &[u8]) -> [u8; 80] {
    let size = u32::try_from(bytes.len()).expect("member fits in the FWSC length field");
    let mut file = [0; 0x50];
    file[..2].copy_from_slice(&kind.to_le_bytes());
    file[2..4].copy_from_slice(&index.to_le_bytes());
    file[4..6].copy_from_slice(&crc16(bytes).to_le_bytes());
    file[8..12].copy_from_slice(&offset.to_le_bytes());
    file[12..16].copy_from_slice(&size.to_le_bytes());
    file[16..20].copy_from_slice(&size.next_multiple_of(32).to_le_bytes());
    file[0x40..][..name.len()].copy_from_slice(name);
    enc(&mut file, 0xffff);
    file
}

#[expect(
    clippy::arithmetic_side_effects,
    reason = "At most two members, bounded by the 1 MiB flash and 20 KiB staging area."
)]
pub(super) fn wrap(flash: &[u8], product_id: &str, loader: Option<&[u8]>) -> Vec<u8> {
    const FLASH_OFFSET: u32 = 0x400;
    let mut files = member(0, 0, FLASH_OFFSET, b"flash.bin", flash).to_vec();
    let flash_end = FLASH_OFFSET + u32::try_from(flash.len()).expect("sector-aligned flash");
    if let Some(loader) = loader {
        files.extend_from_slice(&member(100, 1, flash_end, b"ota.bin", loader));
    }
    let mut head = [0; 0x40];
    head[2..4].copy_from_slice(&crc16(&files).to_le_bytes());
    let image_size = flash_end
        + u32::try_from(loader.unwrap_or_default().len()).expect("loader fits in staging");
    head[4..8].copy_from_slice(&image_size.to_le_bytes());
    head[8..10].copy_from_slice(&(1 + u16::from(loader.is_some())).to_le_bytes());
    head[10..12].copy_from_slice(&4u16.to_le_bytes());
    head[12..14].copy_from_slice(&0x0200u16.to_le_bytes());
    head[16..22].copy_from_slice(b"AC791N");
    let crc = crc16(&head[2..]);
    head[..2].copy_from_slice(&crc.to_le_bytes());
    enc(&mut head, 0xffff);

    let mut prefix = [0xff; FLASH_OFFSET as usize];
    prefix[..0x40].copy_from_slice(&head);
    prefix[0x40..][..files.len()].copy_from_slice(&files);
    // Interleave the twenty model-identity markers with the first 940 bytes.
    let mut result = Vec::with_capacity(flash.len().saturating_add(FLASH_OFFSET as usize + 20));
    for (chunk, marker) in prefix[..20 * 47]
        .as_chunks::<47>()
        .0
        .iter()
        .zip(identity_markers(product_id))
    {
        result.extend_from_slice(chunk);
        result.push(marker);
    }
    result.extend_from_slice(&prefix[20 * 47..]);
    result.extend_from_slice(flash);
    result.extend_from_slice(loader.unwrap_or_default());
    result
}

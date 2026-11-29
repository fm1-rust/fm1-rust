//! M-Flasher format from pi32v2-isa/tools/hwtest/fm1app.py (Julius Vitkauskas, MIT-0).

use super::{APP_AT, APP_OFFSET, BOOT_AREA, ENTRY, Regions, SECTOR};

fn step(state: u16) -> u16 {
    (state << 1) ^ if state & 0x8000 != 0 { 0x1021 } else { 0 }
}

fn crc16(bytes: &[u8]) -> u16 {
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
pub(super) fn build(regions: &Regions<'_>) -> (Vec<u8>, Vec<u8>) {
    let app = &regions.app;
    let assets_at = regions.assets_at;
    let assets = regions.assets;
    let end = assets_at + assets.len();
    let mut flash = vec![0xff; BOOT_AREA + end.next_multiple_of(SECTOR)];
    let area = &mut flash[BOOT_AREA..];
    // Start from decoded erased flash so sector slack stays physically erased.
    area_crypt(area);
    area[..APP_AT].fill(0xff);
    area[APP_AT..][..app.len()].copy_from_slice(app);
    area[assets_at..end].copy_from_slice(assets);
    area[32..64].copy_from_slice(&record(b"app.bin", APP_OFFSET, app.len(), 0x82, crc16(app)));
    area[64..96].copy_from_slice(&record(
        b"assets.bin",
        u32::try_from(assets_at).expect("assets start within application flash"),
        assets.len(),
        0x82,
        crc16(assets),
    ));
    let head = record(b"app_area_head", ENTRY, end, 0x83, crc16(&area[32..end]));
    area[..32].copy_from_slice(&head);

    let raw = area[APP_AT..end].to_vec();
    area_crypt(area);
    (raw, wrap(&flash))
}

fn wrap(flash: &[u8]) -> Vec<u8> {
    const FLASH_OFFSET: u32 = 0x400;
    let size = u32::try_from(flash.len()).expect("flash fits in the FWSC length field");
    let mut file = [0; 0x50];
    file[4..6].copy_from_slice(&crc16(flash).to_le_bytes());
    file[8..12].copy_from_slice(&FLASH_OFFSET.to_le_bytes());
    file[12..16].copy_from_slice(&size.to_le_bytes());
    file[16..20].copy_from_slice(&size.to_le_bytes());
    file[0x40..0x49].copy_from_slice(b"flash.bin");
    enc(&mut file, 0xffff);

    let mut head = [0; 0x40];
    head[2..4].copy_from_slice(&crc16(&file).to_le_bytes());
    let image_size = size
        .checked_add(FLASH_OFFSET)
        .expect("FM-1 image fits in u32");
    head[4..8].copy_from_slice(&image_size.to_le_bytes());
    head[8..10].copy_from_slice(&1u16.to_le_bytes());
    head[10..12].copy_from_slice(&4u16.to_le_bytes());
    head[12..14].copy_from_slice(&0x0200u16.to_le_bytes());
    head[16..22].copy_from_slice(b"AC791N");
    let crc = crc16(&head[2..]);
    head[..2].copy_from_slice(&crc.to_le_bytes());
    enc(&mut head, 0xffff);

    let mut prefix = [0xff; FLASH_OFFSET as usize];
    prefix[..0x40].copy_from_slice(&head);
    prefix[0x40..0x90].copy_from_slice(&file);
    // Interleave the twenty model-identity markers with the first 940 bytes.
    let mut result = Vec::with_capacity(flash.len().saturating_add(FLASH_OFFSET as usize + 20));
    let identity = b"FM-1_901"
        .iter()
        .zip(1u8..)
        .map(|(&c, position)| c.wrapping_add(position));
    for (chunk, marker) in prefix[..20 * 47]
        .as_chunks::<47>()
        .0
        .iter()
        .zip(identity.chain(core::iter::repeat(0x7d)))
    {
        result.extend_from_slice(chunk);
        result.push(marker);
    }
    result.extend_from_slice(&prefix[20 * 47..]);
    result.extend_from_slice(flash);
    result
}

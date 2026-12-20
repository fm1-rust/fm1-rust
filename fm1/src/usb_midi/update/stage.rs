// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Leo Kuroshita (@kurogedelic), Hügelton Instruments
//! Felucca M-UPGRADE stage one. Validate the UFW directory and writer before
//! touching NOR. The SPL may see the loader only after its body, JLFS header,
//! and the host's confirmation have all checked out.
//!
//! Format reference: hugelton/felucca-bsp, chip/ota.c at 1469240242ff.

#![forbid(unsafe_code)]

use core::convert::Infallible;
use crc::{CRC_16_XMODEM, Crc, NoTable};

#[cfg(test)]
mod tests;

const CRC: Crc<u16, NoTable> = Crc::<u16, NoTable>::new(&CRC_16_XMODEM);
const AREA: u32 = 0xe0000;
const SIZE: u32 = 0x5000;
const RECORD: u32 = AREA + SIZE - 0x100;
const CHUNK: usize = 512;

pub(super) trait Host {
    /// Fill one package range, at most 512 bytes, or fail the whole read.
    fn read(&mut self, address: u32, bytes: &mut [u8]) -> Result<(), ()>;
}

pub(super) trait Storage {
    fn erase(&mut self, offset: u32) -> Result<(), ()>;
    fn program(&mut self, offset: u32, bytes: &[u8]) -> Result<(), ()>;
    fn read(&mut self, offset: u32, bytes: &mut [u8]) -> Result<(), ()>;
    /// Either reset with the verified record or return with interrupts restored.
    fn commit(&mut self, record: &[u8; 112]) -> Result<Infallible, ()>;
}

// All field offsets below are within fixed-size headers. Variable lengths
// are checked before slicing the directory or streaming a payload.
fn le16(bytes: &[u8]) -> u16 {
    u16::from_le_bytes([bytes[0], bytes[1]])
}

fn le32(bytes: &[u8]) -> u32 {
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

fn valid(header: &[u8]) -> bool {
    le16(header) == CRC.checksum(&header[2..])
}

fn seal(header: &mut [u8]) {
    let crc = CRC.checksum(&header[2..]);
    header[..2].copy_from_slice(&crc.to_le_bytes());
}

// JieLi restarts ENC at every directory entry and each BANKCB header.
// The BANKCB payload keeps its state across USB reads. Each byte uses the
// low eight bits before advancing the 16-bit register by one polynomial step.
fn decode_from(bytes: &mut [u8], mut state: u16) -> u16 {
    for byte in bytes {
        *byte ^= state.to_le_bytes()[0];
        state = (state << 1) ^ if state & 0x8000 != 0 { 0x1021 } else { 0 };
    }
    state
}

fn decode(bytes: &mut [u8]) {
    decode_from(bytes, 0xffff);
}

#[derive(Clone, Copy, Default)]
struct Entry {
    offset: u32,
    len: u32,
}

fn directory(host: &mut impl Host, buf: &mut [u8; 1024]) -> Result<(Entry, Entry), i32> {
    host.read(0, &mut buf[..CHUNK]).map_err(|()| -1)?;
    host.read(512, &mut buf[CHUNK..]).map_err(|()| -1)?;

    // The first CRC covers the decoded header. The second covers the
    // still-encoded entries, each 80 bytes after the 64-byte header.
    let (header, bytes) = buf.split_at_mut(64);
    decode(header);
    let count = usize::from(le16(&header[8..]));
    if !valid(header) || !(1..=11).contains(&count) {
        return Err(-2);
    }
    let entries = &mut bytes[..count * 80];
    if CRC.checksum(entries) != le16(&header[2..]) {
        return Err(-2);
    }
    let mut image = Entry::default();
    let mut writer = Entry::default();
    for entry in entries.as_chunks_mut::<80>().0 {
        decode(entry);
        let file = Entry {
            offset: le32(&entry[8..]),
            len: le32(&entry[12..]),
        };
        match le16(entry) {
            0 => image = file,
            100 => writer = file,
            _ => (),
        }
    }
    if writer.offset == 0 {
        return Err(-3);
    }
    Ok((writer, image))
}

// Use the same bounded chunks for the host stream and NOR readback. Only
// the final chunk may be short. Callers have already bounded the file size.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "offset is strictly below len"
)]
fn chunks(
    len: u32,
    buf: &mut [u8],
    mut visit: impl FnMut(u32, &mut [u8]) -> Result<(), i32>,
) -> Result<(), i32> {
    for offset in (0..len).step_by(CHUNK) {
        let n = (len - offset).min(512) as usize;
        visit(offset, &mut buf[..n])?;
    }
    Ok(())
}

// A writer other than Felucca's can replace the first 16 KiB of flash.
// Check the ROM's flash header, boot record, and single-bank BANKCB image
// before letting such a writer run. A named board must be this FM-1.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "the full image range fits u32 and the file ends within its first 16 KiB"
)]
fn check_boot(host: &mut impl Host, image: Entry, buf: &mut [u8]) -> Result<(), i32> {
    if image.len < 0x4000 || image.offset.checked_add(image.len).is_none() {
        return Err(-5);
    }
    host.read(image.offset, &mut buf[..64]).map_err(|()| -4)?;
    let (header, record) = buf[..64].split_at_mut(32);
    decode(header);
    decode(record);
    let file_crc = le16(&record[2..]);
    let len = le32(&record[8..]);
    if !valid(header)
        || !valid(record)
        || le32(&record[4..]) != 0xa0
        || record[12] != 0
        || !(16 + 0x50..=0x4000 - 0xa0).contains(&len)
    {
        return Err(-5);
    }

    // The record covers header + payload. The BANKCB header also carries a
    // checksum of just the payload, whose ENC stream starts afresh at +16.
    let mut file = CRC.digest();
    let mut payload = CRC.digest();
    let mut payload_crc = 0;
    let mut state = 0xffff;
    chunks(len, buf, |offset, chunk| {
        host.read(image.offset + 0xa0 + offset, chunk)
            .map_err(|()| -4)?;
        let data = if offset == 0 {
            let (bank, data) = chunk.split_at_mut(16);
            decode(bank);
            if CRC.checksum(&bank[..14]) != le16(&bank[14..])
                || le16(bank) != 1
                || u32::from(le16(&bank[2..])) + 16 != len
                || le32(&bank[4..]) != 0x01c0_2000
                || le32(&bank[8..]) != 16
            {
                return Err(-5);
            }
            payload_crc = le16(&bank[12..]);
            file.update(bank);
            data
        } else {
            chunk
        };
        state = decode_from(data, state);
        if offset == 0 && &data[0x40..0x48] == b"AC79BLID" && &data[0x48..0x4c] != b"fm1\0" {
            return Err(-5);
        }
        file.update(data);
        payload.update(data);
        Ok(())
    })?;
    if payload.finalize() != payload_crc || file.finalize() != file_crc {
        return Err(-5);
    }
    Ok(())
}

#[derive(PartialEq, Eq)]
struct Loader {
    len: u32,
    crc: u16,
    app_only: bool,
}

fn loader(host: &mut impl Host, writer: Entry, buf: &mut [u8]) -> Result<Loader, i32> {
    if writer.offset.checked_add(writer.len.max(512)).is_none() {
        return Err(-7);
    }
    host.read(writer.offset, buf).map_err(|()| -6)?;
    let outer = &buf[..32];
    let inner = &buf[32..64];
    let len = le32(&outer[8..]);
    // The JLFS body includes the inner header. Leave room for the staged
    // header and the SPL's record at the end of the last sector.
    if !valid(outer)
        || le32(&outer[4..]) != 32
        || outer[12] != 0x41
        || !(32..=SIZE - 0x200).contains(&len)
        || writer.len.checked_sub(32) != Some(len)
        || !valid(inner)
        || le32(&inner[8..]) != 0x01c0_a800
    {
        return Err(-7);
    }

    // Felucca's crt0_ldr.S puts its marker in the first 64 LZ4 literals.
    // Only that loader, within its expected expansion limit, skips the
    // boot-area check. Keep the search within the declared writer.
    let literals = &buf[..(writer.len as usize).min(0x88)];
    let app_only = le32(&inner[4..]) <= 0x14000
        && literals.get(0x48..).is_some_and(|bytes| {
            bytes
                .windows(16)
                .any(|window| window == b"FELUCCA-LOADER-1")
        });
    Ok(Loader {
        len,
        crc: le16(&outer[2..]),
        app_only,
    })
}

fn erase(flash: &mut impl Storage) -> Result<(), i32> {
    // Invalidate the record first. Stop on the first failure so that an
    // unerased record can still point to an intact recovery loader.
    for offset in (AREA..AREA + SIZE).step_by(0x1000).rev() {
        flash.erase(offset).map_err(|()| -8)?;
    }
    Ok(())
}

fn write_verified<const N: usize>(
    flash: &mut impl Storage,
    offset: u32,
    bytes: &[u8; N],
) -> Result<(), ()> {
    let mut back = [0; N];
    flash.program(offset, bytes)?;
    flash.read(offset, &mut back)?;
    if &back != bytes {
        return Err(());
    }
    Ok(())
}

#[expect(
    clippy::arithmetic_side_effects,
    reason = "loader() checked the entire writer range and bounded its body below SIZE - 32"
)]
fn stage(
    host: &mut impl Host,
    flash: &mut impl Storage,
    writer: Entry,
    loader: Loader,
    buf: &mut [u8],
) -> Result<Infallible, i32> {
    erase(flash)?;
    let mut sent = CRC.digest();
    chunks(loader.len, buf, |offset, chunk| {
        host.read(writer.offset + 32 + offset, chunk)
            .map_err(|()| -9)?;
        sent.update(chunk);
        flash.program(AREA + 32 + offset, chunk).map_err(|()| -10)
    })?;
    if sent.finalize() != loader.crc {
        return Err(-11);
    }

    let mut stored = CRC.digest();
    chunks(loader.len, buf, |offset, chunk| {
        flash.read(AREA + 32 + offset, chunk).map_err(|()| -11)?;
        stored.update(chunk);
        Ok(())
    })?;
    if stored.finalize() != loader.crc {
        return Err(-11);
    }

    // Publish the JLFS header last, after verifying the entire body.
    let mut header = [0; 32];
    header[2..4].fill(0xff);
    header[4..8].copy_from_slice(&AREA.to_le_bytes());
    header[8..12].copy_from_slice(&writer.len.to_le_bytes());
    header[12..16].copy_from_slice(&[0x41, 0xff, 0xff, 0xff]);
    header[16..26].copy_from_slice(b"LOADER.BIN");
    seal(&mut header);
    write_verified(flash, AREA, &header).map_err(|()| -12)?;

    let mut ack = [0; 8];
    if !(0..4).any(|_| host.read(0xe000_0000, &mut ack).is_ok() && &ack == b"success\0") {
        return Err(-13);
    }

    // The SPL checks only the first 80 bytes of the 112-byte handoff.
    // Write identical, zero-padded copies to NOR and retained RAM.
    let mut record = [0; 112];
    record[2..8].copy_from_slice(&[0x0d, 0x5a, 0x01, 0x5a, 0x41, 0x54]);
    record[8..20].copy_from_slice(b"ota-FM-1_015");
    record[72..76].copy_from_slice(&AREA.to_le_bytes());
    seal(&mut record[..80]);
    write_verified(flash, RECORD, &record).map_err(|()| -14)?;
    flash.commit(&record).map_err(|()| -17)
}

pub(super) fn install(host: &mut impl Host, flash: &mut impl Storage) -> Result<Infallible, i32> {
    // Reuse the UFW directory storage for all subsequent transfers.
    let mut buf = [0; 1024];
    let (writer, image) = directory(host, &mut buf)?;
    let chunk = &mut buf[..CHUNK];
    let checked = loader(host, writer, chunk)?;
    if image.offset != 0 && !checked.app_only {
        check_boot(host, image, chunk)?;
    }
    // Keep Felucca's second loader read before erase. Reject a changed
    // length, body checksum, or writer classification before touching NOR.
    if loader(host, writer, chunk)? != checked {
        return Err(-7);
    }
    stage(host, flash, writer, checked, chunk).inspect_err(|_| {
        // Once staging begins, every returning path must attempt withdrawal.
        // Keep the original failure code even when the cleanup erase fails.
        let _ = erase(flash);
    })
}

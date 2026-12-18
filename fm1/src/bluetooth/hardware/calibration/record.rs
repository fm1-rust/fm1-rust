// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Measured WL82 trim record 187, following Felucca's `fm1_rf_cal.h`.
//!
//! The startup program consumes the same calibration in four formats.
//! Store its 64-byte payload once, followed by a little-endian CRC and
//! two zero bytes. Convert each field only when applying a script word.

#![forbid(unsafe_code)]

use crc::{CRC_16_XMODEM, Crc, NoTable};

// This checksum runs once at startup. Avoid a lookup table in firmware.
const CRC: Crc<u16, NoTable> = Crc::<u16, NoTable>::new(&CRC_16_XMODEM);

#[repr(transparent)]
pub struct TrimRecord([u8; 68]);

impl TrimRecord {
    pub const fn new() -> Self {
        Self([0; 68])
    }

    /// Capture the measured TX corrections, the five register values in
    /// startup order, and the four pairs of RX DC corrections.
    pub(super) fn pack(
        &mut self,
        tx: &[i32; 6],
        rx_dc: &[[u16; 2]; 4],
        mut read: impl FnMut(usize) -> u32,
    ) {
        let (words, _) = self.0.as_chunks_mut::<4>();
        // I gain, I phase, Q gain, Q phase, I offset, Q offset. Only the
        // two gains are unsigned. Shift bit 9 into the sign bit before
        // the arithmetic right shift to sign-extend the other ten-bit fields.
        for (index, &value) in tx.iter().enumerate() {
            let trim = match index {
                0 | 2 => value & 0x3ff,
                _ => (value << 22) >> 22,
            };
            words[index] = trim.to_le_bytes();
        }

        // Preserve the fixed window-3 defaults at offsets 26 through 29.
        let first = read(0x1191c).to_le_bytes()[1] & 0x7f;
        let second = read(0x11920).to_le_bytes()[0] & 0x7f;
        words[6] = [first, second, 0xff, 0xff];
        words[7] = [0; 4];

        // The two analog DC fields use nine magnitude bits and a set
        // sign bit for nonnegative values. The record stores signed words.
        let dc = read(0x11908);
        words[8] = signed_dc(dc >> 7).to_le_bytes();
        words[9] = signed_dc(dc >> 17).to_le_bytes();
        words[10] = read(0x1195c).to_le_bytes();
        words[11] = read(0x11960).to_le_bytes();

        // Each gain range has its own little-endian I/Q pair.
        for (word, &[i, q]) in words[12..16].iter_mut().zip(rx_dc) {
            *word = (u32::from(i) | (u32::from(q) << 16)).to_le_bytes();
        }

        let checksum = CRC.checksum(&self.0[..64]);
        self.0[64..66].copy_from_slice(&checksum.to_le_bytes());
        self.0[66..].fill(0);
    }

    fn word(&self, index: usize) -> u32 {
        let (words, _) = self.0.as_chunks::<4>();
        u32::from_le_bytes(words[index])
    }

    /// Overlay measured bits on the script's analog register defaults.
    pub fn register(&self, address: u32, value: u32) -> u32 {
        // Both bandwidth selectors use byte 2 of the 0x1195c snapshot.
        let bandwidth = u32::from(self.0[42]);
        match address {
            0x1191c => (value & !(0x7f << 8)) | (u32::from(self.0[24]) << 8),
            0x11920 => (value & !(0x7f | (0xff << 10))) | u32::from(self.0[25]) | (bandwidth << 10),
            0x11910 => (value & !(0xff << 14)) | (bandwidth << 14),
            0x11908 => {
                let i = analog_dc(self.word(8) as i32);
                let q = analog_dc(self.word(9) as i32);
                (value & !(0x000f_ffff << 7)) | (i << 7) | (q << 17)
            }
            0x1195c => self.word(10),
            0x11960 => self.word(11),
            _ => value,
        }
    }

    /// The upper eight bits of each TX correction occupy separate entries.
    /// The lower two bits share entries 0x61 and 0x62 with their neighbors.
    pub fn window(&self, window: u32, entry: u32, value: u32) -> u32 {
        match (window, entry) {
            (2, 4..=9) => (self.word(entry as usize - 4) >> 2) & 0xff,
            (2, 0x61) => {
                (self.word(0) & 3)
                    | ((self.word(1) & 3) << 2)
                    | ((self.word(2) & 3) << 4)
                    | ((self.word(3) & 3) << 6)
            }
            (2, 0x62) => (value & !0xf) | (self.word(4) & 3) | ((self.word(5) & 3) << 2),
            (3, 9) => u32::from(self.0[26]),
            (3, 11) => u32::from(self.0[27]),
            (3, 10) => u32::from(self.0[28]),
            (3, 12) => u32::from(self.0[29]),
            _ => value,
        }
    }

    /// Replace the two ten-bit RX DC fields of RF lookup word zero.
    pub fn lut(&self, entry: u32, value: u32) -> u32 {
        let group = match entry {
            128..=132 => 0,
            133..=179 => 1,
            180..=185 => 2,
            186..=223 => 3,
            _ => return value,
        };
        let pair = self.word(12 + group);
        let i = pair & 0x3ff;
        let q = (pair >> 16) & 0x3ff;
        (value & 0xfff) | (i << 12) | (q << 22)
    }

    /// Apply the TX corrections to registers 0x2fc08 and 0x2fc10.
    pub fn bluetooth(&self, c08: u32, c10: u32) -> (u32, u32) {
        // The radio takes offsets in quarter units. Signed division
        // truncates toward zero, including for small negative values.
        let i = (self.word(4) as i32 / 4) as u32 & 0x3ff;
        let q = (self.word(5) as i32 / 4) as u32 & 0x3ff;
        let offsets = (c08 & !0x000f_ffff) | i | (q << 10);

        // Scale gains by 1/8. The phase byte is the negated sum of
        // the two signed ten-bit phase corrections divided by eight.
        let gain_i = self.word(0) >> 3;
        let gain_q = self.word(2) >> 3;
        let phase = -((self.word(1) as i32 + self.word(3) as i32) / 8);
        let gains = (c10 & 0xff00_0000) | gain_i | (gain_q << 8) | ((phase as u32 & 0xff) << 16);
        (offsets, gains)
    }
}

fn signed_dc(field: u32) -> i32 {
    let magnitude = (field & 0x1ff) as i32;
    if field & 0x200 == 0 {
        -magnitude
    } else {
        magnitude
    }
}

fn analog_dc(value: i32) -> u32 {
    // Like the original startup code, canonicalize both zeros as +0.
    value.unsigned_abs() | (u32::from(value >= 0) << 9)
}

#[cfg(test)]
mod tests;

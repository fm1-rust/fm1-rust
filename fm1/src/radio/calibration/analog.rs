// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Analog controls and filter tuning used during radio startup.
//! Keep individual register transactions in the order of fm1_rf_cal.h,
//! including consecutive writes to different fields in the same register.

use super::{Calibration, Status, cycles, expired};
use crate::registers::{read, write};

pub(super) fn rmw(address: usize, mask: u32, value: u32) {
    if address == 0x11900 {
        // WLA_CON0 is shared with the panel ADC on CPU0.
        crate::registers::modify(address, mask, value & mask);
    } else {
        write(address, (read(address) & !mask) | (value & mask));
    }
}

pub(super) fn bit(address: usize, index: u32, high: bool) {
    rmw(address, 1 << index, u32::from(high) << index);
}

pub(super) fn sample(selector: u32) -> u32 {
    rmw(0x11968, 0xf << 28, selector << 28);
    for _ in 0..8 {
        write(0x11978, 1);
    }
    write(0x11978, 0);
    read(0x11978)
}

#[derive(Clone, Copy)]
#[repr(u8)]
pub(super) enum Mode {
    Receive = 1,
    TransmitCalibration = 2,
    ReceiveCalibration = 4,
}

pub(super) fn enable(mode: Mode) {
    // Only these three modes occur during startup. Each row gives the
    // byte offset, bit index, and modes that set that bit. Keep the
    // programming order even when several rows address the same word.
    const RX: u8 = Mode::Receive as u8;
    const TX_CAL: u8 = Mode::TransmitCalibration as u8;
    const RX_CAL: u8 = Mode::ReceiveCalibration as u8;
    const ALL: u8 = RX | TX_CAL | RX_CAL;
    const SETTINGS: &[(u8, u8, u8)] = &[
        (0x00, 23, ALL),
        (0x04, 15, RX),
        (0x0c, 4, RX | RX_CAL),
        (0x0c, 5, RX | RX_CAL),
        (0x0c, 20, RX | RX_CAL),
        (0x10, 12, ALL),
        (0x10, 27, ALL),
        (0x14, 11, ALL),
        (0x14, 18, ALL),
        (0x18, 0, ALL),
        (0x18, 1, ALL),
        (0x14, 26, ALL),
        (0x08, 6, TX_CAL | RX_CAL),
        (0x18, 19, TX_CAL | RX_CAL),
        (0x1c, 0, TX_CAL | RX_CAL),
        (0x1c, 4, TX_CAL | RX_CAL),
        (0x20, 9, TX_CAL | RX_CAL),
        (0x24, 5, TX_CAL | RX_CAL),
        (0x24, 7, TX_CAL | RX_CAL),
        (0x24, 8, TX_CAL | RX_CAL),
        (0x24, 27, TX_CAL | RX_CAL),
        (0x28, 12, TX_CAL | RX_CAL),
        (0x28, 26, TX_CAL | RX_CAL),
        (0x38, 26, RX | RX_CAL),
        (0x38, 27, TX_CAL | RX_CAL),
        (0x10, 13, TX_CAL),
        (0x2c, 14, TX_CAL),
        (0x2c, 11, RX_CAL),
        (0x08, 29, RX_CAL),
    ];
    for &(offset, index, modes) in SETTINGS {
        bit(
            0x11900 + usize::from(offset),
            u32::from(index),
            modes & mode as u8 != 0,
        );
    }
}

/// Select one of the 42 gain codes in the startup sequence.
pub(super) fn vga_gain(gain: u32) {
    // Each group of six uses the same three coarse fields. The index
    // within a group supplies the fine field, which runs from 0 to 5.
    const COARSE: [[u32; 3]; 7] = [
        [1, 0, 1],
        [1, 0, 2],
        [1, 1, 2],
        [2, 1, 2],
        [2, 1, 4],
        [2, 2, 4],
        [4, 2, 4],
    ];
    let gain = gain.min(41);
    let group = gain / 6;
    let [first, second, third] = COARSE[group as usize];

    for index in 0..3 {
        bit(0x11910, 22 + index, first & (1 << index) != 0);
    }
    for index in 0..2 {
        bit(0x11910, 25 + index, second & (1 << index) != 0);
    }
    rmw(0x11914, 7 << 15, (gain % 6) << 15);
    for index in 0..3 {
        bit(0x11914, 12 + index, third & (1 << index) != 0);
    }
    rmw(0x11914, 7 << 5, group << 5);
}

pub(super) fn high_pass(open: bool) {
    rmw(0x11914, 7, u32::from(open));
    bit(0x11914, 3, open);
    bit(0x11914, 4, open);
}

pub(super) fn attenuation(transmit: bool) {
    bit(0x11920, 20, false);
    bit(0x11920, 21, true);
    bit(0x11920, 22, !transmit);
    bit(0x11920, 23, transmit);
    rmw(0x11924, 7 << 28, 5 << 28);
    rmw(0x11928, 3 << 13, 3 << 13);
    rmw(0x11928, 3 << 27, (if transmit { 3 } else { 1 }) << 27);
    rmw(0x11910, 0xf << 8, 9 << 8);
}

impl Calibration {
    /// Measure all three filter settings before installing any of them.
    pub(super) fn tune_filters(&mut self) -> Result<(), Status> {
        rmw(0x11904, 0xf << 8, 8 << 8);
        bit(0x11950, 27, true);
        for (filter, code) in self.filters.iter_mut().zip([0x1fc, 0x122, 0xa0]) {
            rmw(0x11968, 0x3fe, code);
            rmw(0x11968, 0x7f << 11, 15 << 11);
            rmw(0x11968, 0x1f << 18, 0);
            bit(0x11968, 23, false);
            bit(0x11968, 0, true);

            // Poll bit 5, then take a fresh sample for the result byte.
            let start = cycles();
            while sample(1) & 0x20 == 0 {
                if expired(start) {
                    self.filter_timeouts = self.filter_timeouts.wrapping_add(1);
                    bit(0x11968, 0, false);
                    bit(0x11950, 27, false);
                    return Err(Status::Filter);
                }
            }
            *filter = (sample(1) >> 8) as u8;
            bit(0x11968, 0, false);
        }

        // Use the middle result directly and mirror all three results
        // into the two filter tables, each with a fixed low byte.
        let [r6, r10, r20] = self.filters.map(u32::from);
        bit(0x11950, 27, false);
        rmw(0x11920, 0xff << 10, r10 << 10);
        rmw(0x11910, 0xff << 14, r10 << 14);
        for address in [0x1195c, 0x11960] {
            rmw(address, 0xff, 0xff);
            for (shift, value) in [(8, r6), (16, r10), (24, r20)] {
                rmw(address, 0xff << shift, value << shift);
            }
        }
        Ok(())
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    // Model only the analog register boundary. Each read is independent.
    fn analog_read(address: usize) -> u32 {
        assert!(address & 3 == 0 && (0x11900..=0x11938).contains(&address));
        kani::any()
    }

    fn analog_write(address: usize, _: u32) {
        assert!(address & 3 == 0 && (0x11900..=0x11938).contains(&address));
    }

    #[kani::proof]
    #[kani::unwind(31)]
    #[kani::stub(crate::registers::read, analog_read)]
    #[kani::stub(crate::registers::write, analog_write)]
    fn rf_analog_enable() {
        let mode = match kani::any::<u8>() {
            0 => Mode::Receive,
            1 => Mode::TransmitCalibration,
            _ => Mode::ReceiveCalibration,
        };
        enable(mode);
    }
}

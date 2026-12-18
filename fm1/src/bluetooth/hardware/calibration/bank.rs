// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! WL82 oscillator bank selection from Felucca's `fm1_rf_cal.h`.
//!
//! Probe the capacitor banks in groups of 16, then sweep the FBDS register
//! code for 47 consecutive banks. The result maps each FBDS code to a
//! capacitor setting for the RF lookup table. Both quantities are raw
//! device codes.

use super::{bit, cycles, delay_us, elapsed_us, rmw, sample};

const FIRST: u8 = 73;
const LAST: u8 = 171;

pub(super) struct Banks {
    limits: [u8; 48],
    top: u8,
    mid: Option<u8>,
    pub(super) bank121: u8,
    pub(super) us_scan: u32,
}

impl Banks {
    pub(super) const fn new() -> Self {
        Self {
            limits: [0; 48],
            top: 0,
            mid: None,
            bank121: 0,
            us_scan: 0,
        }
    }

    pub(super) fn scan(&mut self) -> bool {
        let start = cycles();
        bit(0x11940, 24, true);

        // The midpoint is seven positions above its group's first bank.
        // Setting the low nibble selects the last bank of that group.
        // Even a failed search completes the sweep, starting at bank 63.
        select_fbds(FIRST);
        self.mid = find_midpoint(|bank| {
            select_bank(bank);
            measure()
        });
        self.top = self.mid.map_or(63, |mid| mid | 15);
        self.limits[47] = self.top;

        let mut previous_high = FIRST;
        let mut low = FIRST;
        for (offset, limit) in (0u8..47).zip(&mut self.limits) {
            select_bank(self.top.wrapping_sub(offset));
            let high = sweep(&mut low, |code| {
                select_fbds(code);
                measure()
            });

            // Felucca uses floor((previous_high + low - 3) / 2) for the
            // boundary between banks. Since low is at least 73, subtract
            // the bias first and let midpoint avoid overflowing the sum.
            *limit = previous_high.midpoint(low - 3);
            previous_high = high;
        }

        // Restore the startup divider and program the corresponding bank
        // before disabling the detector, even on the fallback path.
        select_fbds(121);
        self.bank121 = self.at(121);
        select_bank(self.bank121);
        bit(0x11940, 24, false);
        self.us_scan = elapsed_us(start);
        self.mid.is_some()
    }

    pub(super) fn at(&self, fbds: u8) -> u8 {
        // The original lookup skips limit zero, includes the top bank in
        // slot 47, and steps down on equality. A linear search preserves
        // the first crossing even when the measured limits are unordered.
        let mut bank = self.top;
        for &limit in &self.limits[1..] {
            if fbds < limit {
                break;
            }
            bank = bank.wrapping_sub(1);
        }
        bank
    }

    pub(super) fn lut(&self, word: u32) -> u32 {
        // Bits 21..28 carry FBDS. The original table writer clears seven
        // bits at bit 9 but inserts the entire wrapping eight-bit result.
        let bank = self.at((word >> 21) as u8);
        (word & !(0x7f << 9)) | (u32::from(bank) << 9)
    }
}

fn select_fbds(code: u8) {
    rmw(0x1193c, 0xff << 5, u32::from(code) << 5);
}

fn select_bank(bank: u8) {
    rmw(0x11938, 0x7f << 19, u32::from(bank & 0x7f) << 19);
}

fn measure() -> u32 {
    // Restart the oscillator for every probe. Preserve the separate edges
    // and the two 5 us delays before the 100 us settling interval.
    bit(0x11938, 16, false);
    bit(0x11938, 18, false);
    bit(0x11934, 24, false);
    delay_us(5);
    bit(0x11938, 16, true);
    delay_us(5);
    bit(0x11934, 24, true);
    bit(0x11938, 18, true);
    delay_us(100);

    // Map detector bits 18 and 17 to codes one and two, respectively.
    let result = sample(1);
    ((result >> 18) & 1) | ((result >> 16) & 2)
}

fn find_midpoint(mut probe: impl FnMut(u8) -> u32) -> Option<u8> {
    for mid in (7u8..120).step_by(16) {
        // Always take all three samples in this order, even when the
        // first endpoint already differs from the midpoint.
        let center = probe(mid);
        let low = probe(mid - 7);
        let high = probe(mid + 8);
        if high != center || low != center {
            return Some(mid);
        }
    }
    None
}

fn sweep(low: &mut u8, mut probe: impl FnMut(u8) -> u32) -> u8 {
    // Carry the last code with detector result two into the next bank.
    // Stop at the first result one or at the upper end of the sweep.
    for code in *low..=LAST {
        match probe(code) {
            1 => return code,
            2 => *low = code,
            _ => {}
        }
    }
    LAST
}

#[test]
fn midpoint_samples_both_ends_of_the_first_group_with_a_transition() {
    let mut expected = [7, 0, 15, 23, 16, 31].into_iter();
    let mid = find_midpoint(|bank| {
        assert_eq!(expected.next(), Some(bank));
        u32::from(bank == 16)
    });
    assert_eq!(mid, Some(23));
    assert_eq!(expected.next(), None);
    assert_eq!(find_midpoint(|_| 3), None);
}

#[test]
fn sweep_carries_the_last_low_even_at_the_upper_bound() {
    let mut low = FIRST;
    let high = sweep(&mut low, |code| match code {
        74 | 77 => 2,
        79 => 1,
        _ => 3,
    });
    assert_eq!((low, high), (77, 79));
    assert_eq!(sweep(&mut low, |_| 2), LAST);
    assert_eq!(low, LAST);
}

#[test]
fn lookup_matches_the_wrapping_bank_and_the_last_sentinel() {
    let mut banks = Banks::new();
    banks.top = 15;
    banks.limits[0] = 200;
    banks.limits[1] = 73;
    banks.limits[2] = 80;
    banks.limits[47] = banks.top;
    assert_eq!(banks.at(72), 15);
    assert_eq!(banks.at(73), 14);
    assert_eq!(banks.at(80), 224);
    assert_eq!(banks.lut(80 << 21), (80 << 21) | (224 << 9));
    banks.top = 127;
    banks.limits[47] = banks.top;
    assert_eq!(banks.at(126), 81);
    assert_eq!(banks.at(127), 80);
}

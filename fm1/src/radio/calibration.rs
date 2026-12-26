// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! WL82 oscillator scan and on-demand trim measurement following
//! Felucca's `fm1_rf_cal.h`. Startup owns the state for the entire program.
//! Later words use the same measurements even if a stage needed a fallback.

#![forbid(unsafe_code)]

mod analog;
mod bank;
mod record;
mod tuning;

use super::registers::{CYCLES_PER_US, delay_us, elapsed_us};
use super::rf::Bus;
use crate::time::cycles;
use analog::{Mode, bit, rmw, sample};
use bank::Banks;
pub(super) use record::TrimRecord;

// Keep the original failure codes for startup diagnostics. There is no
// separate TX IQ search in this sequence, so it never produced code -4.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i8)]
enum Status {
    Pending = 0,
    Complete = 1,
    Midbank = -1,
    Filter = -2,
    TransmitLo = -3,
    ReceiveDc = -5,
}

pub(super) struct Calibration {
    pub(super) record: TrimRecord,
    banks: Banks,
    scan_status: Status,
    trim_status: Status,
    filters: [u8; 3],
    tx_lo: [u8; 2],
    rx_dc: [[u16; 2]; 4],
    us_filter: u32,
    us_txlo: u32,
    us_rxdc: u32,
    us_total: u32,
    filter_timeouts: u32,
    dem_timeouts: u32,
    bbp_timeouts: u32,
    dem_reads: u32,
}

impl Calibration {
    pub(super) const fn new() -> Self {
        Self {
            record: TrimRecord::new(),
            banks: Banks::new(),
            scan_status: Status::Pending,
            trim_status: Status::Pending,
            filters: [0; 3],
            tx_lo: [0; 2],
            rx_dc: [[0; 2]; 4],
            us_filter: 0,
            us_txlo: 0,
            us_rxdc: 0,
            us_total: 0,
            filter_timeouts: 0,
            dem_timeouts: 0,
            bbp_timeouts: 0,
            dem_reads: 0,
        }
    }

    pub(super) fn scan(&mut self) {
        self.scan_status = if self.banks.scan() {
            Status::Complete
        } else {
            Status::Midbank
        };
    }

    // Even a failed midbank search programs a fallback. Keep using that
    // table until the program finishes and the adapter reports the error.
    pub(super) fn bank121(&self) -> Option<u8> {
        (self.scan_status != Status::Pending).then_some(self.banks.bank121)
    }

    pub(super) fn trimmed(&self) -> bool {
        self.trim_status != Status::Pending
    }

    pub(super) fn successful(&self) -> bool {
        self.scan_status == Status::Complete && self.trim_status == Status::Complete
    }

    pub(super) fn ensure_trimmed(&mut self, bus: &mut Bus<'_>) {
        if self.trimmed() {
            return;
        }

        let start = cycles();
        let timeouts = bus.bbp_timeouts();
        self.rx_dc = [[tuning::ZERO_DC; 2]; 4];

        let filter_start = cycles();
        let filter = self.tune_filters();
        self.us_filter = elapsed_us(filter_start);

        analog::enable(Mode::TransmitCalibration);
        analog::attenuation(true);
        let transmit = self.tune_transmit(bus);

        analog::high_pass(false);
        analog::enable(Mode::Receive);
        bit(0x11904, 15, false);
        let receive = self.tune_receive(bus);

        // Complete all three stages before reporting the first failure.
        // Restoring the analog settings and recording the final snapshot
        // are required even when a timeout selected neutral corrections.
        analog::high_pass(true);
        analog::enable(Mode::ReceiveCalibration);
        analog::attenuation(false);
        self.record
            .pack(&tuning::NEUTRAL_TX, &self.rx_dc, crate::registers::read);
        self.bbp_timeouts = bus.bbp_timeouts().wrapping_sub(timeouts);
        self.us_total = elapsed_us(start);
        self.trim_status = filter
            .and(transmit)
            .and(receive)
            .err()
            .unwrap_or(Status::Complete);
    }

    pub(super) fn lut(&self, entry: u32, command: u32, word: u32) -> u32 {
        match command {
            0xd if entry < 128 && self.scan_status != Status::Pending => self.banks.lut(word),
            0xe if self.trimmed() => self.record.lut(entry, word),
            _ => word,
        }
    }

    pub(super) fn finish(&self) {
        if self.trimmed() {
            analog::attenuation(false);
        }
    }
}

// The original polling loops compare raw cycles, strictly past 5 ms.
// Converting the elapsed time to whole microseconds would delay timeout.
fn expired(start: u32) -> bool {
    cycles().wrapping_sub(start) > 5_000 * CYCLES_PER_US
}

#[test]
fn failed_stages_still_supply_fallback_words() {
    let mut calibration = Calibration::new();
    assert!(!calibration.successful());
    assert_eq!(calibration.bank121(), None);
    assert_eq!(calibration.lut(128, 0xe, u32::MAX), u32::MAX);

    calibration.scan_status = Status::Midbank;
    calibration.trim_status = Status::Filter;
    assert_eq!(calibration.bank121(), Some(0));
    assert!(calibration.trimmed());
    assert!(!calibration.successful());
    assert_eq!(calibration.lut(128, 0xe, u32::MAX), 0xfff);
    assert_eq!(calibration.lut(128, 0xd, u32::MAX), u32::MAX);
    calibration.trim_status = Status::Complete;
    assert!(!calibration.successful());
    calibration.scan_status = Status::Complete;
    assert!(calibration.successful());
}

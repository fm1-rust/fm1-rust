// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! WL82 RF startup. The radio owns the measurements and diagnostic words
//! for this boot. The packed V15 program borrows them only during startup.

mod burst;
mod bus;
mod fields;
mod program;
mod trace;

use super::calibration::Calibration;
pub(super) use trace::Step;
use trace::Trace;

/// Inputs to the V15 program, separate from the measured record 187.
pub(super) struct Trims {
    x106: [u8; 2],
    x107: [u8; 7],
    x108: [u8; 20],
    x187: [u8; 68],
}

pub(super) static TRIMS: Trims = Trims {
    x106: [11, 11],
    x107: [1, 7, 4, 7, 11, 1, 7],
    x108: [0; 20],
    x187: [0; 68],
};

#[derive(Default)]
struct Stats {
    ops: u32,
    bbp_timeouts: u32,
    spi_timeouts: u32,
    lut_words: u32,
    trims: u32,
    skipped: u32,
    delay_us: u32,
    sections: u32,
    scan_result: u32,
    group_op: u32,
    ran: bool,
    scan_found: bool,
    scan_band: u8,
    scan_steps: u8,
    bad_op: u8,
    burst: u8,
    section: u8,
}

pub(super) struct Rf {
    calibration: Calibration,
    stats: Stats,
    trace: Trace,
}

// Only the radio startup path can construct the bus. The calibration
// routines borrow it between instructions and share its timeout counters.
pub(super) struct Bus<'a> {
    stats: &'a mut Stats,
    trace: &'a mut Trace,
}

impl Rf {
    pub(super) fn new() -> Self {
        Self {
            calibration: Calibration::new(),
            stats: Stats::default(),
            trace: Trace::default(),
        }
    }

    pub(super) fn step(&mut self, step: Step) {
        self.trace.step(step);
    }

    pub(super) fn interrupt(&mut self) {
        self.trace.interrupt();
    }

    pub(super) fn stop(&mut self, value: u32) {
        self.trace.stop(value);
    }

    pub(super) fn ran(&self) -> bool {
        self.stats.ran
    }

    pub(super) fn run(&mut self, trims: &Trims) {
        let mut bus = Bus {
            stats: &mut self.stats,
            trace: &mut self.trace,
        };
        program::run(&mut bus, trims, Some(&mut self.calibration));
        self.calibration.finish();
        self.stats.ran = true;
    }

    pub(super) fn section(&mut self, section: u8) {
        Bus {
            stats: &mut self.stats,
            trace: &mut self.trace,
        }
        .section(section);
    }

    pub(super) fn bluetooth(&self, c08: u32, c10: u32) -> (u32, u32) {
        if self.calibration.trimmed() {
            self.calibration.record.bluetooth(c08, c10)
        } else {
            (c08, c10)
        }
    }

    // Check after the entire sequence. Even a failed measurement must run
    // its cleanup and supply the fallback values for subsequent writes.
    pub(super) fn successful(&self) -> bool {
        self.stats.ran
            && self.stats.burst != 0
            && self.stats.bad_op == 0
            && self.stats.bbp_timeouts == 0
            && self.stats.spi_timeouts == 0
            && self.calibration.successful()
    }
}

impl Bus<'_> {
    fn tick(&mut self) {
        self.stats.ops = self.stats.ops.wrapping_add(1);
        self.trace.operation(self.stats.ops);
        self.trace
            .group(self.stats.ops.wrapping_sub(self.stats.group_op));
    }

    fn section(&mut self, section: u8) {
        self.stats.enter_section(section);
        self.stats.group_op = self.stats.ops;
        self.trace.section(section, self.stats.ops);
        self.stats.sections |= 1 << (section & 31);
    }
}

#[cfg(kani)]
pub(super) fn with_proof_bus(f: impl FnOnce(&mut Bus<'_>)) {
    f(&mut Bus {
        stats: &mut Stats::default(),
        trace: &mut Trace::default(),
    });
}

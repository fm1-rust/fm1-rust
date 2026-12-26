// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! WL82 baseband processor (BBP) and RF SPI transactions during startup.
//!
//! CPU0 owns the radio and masks its two vectors throughout initialization.
//! Keep each register access separate, including repeated writes of the same
//! value. The ordering and counts follow the Felucca startup sequence.

#![forbid(unsafe_code)]

use super::super::registers::delay_us;
use super::Bus;
use crate::registers::{read, write};

const BBP: usize = 0x3101c;
const SPI_CONTROL: usize = 0x14028;
const SPI_DATA: usize = 0x1402c;
const SPI_CLEAR: usize = 0x14034;

// Both ports get exactly 1000 attempts. Stop on the first idle sample,
// including when it arrives on the last attempt.
fn timed_out(mut busy: impl FnMut() -> bool) -> bool {
    (0..1000).all(|_| busy())
}

impl Bus<'_> {
    fn bbp(&mut self, reg: u32, data: u32, reading: bool) -> u32 {
        // The low two bytes hold the data and register number. Bit 16
        // selects a read. Load the command before asserting bit 17.
        const START: u32 = 1 << 17;
        let command = 0x80000 | (u32::from(reading) << 16) | (reg << 8) | data;
        self.trace
            .address(0xbb0000 | ((reg & 0xff) << 8) | (data & 0xff));
        write(BBP, command);
        write(BBP, command | START);
        if timed_out(|| read(BBP) & START != 0) {
            self.stats.bbp_timeouts = self.stats.bbp_timeouts.wrapping_add(1);
        }

        // Always take a fresh sample, including after a write or timeout.
        // Startup checks the accumulated errors after running the program.
        read(BBP) & 0xff
    }

    pub(in super::super) fn bbp_write(&mut self, reg: u32, data: u32) {
        self.bbp(reg, data, false);
    }

    pub(in super::super) fn bbp_read(&mut self, reg: u32) -> u32 {
        self.bbp(reg, 0, true)
    }

    pub(in super::super) fn bbp_timeouts(&self) -> u32 {
        self.stats.bbp_timeouts
    }

    // Each of the four windows occupies four consecutive BBP registers
    // for the command, entry index, write data, and readback.
    pub(in super::super) fn window_write(&mut self, window: u32, entry: u32, value: u32) {
        let base = 0xc8 + 4 * window;
        self.bbp_write(base + 1, entry);
        self.bbp_write(base + 2, value & 0xff);
        self.bbp_write(base, 1);
    }

    pub(in super::super) fn window_read(&mut self, window: u32, entry: u32) -> u32 {
        let base = 0xc8 + 4 * window;
        self.bbp_write(base + 1, entry);
        self.bbp_write(base, 2);
        self.bbp_read(base + 3)
    }

    fn wait_spi_idle(&mut self) {
        // Every busy sample requires a clear write, even the final one.
        if timed_out(|| {
            let busy = read(SPI_CONTROL) & (7 << 20) != 0;
            if busy {
                write(SPI_CLEAR, 0);
            }
            busy
        }) {
            self.stats.spi_timeouts = 1;
        }
    }

    pub(super) fn spi(&mut self, addr: u32, cmd: u32, data: u32) {
        // A compressed LUT instruction can request several writes before
        // control returns to the interpreter. Never retry a stuck bus.
        if self.stats.spi_timeouts != 0 {
            return;
        }
        let addr = addr & 0xff;
        let cmd = cmd & 0xf;
        self.trace.address(0x5b0000 | (cmd << 8) | addr);

        self.wait_spi_idle();
        if self.stats.spi_timeouts != 0 {
            return;
        }
        write(SPI_DATA, data);
        write(SPI_CONTROL, 0x10000 | (addr << 8) | cmd);

        // Keep bit 4 high for five writes, then low for five writes.
        // Read the control word afresh to preserve the other hardware bits.
        for _ in 0..5 {
            write(SPI_CONTROL, read(SPI_CONTROL) | 0x10);
        }
        for _ in 0..5 {
            write(SPI_CONTROL, read(SPI_CONTROL) & !0x10);
        }

        // The falling edge can start a transfer. Finish this command
        // before the interpreter proceeds, even on the last LUT entry
        // where no subsequent SPI access would observe a stalled bus.
        self.wait_spi_idle();
    }

    /// Select a VCO band when running the program without measured trims.
    pub(super) fn vco_scan(&mut self, fine: u32) {
        write(0x1193c, fine);
        self.stats.scan_found = false;
        self.stats.scan_steps = 0;
        self.stats.scan_found = search_band(|band| {
            let result = sample_band(band);
            self.stats.scan_steps += 1;
            self.stats.scan_result = result;
            self.stats.scan_band = band;
            result
        });
    }
}

// Search the 64 candidate bands using the lower midpoint. The detector
// requests a higher band on bit 17 and a lower one on bit 18. Preserve
// the first bit's priority if both are set. With neither bit set, keep
// the band just measured. The inclusive interval needs at most seven probes.
fn search_band(mut sample: impl FnMut(u8) -> u32) -> bool {
    let (mut low, mut high) = (0u8, 63u8);
    while low <= high {
        let band = low.midpoint(high);
        let result = sample(band);
        if result & (1 << 17) != 0 {
            low = band + 1;
        } else if result & (1 << 18) != 0 {
            if band == 0 {
                break;
            }
            high = band - 1;
        } else {
            return true;
        }
    }
    false
}

fn sample_band(band: u8) -> u32 {
    const CONTROL: usize = 0x11938;
    const GATE: usize = 0x11934;
    const SELECT: usize = 0x11968;
    const RESULT: usize = 0x11978;

    // Program the seven-bit band field, then replay the detector restart
    // sequence. The fallback uses two 2 us waits and a 50 us settling time.
    write(
        CONTROL,
        (read(CONTROL) & !(0x7f << 19)) | (u32::from(band) << 19),
    );
    write(CONTROL, read(CONTROL) & !(1 << 16));
    write(CONTROL, read(CONTROL) & !(1 << 18));
    write(GATE, read(GATE) & !(1 << 24));
    delay_us(2);
    write(CONTROL, read(CONTROL) | (1 << 16));
    delay_us(2);
    write(GATE, read(GATE) | (1 << 24));
    write(CONTROL, read(CONTROL) | (1 << 18));
    delay_us(50);

    // Set only bit 28 here. The full calibration path replaces all four
    // selector bits. Hold the request high for eight writes before sampling.
    write(SELECT, read(SELECT) | (1 << 28));
    for _ in 0..8 {
        write(RESULT, 1);
    }
    write(RESULT, 0);
    read(RESULT)
}

#[test]
fn polling_stops_on_the_first_idle_sample_or_the_budget() {
    for idle_at in [1, 999, 1000, 1001] {
        let mut samples = 0;
        let timeout = timed_out(|| {
            samples += 1;
            samples < idle_at
        });
        assert_eq!(samples, idle_at.min(1000));
        assert_eq!(timeout, idle_at > 1000);
    }
}

#[test]
fn band_search_reaches_both_endpoints_and_preserves_flag_priority() {
    // Both flags set must behave the same as a request for a higher band.
    for (flags, expected) in [
        (1 << 18, &[31, 15, 7, 3, 1, 0][..]),
        (1 << 17, &[31, 47, 55, 59, 61, 62, 63][..]),
        (3 << 17, &[31, 47, 55, 59, 61, 62, 63][..]),
    ] {
        let mut probes = expected.iter();
        assert!(!search_band(|band| {
            assert_eq!(probes.next(), Some(&band));
            flags
        }));
        assert_eq!(probes.next(), None);
    }
    for target in 0..64 {
        assert!(search_band(|band| match band.cmp(&target) {
            core::cmp::Ordering::Less => 1 << 17,
            core::cmp::Ordering::Greater => 1 << 18,
            core::cmp::Ordering::Equal => 0,
        }));
    }
}

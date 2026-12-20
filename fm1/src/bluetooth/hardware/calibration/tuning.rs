// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Use loopback to minimize transmit local oscillator leakage, then
//! cancel receive DC offsets at each gain. All samples and corrections
//! are raw hardware codes for the in-phase (I) and quadrature (Q) paths.

use super::{
    Bus, Calibration, Status, analog::vga_gain, bit, cycles, delay_us, elapsed_us, expired, rmw,
};
use crate::registers::write;

// I gain, I phase, Q gain, Q phase, I DC, Q DC. These digital settings
// stay neutral while the analog oscillator offsets are measured.
pub(super) const NEUTRAL_TX: [i32; 6] = [1023, 0, 1023, 0, 0, 0];
pub(super) const ZERO_DC: u16 = 1 << 9;
const CENTER: u8 = 64;

fn reset_phy(bus: &mut Bus<'_>) {
    write(0x31004, 12);
    bus.bbp_write(0x16, 0);
    bus.bbp_write(0x15, 0x31);
    bus.bbp_write(0x15, 0x30);
    bus.bbp_write(0x19, 0);
}

fn prepare_loopback(bus: &mut Bus<'_>) {
    reset_phy(bus);
    bus.window_write(0, 0x15, 0);
    bus.window_write(0, 0x14, 0);

    // The clear channel assessment settings go between two PHY resets.
    for entry in [0x40, 0x41] {
        let value = bus.window_read(0, entry);
        bus.window_write(0, entry, value & 0x7f);
    }
    bus.window_write(0, 0x28, 0);
    bus.window_write(0, 0x27, 5);
    let value = bus.bbp_read(4);
    bus.bbp_write(4, value & !0x18);

    reset_phy(bus);
    write(0x31004, 12);
    bus.bbp_write(0x19, 0x18);
    bus.window_write(2, 0, 3);
    bus.window_write(2, 0x5f, 16);
}

fn neutral_transmit(bus: &mut Bus<'_>) {
    // Write both gains before the phases and DC offsets. Each ten-bit
    // value has its own high byte. Four pairs of low bits fit in a
    // shared byte, so preserve the other pairs on each write.
    for index in [0, 2, 1, 3, 4, 5] {
        let value = NEUTRAL_TX[index as usize] as u32;
        bus.window_write(2, 4 + index, value >> 2);
        let entry = 0x61 + index / 4;
        let shift = (index % 4) * 2;
        let shared = bus.window_read(2, entry);
        bus.window_write(2, entry, (shared & !(3 << shift)) | ((value & 3) << shift));
    }
}

fn adc_peak(bus: &mut Bus<'_>) -> u32 {
    bus.window_write(3, 0x17, 0x82);
    delay_us(1_000);
    let peak = bus.window_read(3, 0x80);
    bus.window_write(3, 0x17, 2);
    peak
}

fn tune_gain(bus: &mut Bus<'_>) {
    // Discard the first peak after changing gain. Reapply the first
    // setting whose second peak exceeds 47, or the last one tried.
    for gain in 0..=36 {
        vga_gain(gain);
        adc_peak(bus);
        if adc_peak(bus) > 47 || gain == 36 {
            vga_gain(gain);
            break;
        }
    }
}

#[derive(Clone, Copy)]
enum Path {
    I,
    Q,
}

impl Path {
    fn set_lo(self, code: u8) {
        match self {
            Self::I => rmw(0x1191c, 0x7f << 8, u32::from(code) << 8),
            Self::Q => rmw(0x11920, 0x7f, u32::from(code)),
        }
    }

    fn set_dc(self, code: i16) -> u16 {
        // Each path has nine magnitude bits followed by a bit set for
        // nonnegative codes. Write the magnitude and sign separately.
        let shift = match self {
            Self::I => 7,
            Self::Q => 17,
        };
        let magnitude = code.unsigned_abs();
        rmw(0x11908, 0x1ff << shift, u32::from(magnitude) << shift);
        bit(0x11908, shift + 9, code >= 0);
        magnitude | (u16::from(code >= 0) << 9)
    }
}

fn power(i: i16, q: i16) -> i32 {
    // Each square fits in i32. When both inputs equal -32768, their
    // sum is 2^31. Retain the original signed comparison in that case.
    let i = i32::from(i);
    let q = i32::from(q);
    (i * i).wrapping_add(q * q)
}

fn signed_sample([high, middle, low]: [u8; 3]) -> i32 {
    // Align bit 23 with the sign bit, then shift right arithmetically
    // to extend the two's complement sample without changing its scale.
    i32::from_be_bytes([high, middle, low, 0]) >> 8
}

fn best_offset(mut measure: impl FnMut(u8) -> Option<i32>) -> Option<u8> {
    // Probe the center first, then sweep all seven-bit codes, including
    // the center again. Strict improvement keeps the earliest minimum.
    let mut best = CENTER;
    let mut minimum = measure(best)?;
    for code in 0..=127 {
        let observed = measure(code)?;
        if observed < minimum {
            minimum = observed;
            best = code;
        }
    }
    Some(best)
}

fn correct_dc(code: i16, observed: i32, step: i16) -> i16 {
    // Move against the measured sign. The steps from 256 down to 2
    // sum to 510, so the final unit steps must respect both endpoints.
    if observed > 0 && code > -510 {
        code - step
    } else if observed < 0 && code < 510 {
        code + step
    } else {
        code
    }
}

impl Calibration {
    /// Trigger both demodulators and poll until both busy bits clear.
    fn demodulate(&mut self, bus: &mut Bus<'_>) -> Option<()> {
        self.dem_reads = self.dem_reads.wrapping_add(1);
        for value in [1, 3] {
            bus.window_write(3, 0x15, value);
            bus.window_write(3, 0x16, value);
        }

        let start = cycles();
        while bus.window_read(3, 0x8d) & 3 != 0 {
            if expired(start) {
                self.dem_timeouts = self.dem_timeouts.wrapping_add(1);
                return None;
            }
        }
        Some(())
    }

    fn search_lo(&mut self, bus: &mut Bus<'_>, path: Path) -> Option<u8> {
        let best = best_offset(|code| {
            path.set_lo(code);
            self.demodulate(bus)?;

            // Compare squared I/Q magnitudes, using the two signed
            // high words supplied by the loopback measurement.
            let mut sample = |entry: u32| {
                i16::from_be_bytes([
                    bus.window_read(3, entry) as u8,
                    bus.window_read(3, entry + 1) as u8,
                ])
            };
            Some(power(sample(0x81), sample(0x84)))
        })?;
        path.set_lo(best);
        Some(best)
    }

    pub(super) fn tune_transmit(&mut self, bus: &mut Bus<'_>) -> Result<(), Status> {
        let start = cycles();
        prepare_loopback(bus);
        bus.window_write(2, 1, 20);
        bus.window_write(2, 2, 0);
        bus.window_write(2, 3, 0);
        bus.window_write(3, 0, 62);
        bus.window_write(3, 0x13, 30);
        bus.window_write(3, 0x14, 56);
        bus.window_write(3, 0x14, 52);
        neutral_transmit(bus);
        Path::I.set_lo(CENTER);
        Path::Q.set_lo(CENTER);
        tune_gain(bus);

        // Search Q with the best I code already installed. A timeout on
        // either path discards both codes after recording the duration.
        let pair = self
            .search_lo(bus, Path::I)
            .and_then(|i| self.search_lo(bus, Path::Q).map(|q| [i, q]));
        self.us_txlo = elapsed_us(start);
        if let Some(pair) = pair {
            self.tx_lo = pair;
            Ok(())
        } else {
            Path::I.set_lo(CENTER);
            Path::Q.set_lo(CENTER);
            self.tx_lo = [CENTER; 2];
            Err(Status::TransmitLo)
        }
    }

    fn measure_dc(&mut self, bus: &mut Bus<'_>, path: Path) -> Option<i32> {
        self.demodulate(bus)?;
        let entry = match path {
            Path::I => 0x81,
            Path::Q => 0x8a,
        };
        Some(signed_sample([
            bus.window_read(3, entry) as u8,
            bus.window_read(3, entry + 1) as u8,
            bus.window_read(3, entry + 2) as u8,
        ]))
    }

    fn search_dc(&mut self, bus: &mut Bus<'_>) -> Option<[u16; 2]> {
        let (mut i, mut q) = (0, 0);
        Path::I.set_dc(i);
        Path::Q.set_dc(q);

        // Start at the highest bit of the nine-bit magnitude. Halve the
        // step each pass, retaining a one-code step for the last passes.
        let mut step = 256;
        for _ in 0..12 {
            i = correct_dc(i, self.measure_dc(bus, Path::I)?, step);
            Path::I.set_dc(i);

            // On a Q timeout the original sequence still writes the
            // unchanged Q code. An I timeout above has no such write.
            let Some(observed) = self.measure_dc(bus, Path::Q) else {
                Path::Q.set_dc(q);
                return None;
            };
            q = correct_dc(q, observed, step);
            Path::Q.set_dc(q);
            step = (step / 2).max(1);
        }
        Some([Path::I.set_dc(i), Path::Q.set_dc(q)])
    }

    pub(super) fn tune_receive(&mut self, bus: &mut Bus<'_>) -> Result<(), Status> {
        const GAINS: [[u32; 3]; 4] = [[0, 0, 127], [1, 0, 127], [1, 3, 69], [1, 9, 14]];
        let start = cycles();
        prepare_loopback(bus);
        bus.window_write(3, 0, 62);
        bus.window_write(3, 0x1b, 56);
        bus.window_write(3, 8, 0xc0);
        bus.window_write(3, 0x13, 0);
        bus.window_write(3, 0x14, 56);
        bus.window_write(3, 0x14, 52);
        vga_gain(40);

        for (index, [first, second, third]) in GAINS.into_iter().enumerate() {
            rmw(0x1190c, 3 << 6, first << 6);
            rmw(0x11910, 0xf << 8, second << 8);
            rmw(0x11910, 0x7f, third);

            // Only commit complete pairs. On failure, completed gains
            // survive and the remaining record entries retain positive zero.
            let Some(pair) = self.search_dc(bus) else {
                self.us_rxdc = elapsed_us(start);
                Path::I.set_dc(0);
                Path::Q.set_dc(0);
                return Err(Status::ReceiveDc);
            };
            self.rx_dc[index] = pair;
        }
        self.us_rxdc = elapsed_us(start);
        Ok(())
    }
}

#[test]
fn oscillator_search_is_center_first_and_stops_on_timeout() {
    let mut expected = core::iter::once(CENTER).chain(0..=127);
    assert_eq!(
        best_offset(|code| {
            assert_eq!(expected.next(), Some(code));
            Some(0)
        }),
        Some(CENTER)
    );
    assert_eq!(expected.next(), None);
    assert_eq!(best_offset(|code| Some(i32::from(code > 2))), Some(0));
    assert_eq!(best_offset(|code| Some(-i32::from(code))), Some(127));
    assert_eq!(best_offset(|code| (code != 127).then_some(0)), None);
}

#[test]
fn demodulator_samples_preserve_signed_edges() {
    assert_eq!(signed_sample([0x80, 0, 0]), -(1 << 23));
    assert_eq!(signed_sample([0x7f, 0xff, 0xff]), (1 << 23) - 1);
    assert_eq!(signed_sample([0xff; 3]), -1);
    assert_eq!(power(-3, 4), 25);
    assert_eq!(power(i16::MIN, i16::MIN), i32::MIN);
}

#[test]
fn dc_correction_tests_bounds_before_each_step() {
    assert_eq!(correct_dc(0, 1, 256), -256);
    assert_eq!(correct_dc(-256, 0, 128), -256);
    assert_eq!(correct_dc(-510, 1, 1), -510);
    assert_eq!(correct_dc(510, -1, 1), 510);
    assert_eq!(correct_dc(510, 1, 1), 509);
}

#[cfg(kani)]
mod proofs {
    use super::*;

    // Isolate neutral_transmit from MMIO. Each BBP operation completes
    // on the first poll and can return any data byte.
    fn bbp_read(address: usize) -> u32 {
        assert_eq!(address, 0x3101c);
        u32::from(kani::any::<u8>())
    }

    fn bbp_write(address: usize, _: u32) {
        assert_eq!(address, 0x3101c);
    }

    #[kani::proof]
    #[kani::unwind(8)]
    #[kani::stub(crate::registers::read, bbp_read)]
    #[kani::stub(crate::registers::write, bbp_write)]
    fn rf_neutral_tx() {
        super::super::super::rf::with_proof_bus(neutral_transmit);
    }
}

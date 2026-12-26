// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Interpreter for the fixed Felucca V15 radio program. One instruction
//! normally counts as one operation. Compressed pairs and window groups
//! count each expanded write, while a literal LUT counts only its header.

#![forbid(unsafe_code)]

use super::super::{
    calibration::Calibration,
    registers::delay_us,
    tables::{ble_rf_addr, ble_rf_prog},
};
use super::{Bus, Trims, burst, fields::Fields};
use crate::registers::{modify, write};

struct Code<'a>(&'a [u8]);

impl<'a> Code<'a> {
    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (&bytes, tail) = self.0.split_first_chunk()?;
        self.0 = tail;
        Some(bytes)
    }

    fn bytes(&mut self, count: usize) -> Option<&'a [u8]> {
        let (bytes, tail) = self.0.split_at_checked(count)?;
        self.0 = tail;
        Some(bytes)
    }

    fn words(&mut self, count: u8) -> Option<&'a [[u8; 4]]> {
        Some(self.bytes(usize::from(count) * 4)?.as_chunks::<4>().0)
    }

    fn short(&mut self) -> Option<u16> {
        Some(u16::from_le_bytes(self.take()?))
    }
}

// A subprogram has its own last read and pending trim fields. Measurements,
// counters, and hardware state are shared with the caller.
#[derive(Default)]
struct Frame {
    last: u32,
    fields: Fields,
}

pub(super) fn run(bus: &mut Bus<'_>, trims: &Trims, calibration: Option<&mut Calibration>) {
    execute(bus, trims, calibration, &ble_rf_prog, false);
}

fn execute(
    bus: &mut Bus<'_>,
    trims: &Trims,
    mut calibration: Option<&mut Calibration>,
    bytes: &[u8],
    nested: bool,
) {
    let mut frame = Frame::default();
    let mut code = Code(bytes);
    while let Some([op]) = code.take() {
        if bus.stats.spi_timeouts != 0 {
            break;
        }
        bus.tick();
        if op == 0xff {
            break;
        }
        if op == 0x8e {
            // Offsets are absolute within V15. Reject a second level of
            // calls or a range outside the program, then resume the caller.
            let Some([lo, hi, nlo, nhi]) = code.take() else {
                bus.stats.bad_op = op;
                break;
            };
            let start = usize::from(u16::from_le_bytes([lo, hi]));
            let len = usize::from(u16::from_le_bytes([nlo, nhi]));
            if let Some(body) = ble_rf_prog.get(start..start + len).filter(|_| !nested) {
                execute(bus, trims, calibration.as_deref_mut(), body, true);
            } else {
                bus.stats.bad_op = op;
            }
        } else if frame
            .instruction(op, &mut code, bus, trims, calibration.as_deref_mut())
            .is_none()
        {
            // Zero is also a valid register index. Reserve zero for success.
            bus.stats.bad_op = op.max(1);
            break;
        }
    }
}

impl Frame {
    fn instruction(
        &mut self,
        op: u8,
        code: &mut Code<'_>,
        bus: &mut Bus<'_>,
        trims: &Trims,
        mut calibration: Option<&mut Calibration>,
    ) -> Option<()> {
        match op {
            0..=0x7f => {
                let &address = ble_rf_addr.get(usize::from(op))?;
                let mut value = u32::from_le_bytes(code.take()?);
                bus.trace.address(address);

                value = self.correct(
                    bus,
                    trims,
                    calibration.as_deref_mut(),
                    value,
                    |cal, word| cal.record.register(address, word),
                )?;
                // The scan's bank takes precedence over all trim fields.
                if address == 0x11938
                    && let Some(bank) = calibration.and_then(|cal| cal.bank121())
                {
                    value = (value & !(0x7f << 19)) | (u32::from(bank) << 19);
                }
                if address == 0x11900 {
                    // Panel ADC initialization owns WLA_CON0 bit 14. Read
                    // it after calibration, under the same mask as the write.
                    const RADIO_BITS: u32 = !(1 << 14);
                    modify(address as usize, RADIO_BITS, value & RADIO_BITS);
                } else {
                    write(address as usize, value);
                }
            }
            0x80..=0x83 => {
                let [entry, literal] = code.take()?;
                let window = u32::from(op & 3);
                let entry = u32::from(entry);
                let value = if self.fields.use_last {
                    self.last
                } else {
                    u32::from(literal)
                };
                let value = self.correct(bus, trims, calibration, value, |cal, word| {
                    cal.record.window(window, entry, word)
                })?;
                bus.window_write(window, entry, value);
            }
            0x84..=0x87 => {
                let [entry] = code.take()?;
                self.last = bus.window_read(u32::from(op & 3), u32::from(entry));
            }
            0x88 => {
                let [reg, value] = code.take()?;
                bus.bbp_write(u32::from(reg), u32::from(value));
            }
            0x89 => {
                let [reg] = code.take()?;
                self.last = bus.bbp_read(u32::from(reg));
            }
            0x8a => {
                let [cmd, first, count] = code.take()?;
                for (i, &bytes) in code.words(count)?.iter().enumerate() {
                    let entry = u32::from(first) + i as u32;
                    lut(
                        bus,
                        calibration.as_deref(),
                        entry,
                        cmd,
                        u32::from_le_bytes(bytes),
                    );
                }
                bus.stats.lut_words = bus.stats.lut_words.wrapping_add(u32::from(count));
            }
            0x8b => {
                let [id, flags] = code.take()?;
                self.fields.push(id, flags)?;
                bus.stats.trims = bus.stats.trims.wrapping_add(1);
            }
            0x8c => {
                let us = u32::from(code.short()?);
                delay_us(us);
                bus.stats.delay_us = bus.stats.delay_us.wrapping_add(us);
            }
            0x8d => {
                let fine = u32::from_le_bytes(code.take()?);
                if let Some(cal) = calibration {
                    cal.scan();
                } else {
                    bus.vco_scan(fine);
                }
            }
            0x8f => bus.stats.skipped = bus.stats.skipped.wrapping_add(u32::from(code.short()?)),
            0x90 => {
                let [section] = code.take()?;
                bus.section(section);
                if section == 5 {
                    code.0 = burst::run(bus, trims, code.0);
                }
            }
            0x91 => paired_lut(code, bus, calibration.as_deref())?,
            0x92 => {
                window_group(code, bus)?;
                self.fields = Fields::default();
            }
            _ => return None,
        }
        Some(())
    }

    fn correct(
        &mut self,
        bus: &mut Bus<'_>,
        trims: &Trims,
        calibration: Option<&mut Calibration>,
        word: u32,
        measured: impl FnOnce(&Calibration, u32) -> u32,
    ) -> Option<u32> {
        let fields = core::mem::take(&mut self.fields);
        if let Some(cal) = calibration
            && fields.needs_record()?
        {
            let corrected = fields.apply(trims, word, true)?;
            cal.ensure_trimmed(bus);
            Some(measured(cal, corrected))
        } else {
            fields.apply(trims, word, false)
        }
    }
}

fn lut(bus: &mut Bus<'_>, calibration: Option<&Calibration>, entry: u32, command: u8, word: u32) {
    let command = u32::from(command);
    let value = calibration.map_or(word, |cal| cal.lut(entry, command, word));
    bus.spi(entry, command, value);
}

fn paired_lut(
    code: &mut Code<'_>,
    bus: &mut Bus<'_>,
    calibration: Option<&Calibration>,
) -> Option<()> {
    // The two commands have independent delta dictionaries and accumulators.
    // Each pair of indices advances both by one row, modulo 2^32.
    let [a, b, first, last_row, count_a, count_b] = code.take()?;
    let deltas = [code.words(count_a)?, code.words(count_b)?];
    let rows = usize::from(last_row) + 1;
    let (pairs, _) = code.bytes(2 * rows)?.as_chunks::<2>();
    let mut words = [0u32; 2];
    for (i, pair) in pairs.iter().enumerate() {
        let entry = u32::from(first) + i as u32;
        for (lane, command) in [a, b].into_iter().enumerate() {
            if i != 0 || lane != 0 {
                bus.tick();
            }
            let delta = deltas[lane].get(usize::from(pair[lane]))?;
            words[lane] = words[lane].wrapping_add(u32::from_le_bytes(*delta));
            lut(bus, calibration, entry, command, words[lane]);
        }
    }
    bus.stats.lut_words = bus.stats.lut_words.wrapping_add(2 * rows as u32);
    Some(())
}

fn window_group(code: &mut Code<'_>, bus: &mut Bus<'_>) -> Option<()> {
    let [window, count] = code.take()?;
    let entries = code.bytes(usize::from(count))?;
    let [rows] = code.take()?;
    for row in 0..rows {
        let values = code.bytes(entries.len())?;
        for (i, (&entry, &value)) in entries.iter().zip(values).enumerate() {
            if row != 0 || i != 0 {
                bus.tick();
            }
            bus.window_write(u32::from(window & 3), u32::from(entry), u32::from(value));
        }
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::super::{Rf, Stats, TRIMS, Trace};
    use super::*;
    use crate::registers::read;

    #[test]
    fn complete_program_runs_through_timeouts() {
        // The host fixture completes BBP writes but has no filter-ready
        // signal. Finish all sections even after the filter times out.
        let mut rf = Rf::new();
        rf.run(&TRIMS, &mut Trace::default()).expect("idle RF SPI");
        assert!(rf.stats.ran);
        assert!(!rf.successful());
        assert_eq!(rf.stats.bbp_timeouts, 0);
        assert!(rf.calibration.bank121().is_some());
        assert!(rf.calibration.trimmed());
        assert_eq!(rf.stats.bad_op, 0);
        assert_eq!(rf.stats.ops, 3454);
        assert_eq!(rf.stats.sections, 0x2dfc);
        assert_eq!(rf.stats.burst, 16);
        assert_eq!(rf.stats.lut_words, 512);
        assert_eq!(rf.stats.trims, 101);
        assert_eq!(rf.stats.delay_us, 157);
        assert_eq!(rf.stats.skipped, 3537);
    }

    #[test]
    fn handoff_probe_final_spi_command_must_finish_before_modem() {
        use crate::radio::{SpiTimeout, Startup};
        use crate::test_board::{RadioEvent, record_radio_start, with_chip};
        // V15 also touches the data register during initialization.
        // Count actual command strobes on a successful startup.
        let trace = record_radio_start(
            true,
            |_| {},
            || {
                assert_eq!(
                    Startup::new().configure(&mut Trace::default(), |_| {}),
                    Ok(true)
                );
            },
        );
        let count = trace
            .windows(2)
            .filter(|pair| {
                matches!(pair, [RadioEvent::Write(0x14028, hi), RadioEvent::Write(0x14028, lo)]
                    if hi & 0x10 != 0 && lo & 0x10 == 0)
            })
            .count();
        assert!(count > 1);
        // The penultimate case has a subsequent SPI command to poll busy.
        for n in [count.saturating_sub(1), count] {
            record_radio_start(
                true,
                |_| {},
                || {
                    with_chip(|chip| chip.rf_spi_stall_on = Some(n));
                    let mut enabled = false;
                    let result =
                        Startup::new().configure(&mut Trace::default(), |_| enabled = true);
                    assert!(with_chip(|chip| chip.rf_spi_stuck));
                    assert_eq!(
                        (result, enabled),
                        (Err(SpiTimeout), false),
                        "stalled on command {n} of {count}"
                    );
                },
            );
        }
    }

    #[test]
    fn spi_timeout_stops_startup_before_the_modem() {
        crate::test_board::with_chip(|chip| chip.rf_spi_stuck = true);
        let mut enabled = false;
        let result =
            crate::radio::Startup::new().configure(&mut Trace::default(), |_| enabled = true);
        assert_eq!(result, Err(crate::radio::SpiTimeout));
        assert!(!enabled);
    }

    #[test]
    fn spi_timeout_prevents_this_and_later_commands() {
        let mut stats = Stats::default();
        let mut trace = Trace::default();
        let mut bus = Bus {
            stats: &mut stats,
            trace: &mut trace,
        };
        write(0x1402c, 42);
        write(0x14028, 1 << 20);
        bus.spi(1, 2, 3);
        assert_eq!(read(0x1402c), 42);
        assert_eq!(read(0x14028), 1 << 20);
        write(0x14028, 0);
        bus.spi(2, 3, 4);
        assert_eq!(read(0x1402c), 42);
        assert_eq!(read(0x14028), 0);
        assert_eq!(stats.spi_timeouts, 1);
    }

    #[test]
    fn paired_deltas_wrap_and_advance_independently() {
        let mut stats = Stats::default();
        let mut trace = Trace::default();
        let mut bus = Bus {
            stats: &mut stats,
            trace: &mut trace,
        };
        let mut code = Code(&[
            0xd, 0xe, 7, 1, 1, 2, // Two rows starting at entry seven.
            3, 0, 0, 0, // Lane A adds three twice.
            0xff, 0xff, 0xff, 0xff, 2, 0, 0, 0, // Lane B adds -1, then two.
            0, 0, 0, 1, // Dictionary indices, one pair per row.
        ]);
        bus.tick();
        paired_lut(&mut code, &mut bus, None).expect("two complete pairs");
        assert!(code.0.is_empty());
        assert_eq!((stats.ops, stats.lut_words), (4, 4));
        assert_eq!(read(0x1402c), 1);
        assert_eq!(read(0x14028), 0x1080e);
    }

    #[test]
    fn reject_truncated_instructions_and_invalid_tables() {
        for bytes in [
            &[0x8b, 52, 0, 1, 1, 2, 3, 4][..],
            &[0x8c, 1],
            &[0x91, 1, 2, 3, 0, 0, 0, 0, 0],
            &[0x92, 0, 2, 5, 1, 1, 9],
            &[0x8e, 0xff, 0xff, 2, 0],
            &[0x7f, 0, 0, 0, 0],
        ] {
            let mut stats = Stats::default();
            let mut trace = Trace::default();
            let mut bus = Bus {
                stats: &mut stats,
                trace: &mut trace,
            };
            execute(&mut bus, &TRIMS, None, bytes, false);
            assert_eq!(stats.bad_op, bytes[0]);
            assert_eq!(stats.ops, 1);
        }
    }
}

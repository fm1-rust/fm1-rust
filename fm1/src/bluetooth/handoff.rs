// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Optional CPU0 diagnostics for the most recent discovery handoff.
//! The IRQ records control words in SRAM. It never logs payloads or keys.
//! The radio continues running between samples and even between register
//! reads within one sample. Do not use this trace to infer ownership.

use super::{
    Mode, Radio,
    baseband::BB,
    state::{RxOrder, RxOrigin},
};
use core::ptr::read_volatile;
use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

// Only the serialized BLE handler writes these six records. Independent
// atomic words also make a diagnostic read from another core race-free.
static LOG: [[AtomicU32; 3]; 6] = [const { [const { AtomicU32::new(0) }; 3] }; 6];

// Only the serialized CPU0 handler writes these counters. Pack each
// total and its subset together so readers see both from one sample.
static PAIRS: AtomicU32 = AtomicU32::new(0);
static SINGLES: AtomicU32 = AtomicU32::new(0);
static EARLY: AtomicU32 = AtomicU32::new(0);

fn counts(word: &AtomicU32) -> (u16, u16) {
    let [a, b, c, d] = word.load(Relaxed).to_le_bytes();
    (u16::from_le_bytes([a, b]), u16::from_le_bytes([c, d]))
}

fn count(word: &AtomicU32, mismatch: bool) {
    let (total, different) = counts(word);
    let total = total.saturating_add(1);
    let different = different.saturating_add(u16::from(mismatch));
    word.store(u32::from(total) | (u32::from(different) << 16), Relaxed);
}

/// Stable full pairs after both slots have carried connected data, and
/// the subset where RXTOG disagreed with the expected slot. Both counts
/// saturate at 65535 and span reconnections until reset.
#[must_use]
pub fn pair_counts() -> (u16, u16) {
    counts(&PAIRS)
}

/// Stable single-slot observations under the same conditions as
/// [`pair_counts`], and the subset with only the other slot filled.
/// A held slot can appear in several snapshots. Both counts saturate
/// at 65535 and span reconnections until reset.
#[must_use]
pub fn single_counts() -> (u16, u16) {
    counts(&SINGLES)
}

/// Like [`single_counts`], but before the cursor is established and
/// both slots have carried connected reports. The provisional cursor
/// may disagree with the filled slot even during normal discovery.
#[must_use]
pub fn early_single_counts() -> (u16, u16) {
    counts(&EARLY)
}

pub(super) fn observe(radio: &Radio, toggle: u8, filled: [bool; 2]) {
    let state = &radio.state;
    let steady = state.rx_order == RxOrder::Ordered && state.rx_origin == [RxOrigin::Connected; 2];
    // On a full ring compare the toggle with the established cursor.
    // For a single visible flag compare the slot itself, independently
    // of the toggle. Neither observation authorizes reading a descriptor.
    if filled == [true; 2] && steady {
        count(&PAIRS, toggle != state.rx_next);
    } else if filled[0] != filled[1] {
        let slot = u8::from(filled[1]);
        count(
            if steady { &SINGLES } else { &EARLY },
            slot != state.rx_next,
        );
    }
}

/// A control snapshot and, for a filled slot, its acquired report.
#[derive(Clone, Copy, Debug)]
pub struct Sample {
    /// Free-running TIMER4 ticks at 24 MHz.
    pub ticks: u32,
    /// Low to high bits: filled 0, filled 1, RXTOG, next slot, expected
    /// sequence number, central role. The two boundary samples omit headers.
    pub flags: u8,
    /// Advertising header, data header, and status, in register order.
    pub report: [u16; 3],
}

/// Copy the samples before and after setup, then the last discarded
/// discovery report for each slot and its first connected report.
/// Absent samples are empty.
/// Call from CPU0 foreground for a consistent view between BLE interrupts.
#[must_use]
pub fn snapshot() -> [Option<Sample>; 6] {
    crate::registers::with_interrupts_masked(|| {
        core::array::from_fn(|i| {
            let [ticks, headers, state] = LOG[i].each_ref().map(|word| word.load(Relaxed));
            let [a, b, c, d] = headers.to_le_bytes();
            let [e, f, flags, valid] = state.to_le_bytes();
            (valid != 0).then_some(Sample {
                ticks,
                flags,
                report: [
                    u16::from_le_bytes([a, b]),
                    u16::from_le_bytes([c, d]),
                    u16::from_le_bytes([e, f]),
                ],
            })
        })
    })
}

/// # Safety
/// CPU0 must serialize link setup and descriptor access. For a report,
/// the caller must hold the indicated filled slot through this call.
pub(super) unsafe fn record(radio: &Radio, report: Option<(usize, u16, u16)>) {
    let state = &radio.state;
    let ticks = crate::time::cycles();
    // SAFETY: Control bytes and RXTOG can be sampled on the active link.
    // Only read the extra header of an already acquired report.
    let (index, flags, adv, data, status) = unsafe {
        let central =
            state.mode == Mode::Initiating || (state.mode == Mode::Connected && state.master);
        let flags = (read_volatile(&raw const BB.block.cb.rxbufcntl[0]) & 1)
            | ((read_volatile(&raw const BB.block.cb.rxbufcntl[1]) & 1) << 1)
            | (u8::from(read_volatile(&raw const BB.block.cb.rxtog) & 1 != 0) << 2)
            | (state.rx_next << 3)
            | (state.rx_sn << 4)
            | (u8::from(central) << 5);
        if let Some((slot, data, status)) = report {
            // Use the driver's decision. A failed connected report with
            // LLID 0 must not overwrite the earlier discovery sample.
            let row =
                if state.mode == Mode::Connected && state.rx_origin[slot] == RxOrigin::Connected {
                    [4, 5]
                } else {
                    [2, 3]
                };
            (
                row[slot],
                flags,
                read_volatile(&raw const BB.block.cb.rxahdr[slot]),
                data,
                status,
            )
        } else {
            if state.mode != Mode::Connected {
                for row in &LOG {
                    row[2].store(0, Relaxed);
                }
            }
            (usize::from(state.mode == Mode::Connected), flags, 0, 0, 0)
        }
    };
    let row = &LOG[index];
    row[0].store(ticks, Relaxed);
    row[1].store(u32::from(adv) | (u32::from(data) << 16), Relaxed);
    row[2].store(
        u32::from(status) | (u32::from(flags) << 16) | (1 << 24),
        Relaxed,
    );
}

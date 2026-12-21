// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Legacy advertising channel scans, scan request backoff, and RX reports.
//! Initiating a connection uses the same scan timing and channel rotation.

use super::adapter::{Device, Radio};
use super::baseband::{self, BB};
use super::dma;
use super::registers::random_word;
use super::{Mode, compiler_barrier, sync_peripherals};
use crate::bluetooth::{Handler, Scan};
use core::ptr::{copy_nonoverlapping, read_volatile, write_volatile};

#[cfg(test)]
mod tests;

const SUPPRESS_REQUEST: u16 = 0x100;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Streak {
    None,
    Response,
    Miss,
}

/// After two unanswered requests, double the range of the random delay.
/// After two responses, halve it. The range starts at one and never exceeds
/// 256, so its inclusive upper bound minus one is a mask of 0 to 8 low bits.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Backoff {
    mask: u8,
    skip: u8,
    pending: bool,
    streak: Streak,
}

#[forbid(unsafe_code)]
impl Backoff {
    pub(super) const fn new() -> Self {
        Self {
            mask: 0,
            skip: 0,
            pending: false,
            streak: Streak::None,
        }
    }

    fn record(&mut self, outcome: Streak) {
        if self.streak != outcome {
            self.streak = outcome;
            return;
        }

        // Adding a low one doubles the range. At eight bits the discarded
        // high bit keeps the mask at 255. Shifting right bottoms out at zero.
        self.mask = match outcome {
            Streak::Miss => (self.mask << 1) | 1,
            Streak::Response => self.mask >> 1,
            Streak::None => self.mask,
        };
        self.streak = Streak::None;
    }

    /// Return the request bit for the next advertisement, or leave the
    /// format register untouched for scan responses and unrelated packets.
    fn observe(&mut self, kind: u8, random: impl FnOnce() -> u8) -> Option<u16> {
        match kind {
            0x04 if self.pending => {
                self.pending = false;
                self.record(Streak::Response);
                return None;
            }
            0x00 | 0x06 => {} // ADV_IND and ADV_SCAN_IND permit scan requests.
            _ => return None,
        }

        if self.skip == 0 {
            if self.pending {
                self.record(Streak::Miss);
            }
            self.pending = true;

            // For a power-of-two range, masking the random byte gives
            // the same remainder as division. Track skipped packets, one
            // less than the old countdown. Its 256th value wrapped to zero
            // and was clamped to one, meaning no skipped packets.
            let delay = random() & self.mask;
            self.skip = if delay == u8::MAX { 0 } else { delay };
        } else {
            self.skip = self.skip.saturating_sub(1);
        }
        Some(if self.skip == 0 { 0 } else { SUPPRESS_REQUEST })
    }
}

// Reserve four 625 us slots between windows. If the requested
// interval cannot fit that gap, give one slot to scanning and four to idle.
fn timing(interval: u16, window: u16) -> (u32, u32) {
    let interval = u32::from(interval);
    let window = u32::from(window);
    if window + 4 <= interval {
        (interval, window)
    } else if interval > 4 {
        (interval, interval.saturating_sub(4))
    } else {
        (5, 1)
    }
}

/// # Safety
/// CPU0 must serialize link zero with both BLE vectors and finish any
/// access to the old DMA slots before switching roles. On failure, leave
/// the control block and slots reserved until reset.
#[must_use]
pub(super) unsafe fn configure(
    radio: &mut Radio,
    interval: u16,
    window: u16,
    priority: u16,
) -> bool {
    let (interval, window) = timing(interval, window);
    // SAFETY: The caller serializes link changes on CPU0. Open stops link
    // zero before its control block and schedule are rewritten.
    unsafe {
        if !baseband::open(radio) {
            return false;
        }
        baseband::set_priority(priority);
        radio.link.write_column(8, 0);
        #[allow(
            clippy::arithmetic_side_effects,
            reason = "The window is bounded by u16::MAX slots"
        )]
        let window_us = window * 625;
        baseband::set_window(window_us);
        write_volatile(&raw mut BB.block.cb.wincntl2, 50);
        radio.link.write_column(1, interval & 0xffff);
        radio.link.write_column(15, interval >> 16);
    }
    true
}

/// # Safety
/// CPU0 must have configured the stopped link for scanning or initiation
/// and prepared both RX slots and both TX slots. Hardware can access them as
/// soon as the link starts. Exclude both vectors until the new role and
/// its state are installed.
pub(super) unsafe fn enable(radio: &mut Radio) {
    // SAFETY: Both callers have programmed both DMA slots. Publish them
    // before enabling the link, preserving the WL82 column write sequence.
    unsafe {
        sync_peripherals();
        radio.link.start_discovery();
    }
}

pub(super) fn start(radio: &mut Radio, scan: Scan) {
    // SAFETY: The adapter holds the sole CPU0 radio borrow. Configure
    // stops the old link before we touch its control block and DMA slots.
    unsafe {
        if !configure(radio, scan.interval, scan.window, 17) {
            return;
        }
        let filter = &raw mut BB.block.cb.filtercntl;
        write_volatile(filter, read_volatile(filter) & !8);
        radio.state.scan_active = scan.active;
        let format = if scan.active { 0 } else { SUPPRESS_REQUEST };
        write_volatile(&raw mut BB.block.cb.format, format);
        radio.link.write_column(6, 0x2100 | 37);
        dma::prepare_rx();

        // SCAN_REQ carries the scanner address followed by six bytes
        // reserved for the advertiser. Both fit after the TX slot prefix.
        let mut request = [0; 12];
        request[..6].copy_from_slice(&scan.address);
        let header = 3 | (u16::from(scan.random) << 4);
        for index in 0..2 {
            dma::write_payload(index, &request);
            write_volatile(&raw mut BB.block.cb.txahdr[index], header);
            write_volatile(&raw mut BB.block.cb.txdhdr[index], 12 << 8);
        }
        write_volatile(&raw mut BB.block.cb.txtog, 0);
        sync_peripherals();
        radio.link.write_column(2, 0x1000);
        let options = &raw mut BB.block.cb.optcntl;
        write_volatile(options, read_volatile(options) & !0x200);
        write_volatile(options, read_volatile(options) | 0xc00);
        radio.state.backoff = Backoff::new();
        radio.state.scan_ch = 37;
        radio.state.scan_evts = 0;
        enable(radio);
    }
    radio.state.mode = Mode::Scanning;
    radio.state.reconfigured = true;
}

pub(super) fn stop(radio: &mut Radio) {
    baseband::stop(radio, baseband::Stop::Scanning);
}

/// # Safety
/// The CPU0 scan handler must own RX slot `index` (0 or 1) through the
/// header writes and payload copy. The slot must be disjoint from
/// `device.packet`. Discard the slot snapshot if the callback reconfigures
/// the link, even if it starts another scan.
unsafe fn take(radio: &mut Radio, device: &mut Device<impl Handler>, index: usize) {
    // SAFETY: The receive loop selected one of the two completed slots.
    // Snapshot its status before the ordered readbacks that clear it.
    let (header, len, status, rssi) = unsafe {
        let header = read_volatile(&raw const BB.block.cb.rxahdr[index]).to_le_bytes()[0];
        let len = read_volatile(&raw const BB.block.cb.rxdhdr[index]).to_le_bytes()[1];
        let flags = read_volatile(&raw const BB.block.cb.rxstat[index]);
        let rssi = read_volatile(&raw const BB.block.cb.rssi[2]);
        let _ = read_volatile(&raw const BB.block.cb.lastchmap);
        dma::clear_rx_headers(index);
        (header, len, flags, rssi)
    };

    let kind = header & 0x0f;
    if status & 0x0f != 1 || !(6..=37).contains(&len) || matches!(kind, 3 | 5) {
        return;
    }

    let packet_len = usize::from(len) + 2;
    // SAFETY: Both slots reserve two bytes immediately before the payload.
    let pdu = unsafe {
        let pdu = dma::rx_pdu(index);
        *pdu = header;
        *pdu.add(1) = len;
        pdu
    };
    if radio.state.scan_active {
        let mut backoff = radio.state.backoff;
        let bits = backoff.observe(kind, || random_word(radio).to_le_bytes()[0]);
        radio.state.backoff = backoff;
        if let Some(bits) = bits {
            // SAFETY: The scan vector exclusively updates the request bit.
            unsafe {
                let format = &raw mut BB.block.cb.format;
                write_volatile(format, (read_volatile(format) & !SUPPRESS_REQUEST) | bits);
            }
        }
    }
    // SAFETY: The completed slot remains available until release_rx.
    // Copy at most 39 bytes into the separate CPU buffer before the
    // handler can restart the radio.
    unsafe { copy_nonoverlapping(pdu, device.packet.as_mut_ptr(), packet_len) };
    compiler_barrier();
    device
        .stack
        .advertisement(radio, &device.packet[..packet_len], rssi);
}

/// # Safety
/// Call from the serialized CPU0 RX or event vector after acknowledging
/// RX for the active scan. Hardware must leave flagged slots to software
/// until release. When neither flag is set, the previous slot with a
/// pending header must also remain free of DMA through the packet copy.
pub(super) unsafe fn receive(radio: &mut Radio, device: &mut Device<impl Handler>) {
    // The hardware can switch slots while we read both ownership bits. Retry
    // up to four snapshots and use the last observed toggle on a busy link.
    let mut attempts = 0u8;
    let (first, slots) = loop {
        // SAFETY: The non-nesting RX or event vector holds the radio.
        // The control block contains exactly two RX ownership fields.
        let (before, slots, after) = unsafe {
            let toggle = &raw const BB.block.cb.rxtog;
            let before = read_volatile(toggle) & 1;
            let slots = [
                read_volatile(&raw const BB.block.cb.rxbufcntl[0]),
                read_volatile(&raw const BB.block.cb.rxbufcntl[1]),
            ];
            (before, slots, read_volatile(toggle) & 1)
        };
        attempts = attempts.saturating_add(1);
        if before == after || attempts == 4 {
            break (usize::from(after), slots);
        }
    };

    let other = first ^ 1;
    // SAFETY: Only consume slots flagged for software. A callback can
    // replace the link, invalidating both the slot and the saved snapshot.
    unsafe {
        for index in [first, other] {
            if slots[index] & 1 != 0 {
                take(radio, device, index);
                if radio.state.reconfigured {
                    return;
                }
                dma::release_rx(index);
            }
        }

        // If neither flag was set, the previous slot may still have a
        // pending header or status. It has no ownership bit to release.
        if (slots[0] | slots[1]) & 1 == 0 && dma::has_rx_header(other) {
            take(radio, device, other);
        }
    }
}

/// # Safety
/// The CPU0 event handler must still own the interrupted scan or
/// initiation link. Its next channel must be in `37..=39` and both
/// priorities must be valid for that role.
pub(super) unsafe fn advance_channel(radio: &mut Radio, normal: u16, boosted: u16) {
    // SAFETY: The event vector still owns the active scan or initiating
    // link. Cycle channels 37 through 39 and boost every sixth event.
    unsafe {
        let channel = radio.state.scan_ch;
        radio.link.write_column(6, 0x2100 | u32::from(channel));
        radio.state.scan_ch = if channel >= 39 {
            37
        } else {
            channel.saturating_add(1)
        };
        radio.state.scan_evts = radio.state.scan_evts.wrapping_add(1);
        baseband::set_priority(if radio.state.scan_evts.is_multiple_of(6) {
            boosted
        } else {
            normal
        });
    }
}

/// # Safety
/// Call from the CPU0 scan event handler after servicing pending RX
/// and checking that no callback stopped or replaced the interrupted scan.
pub(super) unsafe fn event(radio: &mut Radio) {
    // SAFETY: The event vector checked that scanning still owns the link.
    unsafe { advance_channel(radio, 17, 26) }
}

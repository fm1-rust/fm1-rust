// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Legacy advertising channel scans, scan request backoff, and RX reports.
//! Initiating a connection uses the same scan timing and channel rotation.

use super::adapter::{Device, Radio};
use super::baseband::{self, BB};
use super::dma;
use super::registers::{fm1_ble_col_wr, fm1_ble_link_irqs_on, fm1_ble_rng32};
use super::{Mode, fm1_ble_compiler_barrier, sync_peripherals};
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
            self.skip -= 1;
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
        (interval, interval - 4)
    } else {
        (5, 1)
    }
}

pub(super) unsafe fn configure(radio: &mut Radio, interval: u16, window: u16, priority: u16) {
    let (interval, window) = timing(interval, window);
    // SAFETY: The caller serializes link changes on CPU0. Open stops link
    // zero before its control block and schedule are rewritten.
    unsafe {
        baseband::open(radio);
        baseband::set_priority(priority);
        fm1_ble_col_wr(radio, 0, 8, 0);
        baseband::set_window(window * 625);
        write_volatile(&raw mut BB.block.cb.wincntl2, 50);
        fm1_ble_col_wr(radio, 0, 1, interval & 0xffff);
        fm1_ble_col_wr(radio, 0, 15, interval >> 16);
    }
}

pub(super) unsafe fn enable(radio: &mut Radio) {
    // SAFETY: Both callers have programmed both DMA slots. Publish them
    // before enabling the link, preserving the WL82 column write sequence.
    unsafe {
        sync_peripherals();
        fm1_ble_link_irqs_on(radio, 0);
        fm1_ble_col_wr(radio, 0, 7, 0);
        fm1_ble_col_wr(radio, 0, 0, 0);
        fm1_ble_col_wr(radio, 0, 14, 0);
        fm1_ble_col_wr(radio, 0, 0, 0);
        fm1_ble_col_wr(radio, 0, 14, 0x8000);
    }
}

pub(super) fn start(radio: &mut Radio, scan: Scan) {
    // SAFETY: The adapter holds the sole CPU0 radio borrow. Configure
    // stops the old link before we touch its control block and DMA slots.
    unsafe {
        configure(radio, scan.interval, scan.window, 17);
        let filter = &raw mut BB.block.cb.filtercntl;
        write_volatile(filter, read_volatile(filter) & !8);
        radio.state.scan_active = scan.active;
        let format = if scan.active { 0 } else { SUPPRESS_REQUEST };
        write_volatile(&raw mut BB.block.cb.format, format);
        fm1_ble_col_wr(radio, 0, 6, 0x2100 | 37);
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
        fm1_ble_col_wr(radio, 0, 2, 0x1000);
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
    // SAFETY: The exclusive CPU0 radio borrow serializes this stop
    // with foreground operations and both interrupt vectors.
    unsafe { baseband::stop(radio, 1, 40_000) }
    radio.state.mode = Mode::Off;
    radio.state.reconfigured = true;
}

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
        let bits = backoff.observe(kind, || fm1_ble_rng32(radio).to_le_bytes()[0]);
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
    fm1_ble_compiler_barrier();
    device
        .stack
        .advertisement(radio, &device.packet[..packet_len], rssi);
}

pub(super) unsafe fn receive(radio: &mut Radio, device: &mut Device<impl Handler>) {
    // The hardware can switch slots while we read both ownership bits. Retry
    // up to four snapshots and use the last observed toggle on a busy link.
    let mut attempts = 0;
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
        attempts += 1;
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

pub(super) unsafe fn advance_channel(radio: &mut Radio, normal: u16, boosted: u16) {
    // SAFETY: The event vector still owns the active scan or initiating
    // link. Cycle channels 37 through 39 and boost every sixth event.
    unsafe {
        let channel = radio.state.scan_ch;
        fm1_ble_col_wr(radio, 0, 6, 0x2100 | u32::from(channel));
        radio.state.scan_ch = if channel >= 39 { 37 } else { channel + 1 };
        radio.state.scan_evts = radio.state.scan_evts.wrapping_add(1);
        baseband::set_priority(if radio.state.scan_evts.is_multiple_of(6) {
            boosted
        } else {
            normal
        });
    }
}

pub(super) unsafe fn event(radio: &mut Radio) {
    // SAFETY: The event vector checked that scanning still owns the link.
    unsafe { advance_channel(radio, 17, 26) }
}

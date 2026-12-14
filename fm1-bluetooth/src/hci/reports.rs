// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Bridge the link layer's scan queue to the host's pending HCI read.

use super::Scan;
use crate::stack::scan;
use bt_hci::event::{EventKind, EventPacket};
use core::task::{Poll, Waker};

// LE subevent, report count, event type, address type, six address bytes,
// data length, up to 31 data bytes, and RSSI (Core 5.4, Vol 4, E, 7.7.65.2).
pub(super) const MAX_EVENT: usize = 12 + 31;

// Only the mode is needed in the IRQ. The radio copies the timing and
// address at scan start. An idle scanner and its buffers belong in BSS.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Idle,
    Passive,
    Active,
}

pub(super) struct Reports {
    mode: Mode,
    queue: scan::ScanQueue,
    pub(super) reader: Option<Waker>,
    meta: bool,
    suppress_reports: bool,
}

impl Reports {
    pub(super) const fn new() -> Self {
        Self {
            mode: Mode::Idle,
            queue: scan::INITIAL,
            reader: None,
            // The default LE mask includes advertising reports, but the
            // LE Meta event is initially masked on the main event page.
            meta: false,
            suppress_reports: false,
        }
    }

    pub(super) fn configure(&mut self, scan: Option<Scan>) {
        // An outstanding read belongs to the host, not to one scan.
        // Forget the previous scan's data but keep its reader registered.
        self.queue.clear();
        self.mode = match scan {
            None => Mode::Idle,
            Some(config) if config.active => Mode::Active,
            Some(_) => Mode::Passive,
        };
    }

    pub(super) fn scanning(&self) -> bool {
        self.mode != Mode::Idle
    }

    pub(super) fn mask(&mut self, meta: Option<bool>, advertising: Option<bool>) {
        self.meta = meta.unwrap_or(self.meta);
        if let Some(enabled) = advertising {
            self.suppress_reports = !enabled;
        }
        if !self.meta || self.suppress_reports {
            self.queue.clear();
        }
    }

    pub(super) fn advertisement(&mut self, pdu: &[u8], rssi: u16) {
        if !self.scanning() || !self.meta || self.suppress_reports {
            return;
        }
        let [header, length, payload @ ..] = pdu else {
            return;
        };
        if payload.len() != usize::from(*length) {
            return;
        }
        // A passive scan never issues SCAN_REQ. A stray response may be
        // left over from active scanning. Directed and extended PDUs use
        // different payload layouts and cannot be forwarded as AD data.
        match header & 0x0f {
            0 | 2 | 6 => {}
            4 if self.mode == Mode::Active => {}
            _ => return,
        }
        self.queue.enqueue(pdu, rssi);
    }

    pub(super) fn take_waker(&mut self) -> Option<Waker> {
        if self.queue.is_empty() {
            return None;
        }
        self.reader.take()
    }

    pub(super) fn poll_report(&mut self, reader: &mut Option<Waker>) -> Poll<Report> {
        let mut pdu = [0; 39];
        if self.queue.take(&mut pdu).is_some() {
            return Poll::Ready(Report(pdu));
        }
        core::mem::swap(reader, &mut self.reader);
        Poll::Pending
    }
}

/// Owned snapshot of a validated PDU. Format the HCI event after the
/// radio interrupts are unmasked, borrowing only the caller's buffer.
pub(super) struct Report([u8; 39]);

impl Report {
    pub(super) fn event(self, buf: &mut [u8; MAX_EVENT]) -> EventPacket<'_> {
        let [header, len, ..] = self.0;
        // Legacy advertising PDU types and HCI event types have different
        // assignments for ADV_NONCONN_IND and ADV_SCAN_IND. The TxAdd bit
        // is the address type. Both layers send the address LSB first.
        let kind = match header & 0x0f {
            0 => 0,
            2 => 3,
            6 => 2,
            4 => 4,
            _ => unreachable!("only legacy reports are queued"),
        };
        let data_len = len.wrapping_sub(6);
        let end = 11 + usize::from(data_len);
        buf[..4].copy_from_slice(&[2, 1, kind, (header >> 6) & 1]);
        buf[4..10].copy_from_slice(&self.0[2..8]);
        buf[10] = data_len;
        buf[11..end].copy_from_slice(&self.0[8..usize::from(len) + 2]);
        // The WL82 gives us a raw 16-bit reading with no established dBm
        // calibration. HCI reserves 127 for unavailable signal strength.
        buf[end] = 127;
        EventPacket {
            kind: EventKind::Le,
            data: &buf[..=end],
        }
    }
}

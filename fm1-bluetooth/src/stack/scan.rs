// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Advertising reports and the queue shared by the scanner and foreground.
//!
//! The radio interrupt enqueues reports. Foreground code masks the radio
//! interrupts before borrowing the stack, so each operation has exclusive
//! access to the queue, including its read and write cursors.

use super::controller::{Bound, Host};
use super::link::State;

const CAPACITY: usize = 16;

// Scan for 37.5 ms every 40 ms, both while discovering an advertiser and
// while waiting to send it CONNECT_IND. The radio uses 625 us units.
pub(super) const INTERVAL: u16 = 64;
pub(super) const WINDOW: u16 = 60;

struct Report {
    packet: [u8; 39],
    len: u8,
    rssi: u16,
}

pub(crate) struct ScanQueue {
    reports: [Report; CAPACITY],
    write: usize,
    read: usize,
}

pub(crate) const INITIAL: ScanQueue = ScanQueue {
    reports: [const {
        Report {
            packet: [0; 39],
            len: 0,
            rssi: 0,
        }
    }; CAPACITY],
    write: 0,
    read: 0,
};

impl ScanQueue {
    pub(crate) fn clear(&mut self) {
        self.read = self.write;
    }

    fn push(&mut self, packet: &[u8], rssi: u16) {
        // The MIDI central only needs ADV_IND and SCAN_RSP. An HCI
        // observer can also report nonconnectable advertisers.
        if packet
            .first()
            .is_some_and(|header| matches!(header & 0x0f, 0 | 4))
        {
            self.enqueue(packet, rssi);
        }
    }

    #[cfg(feature = "hci")]
    pub(crate) fn is_empty(&self) -> bool {
        self.read == self.write
    }

    pub(crate) fn enqueue(&mut self, packet: &[u8], rssi: u16) {
        // Two-byte header, six-byte address, up to 31 bytes of data.
        let Ok(len @ 8..=39) = u8::try_from(packet.len()) else {
            return;
        };

        // The producer never laps the consumer. Wrapping subtraction
        // therefore gives the number of queued reports even across zero.
        if self.write.wrapping_sub(self.read) >= CAPACITY {
            return;
        }
        let report = &mut self.reports[self.write % CAPACITY];
        report.packet[..packet.len()].copy_from_slice(packet);
        report.len = len;
        report.rssi = rssi;
        self.write = self.write.wrapping_add(1);
    }

    pub(crate) fn take(&mut self, pdu: &mut [u8; 39]) -> Option<(usize, u16)> {
        if self.read == self.write {
            return None;
        }
        let report = &self.reports[self.read % CAPACITY];
        let len = usize::from(report.len);
        pdu[..len].copy_from_slice(&report.packet[..len]);
        self.read = self.read.wrapping_add(1);
        Some((len, report.rssi))
    }
}

impl super::Stack {
    /// Copy the next report into caller storage. Return only the received
    /// bytes, including the two-byte header, and the raw signal strength.
    pub fn report<'a>(&mut self, pdu: &'a mut [u8; 39]) -> Option<(&'a [u8], u16)> {
        let (len, rssi) = self.controller.scan.take(pdu)?;
        Some((&pdu[..len], rssi))
    }
}

impl<R: crate::Radio, H: Host<R>> Bound<'_, R, H> {
    pub(super) fn scan(&mut self) {
        self.state.link.state = State::Scanning;
        self.radio.scan_start(crate::Scan {
            interval: INTERVAL,
            window: WINDOW,
            active: true,
            address: self.state.link.addr,
            random: self.state.link.addr_rand != 0,
        });
    }

    pub(super) fn advertisement(&mut self, packet: &[u8], rssi: u16) {
        if self.state.scanning() {
            self.state.scan.push(packet, rssi);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::INITIAL;
    use crate::stack::simulation::Peer;

    #[test]
    fn reports_preserve_order_and_signal_strength_across_counter_wrap() {
        let mut queue = INITIAL;
        let mut packet = [0x40, 6, 0, 1, 2, 3, 4, 0xc0];
        let mut output = [0; 39];
        queue.read = usize::MAX - 7;
        queue.write = queue.read;

        // The ring holds 16 entries. Drop the seventeenth report
        // without overwriting the oldest unread address or its RSSI.
        for i in 0..17u8 {
            packet[2] = i;
            queue.push(&packet, 200 + u16::from(i));
        }
        for i in 0..16u8 {
            packet[2] = i;
            assert_eq!(queue.take(&mut output), Some((8, 200 + u16::from(i))));
            assert_eq!(&output[..8], &packet);
        }
        assert_eq!(queue.take(&mut output), None);
    }

    #[test]
    fn clearing_one_queue_preserves_other_scan_queues() {
        let mut first = INITIAL;
        let mut second = INITIAL;
        let packet = [0x40, 6, 0, 1, 2, 3, 4, 0xc0];
        let mut output = [0; 39];
        first.push(&packet, 1);
        second.push(&packet, 2);
        first.clear();
        assert_eq!(first.take(&mut output), None);
        assert_eq!(second.take(&mut output), Some((8, 2)));
        first.push(&packet, 3);
        assert_eq!(first.take(&mut output), Some((8, 3)));
    }

    #[test]
    fn only_queue_legacy_advertisements_and_scan_responses_that_fit() {
        let mut peer = Peer::new();
        let mut packet = [0x55; 39];
        packet[..2].copy_from_slice(&[0x44, 37]);
        let mut output = [0; 39];

        // A valid report outside a scan window is ignored.
        peer.stack().advertisement(&packet, 0);
        peer.stack().start(&Peer::ADDR, crate::Role::Central);
        peer.stack().advertisement(&[], 1);
        peer.stack().advertisement(&packet[..7], 2);
        peer.stack().advertisement(&[0; 40], 3);
        peer.stack().advertisement(&[1; 8], 4);
        assert_eq!(peer.state.report(&mut output), None);
        peer.stack().advertisement(&packet, 5);
        assert_eq!(peer.state.report(&mut output), Some((&packet[..], 5)));
        // A shorter report must not expose the previous report's trailing bytes.
        let short = [0x40, 6, 0, 1, 2, 3, 4, 0xc0];
        peer.stack().advertisement(&short, 6);
        assert_eq!(peer.state.report(&mut output), Some((&short[..], 6)));
    }
}

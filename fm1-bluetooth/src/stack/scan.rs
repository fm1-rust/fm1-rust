// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Advertising reports and the queue shared by the scanner and foreground.
//!
//! The radio interrupt enqueues reports. Foreground code masks the radio
//! interrupts before borrowing the stack, so each operation has exclusive
//! access to the queue, including its read and write cursors.

use super::link::{LL_ADV, LL_OFF, LL_SCAN};

const CAPACITY: usize = 16;

struct Report {
    packet: [u8; 39],
    len: u8,
    rssi: u16,
}

pub(super) struct ScanQueue {
    reports: [Report; CAPACITY],
    write: u32,
    read: u32,
}

pub(super) const INITIAL: ScanQueue = ScanQueue {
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
    pub(super) fn clear(&mut self) {
        self.read = self.write;
    }

    fn push(&mut self, packet: &[u8], rssi: u16) {
        // Both ADV_IND and SCAN_RSP carry a two-byte header, a six-byte
        // advertiser address, and up to 31 bytes of data.
        if !(8..=39).contains(&packet.len()) || !matches!(packet[0] & 0x0f, 0 | 4) {
            return;
        }

        // The producer never laps the consumer. Wrapping subtraction
        // therefore gives the number of queued reports even across zero.
        if self.write.wrapping_sub(self.read) >= CAPACITY as u32 {
            return;
        }
        let report = &mut self.reports[self.write as usize % CAPACITY];
        report.packet[..packet.len()].copy_from_slice(packet);
        report.len = packet.len() as u8;
        report.rssi = rssi;
        self.write = self.write.wrapping_add(1);
    }

    fn take(&mut self, pdu: &mut [u8; 39]) -> Option<(usize, u16)> {
        if self.read == self.write {
            return None;
        }
        let report = &self.reports[self.read as usize % CAPACITY];
        let len = usize::from(report.len);
        pdu[..len].copy_from_slice(&report.packet[..len]);
        self.read = self.read.wrapping_add(1);
        Some((len, report.rssi))
    }
}

impl super::Stack {
    /// Take a pending scan report. Returns its length and raw signal strength.
    pub fn report(&mut self, pdu: &mut [u8; 39]) -> Option<(usize, u16)> {
        self.scan.take(pdu)
    }
}

impl<R: crate::Radio> super::Session<'_, R> {
    pub(super) fn ll_scan_start(&mut self) {
        self.state.link.state = LL_SCAN as u8;
        self.radio
            .scan_start(64, 60, 1, self.state.link.addr_rand, &self.state.link.addr);
    }

    pub(super) fn ble_ll_scanning(&self) -> i32 {
        i32::from(u32::from(self.state.link.state) == LL_SCAN)
    }

    pub(super) fn ble_ll_hw_adv_report(&mut self, packet: &[u8], rssi: u16) {
        if self.ble_ll_scanning() != 0 {
            self.state.scan.push(packet, rssi);
        }
    }

    pub(super) fn ble_ll_scan(&mut self, on: i32) {
        self.state.link.scan_want = u8::from(on != 0);
        let state = u32::from(self.state.link.state);
        if on != 0 && self.state.link.enabled != 0 && matches!(state, LL_ADV | LL_OFF) {
            if state == LL_ADV {
                self.radio.adv_stop();
            }
            self.ll_scan_start();
        } else if on == 0 && state == LL_SCAN {
            self.radio.scan_stop();
            self.state.link.state = LL_OFF as u8;
            if self.state.link.enabled != 0 {
                self.ll_adv_start();
            }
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
        queue.read = u32::MAX - 7;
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
        peer.stack().start(&Peer::ADDR, true);
        peer.stack().advertisement(&[], 1);
        peer.stack().advertisement(&packet[..7], 2);
        peer.stack().advertisement(&[0; 40], 3);
        peer.stack().advertisement(&[1; 8], 4);
        assert_eq!(peer.state.report(&mut output), None);
        peer.stack().advertisement(&packet, 5);
        assert_eq!(peer.state.report(&mut output), Some((39, 5)));
        assert_eq!(output, packet);
    }
}

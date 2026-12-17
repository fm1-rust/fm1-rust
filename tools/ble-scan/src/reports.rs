// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Collect observations from TrouBLE's foreground event handler.

use bt_hci::param::LeAdvEventKind;
use core::cell::RefCell;
use fm1_bluetooth::midi::MIDI_SERVICE;
use heapless::HistoryBuf;
use trouble_host::{
    advertise::AdStructure,
    prelude::{Address, EventHandler, LeAdvReportsIter},
};

#[derive(Clone, Copy)]
pub struct Peer {
    pub address: Address,
    pub hercules: bool,
    pub midi: bool,
}

#[derive(Default)]
pub struct Round {
    pub number: u32,
    pub advertisements: u32,
    pub responses: u32,
    pub peer: Option<Peer>,
    #[cfg(feature = "connect")]
    pub mtu: Option<u16>,
    #[cfg(feature = "connect")]
    pub completed: usize,
    #[cfg(feature = "connect")]
    pub disconnect: bool,
    #[cfg(feature = "midi")]
    pub input: crate::midi::Input,
    #[cfg(feature = "encrypted")]
    pub retries: crate::connect::LinkRetries,
    midi_sources: HistoryBuf<Address, 8>,
}

impl Round {
    pub fn counts(&self) -> (u32, u32) {
        (self.advertisements, self.responses)
    }

    fn observe(&mut self, address: Address, response: bool, data: &[u8]) {
        let count = if response {
            &mut self.responses
        } else {
            &mut self.advertisements
        };
        *count = count.saturating_add(1);

        // The service list and device name often arrive separately.
        // Only combine reports from the same address and address type.
        let mut peer = Peer {
            address,
            hercules: false,
            midi: false,
        };
        for field in AdStructure::decode(data).map_while(Result::ok) {
            match field {
                AdStructure::CompleteServiceUuids128(ids)
                | AdStructure::IncompleteServiceUuids128(ids) => {
                    peer.midi |= ids.contains(&MIDI_SERVICE);
                }
                AdStructure::CompleteLocalName(name) | AdStructure::ShortenedLocalName(name) => {
                    peer.hercules |= is_hercules(name);
                }
                _ => {}
            }
        }
        // Track a few MIDI advertisers while waiting for a name. Another
        // device's reports can arrive between ADV_IND and SCAN_RSP.
        if self.midi_sources.as_slice().contains(&address) {
            peer.midi = true;
        } else if peer.midi {
            self.midi_sources.write(address);
        }
        match &mut self.peer {
            Some(prev) if prev.address == address => {
                prev.midi |= peer.midi;
                prev.hercules |= peer.hercules;
            }
            // Show a MIDI advertiser while waiting for the Hercules.
            // Once found, keep that device on screen through the pause.
            Some(prev) if prev.hercules || !peer.hercules => {}
            _ if peer.hercules || peer.midi => self.peer = Some(peer),
            _ => {}
        }
    }
}

fn is_hercules(name: &[u8]) -> bool {
    let compact = name
        .iter()
        .filter(|b| b.is_ascii_alphanumeric())
        .map(u8::to_ascii_lowercase);
    compact.clone().eq(b"djcontrolmixultra".iter().copied())
        || compact.eq(b"herculesdjcontrolmixultra".iter().copied())
}

#[derive(Default)]
pub struct Reports(pub RefCell<Round>);

impl Reports {
    pub fn restart(&self) {
        let mut round = self.0.borrow_mut();
        *round = Round {
            number: round.number.wrapping_add(1),
            #[cfg(feature = "encrypted")]
            retries: round.retries,
            ..Round::default()
        };
    }
}

impl EventHandler for Reports {
    #[cfg(feature = "connect")]
    fn on_packets_completed(&self, count: usize) {
        let mut round = self.0.borrow_mut();
        round.completed = round.completed.saturating_add(count);
    }

    fn on_adv_reports(&self, reports: LeAdvReportsIter<'_>) {
        let mut round = self.0.borrow_mut();
        for report in reports.flatten() {
            round.observe(
                Address::new(report.addr_kind, report.addr),
                report.event_kind == LeAdvEventKind::ScanRsp,
                report.data,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use trouble_host::prelude::{AddrKind, BdAddr};

    const NAME: &[u8] = b"\x14\x09DJControl Mix Ultra";
    const MIDI: &[u8] = b"\x11\x07\x00\xc7\xc4\x4e\xe3\x6c\x51\xa7\x33\x4b\xe8\xed\x5a\x0e\xb8\x03";

    #[cfg(feature = "connect")]
    #[test]
    fn a_new_attempt_requires_its_own_mtu_and_transmit_completions() {
        let reports = Reports::default();
        reports.restart();
        reports.0.borrow_mut().mtu = Some(247);
        reports.on_packets_completed(1);
        reports.on_packets_completed(2);
        assert_eq!(reports.0.borrow().completed, 3);

        reports.restart();
        let round = reports.0.borrow();
        assert_eq!(round.number, 2);
        assert_eq!(round.mtu, None);
        assert_eq!(round.completed, 0);
    }

    #[test]
    fn split_reports_work_in_both_orders_and_expire_on_restart() {
        let address = Address::random([1, 2, 3, 4, 5, 0xc6]);
        let reports = Reports::default();
        for (first, second) in [(MIDI, NAME), (NAME, MIDI)] {
            reports.restart();
            let mut round = reports.0.borrow_mut();
            assert!(round.peer.is_none());
            round.observe(address, false, first);
            round.observe(address, true, second);
            let peer = round.peer.expect("controller found");
            assert!(peer.hercules && peer.midi);
            assert_eq!((round.advertisements, round.responses), (1, 1));
        }
    }

    #[test]
    fn other_devices_cannot_supply_the_service() {
        let mut round = Round::default();
        let address = [1, 2, 3, 4, 5, 0xc6];
        let public = Address::new(AddrKind::PUBLIC, BdAddr::new(address));
        round.observe(public, false, MIDI);
        round.observe(Address::random(address), true, NAME);
        round.observe(public, false, MIDI);
        let peer = round.peer.expect("Hercules takes precedence");
        assert!(peer.hercules && !peer.midi);
    }

    #[test]
    fn interleaved_midi_sources_do_not_hide_the_hercules() {
        let mut round = Round::default();
        let other = Address::random([1, 2, 3, 4, 5, 0xc6]);
        let hercules = Address::random([2, 3, 4, 5, 6, 0xc7]);
        round.observe(other, false, MIDI);
        round.observe(hercules, false, MIDI);
        round.observe(other, true, b"\x04\x09ABC");
        round.observe(hercules, true, NAME);
        let peer = round.peer.expect("controller found");
        assert_eq!(peer.address, hercules);
        assert!(peer.hercules && peer.midi);
    }
}

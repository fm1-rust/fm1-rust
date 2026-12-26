// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! State and events below the host/controller boundary.
//!
//! The radio supplies link packets. The controller handles control traffic,
//! encryption, and fragmentation. The host receives plaintext fragments
//! and can respond before the radio asks for its next packet.
//! No event, radio borrow, or reference to a receive buffer escapes a call.

use super::{initiator, link, scan};
use crate::Radio;

// Four outstanding ACL packets fit in the same 1 KiB ring used by MIDI.
#[cfg(feature = "hci")]
pub(crate) const ACL_COUNT: u8 = 4;
#[cfg(feature = "hci")]
pub(crate) const ACL_SIZE: u16 = 251;

/// A single radio link. The host owns MIDI, L2CAP reassembly, and pairing policy.
pub(crate) struct Controller {
    pub(super) link: link::LinkState,
    pub(super) initiator: initiator::InitiatorState,
    pub(crate) scan: scan::ScanQueue,
}

impl Controller {
    pub(crate) const fn new() -> Self {
        Self {
            link: link::EMPTY,
            initiator: initiator::INITIAL,
            scan: scan::INITIAL,
        }
    }

    pub(crate) fn bind<'a, R: Radio, H: Host<R>>(
        &'a mut self,
        radio: &'a mut R,
        host: &'a mut H,
    ) -> Bound<'a, R, H> {
        Bound {
            state: self,
            radio,
            host,
        }
    }

    pub(crate) fn initiating(&self) -> bool {
        self.link.state == link::State::Initiating
    }

    pub(super) fn central(&self) -> bool {
        self.connected() && self.link.central
    }

    pub(super) fn scanning(&self) -> bool {
        self.link.state == link::State::Scanning
    }
}

/// HCI reports local termination for both a deliberate stop and an AES
/// failure. Keep the cause until the host has recorded its diagnostics.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Disconnect {
    Reason(u8),
    AesFault,
}

impl Disconnect {
    pub(crate) fn code(self) -> u8 {
        match self {
            Self::Reason(reason) => reason,
            Self::AesFault => link::BLE_ERR_LOCAL_HOST,
        }
    }
}

/// A data event is one link fragment. A start begins with the L2CAP header.
/// A continuation belongs to the previous start, even across control PDUs.
#[cfg_attr(test, derive(Debug, PartialEq, Eq))]
pub(crate) enum Event<'a> {
    Connected,
    Disconnected(Disconnect),
    Data {
        start: bool,
        payload: &'a [u8],
    },
    /// The peer acknowledged the last link fragment of one host packet.
    #[cfg(feature = "hci")]
    AclCompleted,
    Encryption(Result<(), u8>),
    ConnectionEventEnd,
}

/// Synchronous callbacks at radio interrupt priority. The host owns the
/// policy for returning to scanning or advertising after disconnection.
pub(crate) trait Host<R: Radio> {
    fn event(&mut self, controller: &mut Controller, radio: &mut R, event: Event<'_>);

    /// The peripheral needs a key before it can finish the encryption
    /// procedure. Only the host knows about pairing and stored bonds.
    fn key(&self, rand: &[u8; 8], ediv: u16) -> Option<[u8; 16]>;

    fn encryption_allowed(&self, radio: &R) -> bool;
}

/// A short-lived borrow for processing one command or radio callback.
pub(crate) struct Bound<'a, R, H> {
    pub(super) state: &'a mut Controller,
    pub(super) radio: &'a mut R,
    pub(super) host: &'a mut H,
}

impl<R: Radio, H: Host<R>> Bound<'_, R, H> {
    #[inline(always)]
    pub(super) fn notify(&mut self, event: Event<'_>) {
        self.host.event(self.state, self.radio, event);
    }
}

#[cfg(test)]
mod tests {
    use super::super::simulation::{Peer, Radio as SimRadio};
    use super::*;

    // Check borrowed data in the callback, before the radio reuses the buffer.
    struct Expect(&'static [Event<'static>]);

    impl Host<SimRadio> for Expect {
        fn event(&mut self, controller: &mut Controller, _: &mut SimRadio, event: Event<'_>) {
            let (next, rest) = self.0.split_first().expect("unexpected event");
            assert_eq!(&event, next);
            assert_eq!(
                controller.connected(),
                !matches!(event, Event::Disconnected(_))
            );
            self.0 = rest;
        }

        fn key(&self, _: &[u8; 8], _: u16) -> Option<[u8; 16]> {
            None
        }

        fn encryption_allowed(&self, _: &SimRadio) -> bool {
            false
        }
    }

    #[test]
    fn a_host_can_connect_from_idle_and_receive_fragments_without_midi() {
        let mut host = Expect(&[
            Event::Connected,
            Event::Data {
                start: true,
                payload: &[3, 0, 4, 0, 0x1b],
            },
            Event::Data {
                start: false,
                payload: &[14, 0],
            },
            Event::ConnectionEventEnd,
            Event::Disconnected(Disconnect::Reason(0x13)),
        ]);
        let mut controller = Controller::new();
        let mut radio = SimRadio::new();
        let mut driver = controller.bind(&mut radio, &mut host);
        driver.initialize(&Peer::ADDR, 1);

        assert!(driver.initiate(&Peer::REMOTE, true));
        driver.cancel_initiation();
        driver.central_connected(); // Late completion after cancellation.
        assert_eq!(driver.state.link.state, link::State::Off);

        assert!(driver.initiate(&Peer::REMOTE, true));
        driver.central_connected();
        let mut scratch = [0; 251];
        driver.receive(&[2, 5, 3, 0, 4, 0, 0x1b], &mut scratch);
        driver.receive(&[3, 1, 0x12], &mut scratch); // LL_PING_REQ stays in the controller.
        driver.receive(&[1, 2, 14, 0], &mut scratch);
        driver.event_end(0, true);
        driver.receive(&[3, 2, 2, 0x13], &mut scratch);
        driver.event_end(1, true);

        assert!(host.0.is_empty());
        assert_eq!(controller.link.state, link::State::Off);
    }

    #[cfg(feature = "hci")]
    #[test]
    fn acl_credits_follow_packet_boundaries_across_interleaved_control() {
        let mut host = Expect(&[Event::Connected, Event::AclCompleted, Event::AclCompleted]);
        let mut controller = Controller::new();
        let mut radio = SimRadio::new();
        let mut driver = controller.bind(&mut radio, &mut host);
        driver.initialize(&Peer::ADDR, 1);
        assert!(!driver.initiate_with(&Peer::REMOTE, true, 64, 60, 5, 200));
        assert!(driver.initiate_with(&Peer::REMOTE, true, 64, 60, 18, 250));
        driver.central_connected();
        assert_eq!(driver.state.interval(), 18);
        assert_eq!(driver.state.timeout(), 250);
        assert!(!driver.state.established());
        driver.receive(&[1, 0], &mut [0; 251]);
        assert!(driver.state.established());

        // One 52-octet L2CAP payload in two 28-octet ACL packets. The
        // default link limit of 27 splits each packet once more.
        let mut first = [0x55; 28];
        first[..4].copy_from_slice(&[52, 0, 4, 0]);
        assert!(driver.state.send_acl(true, &first));
        assert!(driver.state.send_acl(false, &[0x66; 28]));

        let mut pdu = [0; 257];
        let packet = driver.transmit(&mut pdu).expect("first fragment");
        assert_eq!(packet.len(), 29);
        assert_eq!(&packet[..6], &[0x12, 27, 52, 0, 4, 0]);
        driver.receive(&[3, 1, 0x12], &mut [0; 251]); // LL_PING_REQ
        assert_eq!(driver.transmit(&mut pdu), Some(&[0x13, 1, 0x13][..])); // LL_PING_RSP
        driver.tx_acked();
        assert_eq!(driver.transmit(&mut pdu), Some(&[0x11, 1, 0x55][..]));
        driver.tx_acked();
        assert_eq!(driver.host.0.len(), 2);

        let packet = driver.transmit(&mut pdu).expect("second ACL packet");
        assert_eq!(packet.len(), 29);
        assert_eq!(&packet[..3], &[0x11, 27, 0x66]);
        driver.tx_acked(); // Last fragment of the first ACL packet.
        assert_eq!(driver.host.0.len(), 1);
        assert_eq!(driver.transmit(&mut pdu), Some(&[1, 1, 0x66][..]));
        driver.tx_acked();
        assert_eq!(driver.host.0.len(), 1);
        driver.tx_acked(); // Last fragment of the second ACL packet.
        driver.tx_acked(); // No outstanding packets.
        assert!(host.0.is_empty());
    }
}

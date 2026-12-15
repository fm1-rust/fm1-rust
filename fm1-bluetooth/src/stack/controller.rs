// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! State and events below the host/controller boundary.
//!
//! The radio supplies link packets. The controller handles control traffic,
//! encryption, and fragmentation. The host receives plaintext fragments
//! and can respond before the radio asks for its next packet.
//! No event, radio borrow, or reference to a receive buffer escapes a call.

use super::{initiator, link, scan};
use crate::Radio;

/// A single radio link. The host owns MIDI, L2CAP reassembly, and pairing policy.
pub(super) struct Controller {
    pub(super) link: link::LinkState,
    pub(super) initiator: initiator::InitiatorState,
    pub(super) scan: scan::ScanQueue,
}

impl Controller {
    pub(super) const fn new() -> Self {
        Self {
            link: link::EMPTY,
            initiator: initiator::INITIAL,
            scan: scan::INITIAL,
        }
    }

    pub(super) fn bind<'a, R: Radio, H: Host<R>>(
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

    pub(super) fn initiating(&self) -> bool {
        self.link.state == link::State::Initiating
    }

    pub(super) fn central(&self) -> bool {
        self.connected() && self.link.central
    }

    pub(super) fn scanning(&self) -> bool {
        self.link.state == link::State::Scanning
    }
}

/// A data event is one link fragment. A start begins with the L2CAP header.
/// A continuation belongs to the previous start, even across control PDUs.
#[cfg_attr(test, derive(Debug, PartialEq, Eq))]
pub(super) enum Event<'a> {
    Connected,
    Disconnected(u8),
    Data { start: bool, payload: &'a [u8] },
    Encryption(Result<(), u8>),
    ConnectionEventEnd,
}

/// Synchronous callbacks at radio interrupt priority. The host owns the
/// policy for returning to scanning or advertising after disconnection.
pub(super) trait Host<R: Radio> {
    fn event(&mut self, controller: &mut Controller, radio: &mut R, event: Event<'_>);

    /// The peripheral needs a key before it can finish the encryption
    /// procedure. Only the host knows about pairing and stored bonds.
    fn key(&self, rand: &[u8; 8], ediv: u16) -> Option<[u8; 16]>;

    fn encryption_allowed(&self, radio: &R) -> bool;
}

/// A short-lived borrow for processing one command or radio callback.
pub(super) struct Bound<'a, R, H> {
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
            Event::Disconnected(0x13),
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
}

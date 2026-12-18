// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! BLE link, host, and application state for a single radio.

use crate::{LinkEvent, Radio, Role};
use controller::{Bound, Controller};
use host::MidiHost;

pub use central::CentralFailure;

mod att;
mod central;
pub(crate) mod connection;
pub(crate) mod controller;
mod crypto;
mod gatt;
mod host;
mod initiator;
mod link;
mod prim;
pub(crate) mod scan;
mod security;
#[cfg(feature = "hci-pairing")]
pub(crate) use security::admission::Admission;
#[cfg(feature = "hci-pairing")]
pub use security::admission::{SetupError, SetupReport};
#[cfg(test)]
pub(crate) mod simulation;

/// What the central is waiting for during connection setup.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PairingStage {
    /// The peer's link layer features.
    Features,
    /// A pairing response.
    Response,
    /// The peer's commitment to its random value.
    Confirm,
    /// The peer's random value.
    Random,
    /// The link to start encryption.
    Encryption,
    /// Distribution of keys for subsequent connections.
    Keys,
    /// Encryption using an existing bond.
    Resume,
}

/// Link-layer encryption state at one instant on the current connection.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Encryption {
    /// Whether this link is currently encrypted.
    pub active: bool,
    /// Mutual LE Encryption support, if the local radio advertises it
    /// and the peer supplied a valid feature octet.
    pub supported: Option<bool>,
    /// Current pairing or key reuse operation, if any.
    pub stage: Option<PairingStage>,
}

/// A single BLE link with its own protocol state, buffers, and volatile bond.
///
/// After initializing the radio, [bind it](Self::bind) and call
/// [`Session::start`]. Keep this state between events and bind the same
/// radio again to deliver each packet or connection event.
pub struct Stack {
    controller: Controller,
    host: MidiHost,
}

// The MIDI endpoint resumes its selected role between connections.
// A controller by itself always returns to idle.
#[derive(Clone, Copy)]
enum Idle {
    Off,
    Advertise,
    Scan,
}

impl Stack {
    /// Reserve an idle stack and its buffers without allocating.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            controller: Controller::new(),
            host: MidiHost::new(),
        }
    }

    /// Borrow the radio for a sequence of protocol operations. The caller
    /// serializes foreground and interrupt access to both objects.
    pub fn bind<'a, R: Radio>(&'a mut self, radio: &'a mut R) -> Session<'a, R> {
        Session {
            state: &mut self.host,
            controller: &mut self.controller,
            radio,
        }
    }
}

impl Default for Stack {
    fn default() -> Self {
        Self::new()
    }
}

/// Exclusive access to a [`Stack`] and its radio for the duration of a borrow.
///
/// Dropping the session releases both borrows and leaves the link running.
pub struct Session<'a, R: Radio> {
    state: &'a mut MidiHost,
    controller: &'a mut Controller,
    radio: &'a mut R,
}

// Protocol state contains link keys and must not be logged.
impl core::fmt::Debug for Stack {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Stack").finish_non_exhaustive()
    }
}

impl<R: Radio> core::fmt::Debug for Session<'_, R> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Session").finish_non_exhaustive()
    }
}

impl<R: Radio> Session<'_, R> {
    fn driver(&mut self) -> Bound<'_, R, MidiHost> {
        self.controller.bind(self.radio, self.state)
    }

    fn resume(&mut self) {
        match self.state.idle {
            Idle::Off => {}
            Idle::Advertise => self.driver().advertise(),
            Idle::Scan => self.driver().scan(),
        }
    }

    fn ble_app_state(&mut self) {
        let event = if self.controller.connected() {
            if self.ble_midi_ready() {
                LinkEvent::Ready
            } else {
                LinkEvent::Connected
            }
        } else if self.controller.initiating() {
            LinkEvent::Connecting
        } else {
            LinkEvent::Idle
        };
        self.radio.link(event);
    }

    // The stack retains just the central's last bond, in RAM. It does
    // not persist keys for the peripheral role or resolve private addresses.
    fn ble_app_central_keys(&mut self, keys: &security::Keys) {
        self.state.remembered = central::Peer {
            bonded: keys.has_ltk,
            authenticated: keys.authenticated,
            ediv: keys.ediv,
            rand: keys.rand,
            ltk: keys.ltk,
            ..self.state.central.peer
        };
    }

    /// Start scanning or advertising with a static random address.
    pub fn start(&mut self, addr: &[u8; 6], role: Role) {
        self.ble_init(addr, 1);
        self.state.idle = match role {
            Role::Central => Idle::Scan,
            Role::Peripheral => Idle::Advertise,
        };
        self.resume();
    }

    /// Stop advertising or scanning and close an established link locally.
    pub fn stop(&mut self) {
        self.state.idle = Idle::Off;
        self.driver().stop();
    }

    /// Cancel initiation or request disconnection from the peripheral.
    pub fn cancel(&mut self) {
        let initiating = self.controller.initiating();
        self.ble_central_cancel();
        if initiating {
            self.ble_app_state();
        }
    }

    /// Deliver a received advertising PDU and raw signal strength.
    pub fn advertisement(&mut self, pdu: &[u8], rssi: u16) {
        self.driver().advertisement(pdu, rssi);
    }

    /// Accept a valid CONNECT_IND while advertising.
    pub fn connection_request(&mut self, pdu: &[u8]) -> bool {
        self.driver().connection_request(pdu)
    }

    /// Notify the central that the radio has started the new link.
    pub fn central_connected(&mut self) {
        self.driver().central_connected();
    }

    /// Process a new data PDU with its two-byte header. Supply separate
    /// plaintext scratch space so it need not live on the interrupt stack.
    pub fn receive(&mut self, pdu: &[u8], plaintext: &mut [u8; 251]) {
        self.driver().receive(pdu, plaintext);
    }

    /// Write the next link PDU into `pdu` and return its bytes including
    /// the header, or `None` when no packet is ready.
    /// The radio retains the bytes for retransmission until acknowledged.
    pub fn transmit<'a>(&mut self, pdu: &'a mut [u8; 257]) -> Option<&'a [u8]> {
        self.driver().transmit(pdu)
    }

    /// Whether another PDU is waiting for transmission.
    #[must_use]
    pub fn tx_pending(&self) -> bool {
        self.controller.tx_pending()
    }

    /// Commit a transmission acknowledged by the peer.
    pub fn tx_acked(&mut self) {
        self.driver().tx_acked();
    }

    /// Finish a connection event. Set `received` for a valid reception.
    pub fn event_end(&mut self, counter: u16, received: bool) {
        self.driver().event_end(counter, received);
    }
}

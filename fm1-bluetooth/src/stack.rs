// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! BLE link, host, and application state for a single radio.

// Confine the remaining C2Rust lint exceptions to translated code.
#![allow(nonstandard_style, dead_code, unused_assignments, unused_variables)]
#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_lossless,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]
#![warn(clippy::unnecessary_cast)]

use crate::Radio;

mod att;
mod central;
mod crypto;
mod gatt;
mod host;
mod initiator;
mod link;
mod midi;
mod prim;
mod scan;
mod security;
#[cfg(test)]
mod simulation;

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

/// A single BLE link with its own protocol state, buffers, and volatile bond.
///
/// After initializing the radio, [bind it](Self::bind) and call
/// [`Session::start`]. Keep this state between events and bind the same
/// radio again to deliver each packet or connection event.
pub struct Stack {
    link: link::LinkState,
    initiator: initiator::InitiatorState,
    scan: scan::ScanQueue,
    host: host::HostState,
    central: central::CentralState,
    security: security::PairingState,
    att: att::AttState,
    gatt: gatt::GattClient,
    remembered: Option<central::ble_peer>,
}

impl Stack {
    /// Reserve an idle stack and its buffers without allocating.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            link: link::EMPTY,
            initiator: initiator::INITIAL,
            scan: scan::INITIAL,
            host: host::INITIAL,
            central: central::INITIAL,
            security: security::INITIAL,
            att: att::INITIAL,
            gatt: gatt::GattClient::new(),
            remembered: None,
        }
    }

    /// Borrow the radio for a sequence of protocol operations. The caller
    /// serializes foreground and interrupt access to both objects.
    pub fn bind<'a, R: Radio>(&'a mut self, radio: &'a mut R) -> Session<'a, R> {
        Session { state: self, radio }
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
    state: &'a mut Stack,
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
    fn pairing_allowed(&self) -> i32 {
        i32::from(self.radio.pairing_allowed())
    }

    fn ble_app_state(&mut self) {
        self.radio.link(
            self.state.connected(),
            self.ble_midi_ready() != 0,
            self.ble_ll_initiating() != 0,
        );
    }

    // The stack retains just the central's last bond, in RAM. It does
    // not persist keys for the peripheral role or resolve private addresses.
    fn ble_app_bond(&mut self, _rand: &[u8; 8], _ediv: u16, _ltk: &[u8; 16]) {}

    fn ble_app_peer_id(&mut self, _irk: &[u8; 16], _addr: &[u8; 6], _random: u8) {}

    fn ble_app_central_keys(&mut self, keys: &security::ble_keys) {
        self.state.remembered = Some(central::ble_peer {
            bonded: u8::from(keys.has & 1 != 0),
            sec: u8::from(keys.has & 4 != 0),
            ediv: keys.ediv,
            rand: keys.rand,
            ltk: keys.ltk,
            ..self.state.central.peer
        });
    }

    /// Start with a static random address. Scan as a central when
    /// `central` is true, otherwise advertise as a MIDI peripheral.
    pub fn start(&mut self, addr: &[u8; 6], central: bool) {
        self.ble_init(addr, 1);
        if central {
            self.ble_ll_scan(1);
        }
        self.ble_enable(1);
    }

    /// Stop advertising or scanning and close an established link locally.
    pub fn stop(&mut self) {
        self.ble_enable(0);
        if self.state.connected() {
            self.ll_close_by(link::BLE_ERR_LOCAL_HOST as u8, link::BDC_LOCAL as u8);
        }
    }

    /// Cancel initiation or request disconnection from the peripheral.
    pub fn cancel(&mut self) {
        let initiating = self.ble_ll_initiating();
        self.ble_central_cancel();
        if initiating != 0 {
            self.ble_app_state();
        }
    }

    /// Deliver a received advertising PDU and raw signal strength.
    pub fn advertisement(&mut self, pdu: &[u8], rssi: u16) {
        self.ble_ll_hw_adv_report(pdu, rssi);
    }

    /// Accept a valid CONNECT_IND while advertising.
    pub fn connection_request(&mut self, pdu: &[u8]) -> bool {
        self.ble_ll_hw_connect_ind(pdu) != 0
    }

    /// Notify the central that the radio has started the new link.
    pub fn central_connected(&mut self) {
        self.ble_ll_hw_master_start();
    }

    /// Process a new data PDU with its two-byte header. Supply separate
    /// plaintext scratch space so it need not live on the interrupt stack.
    pub fn receive(&mut self, pdu: &[u8], plaintext: &mut [u8; 251]) {
        self.ble_ll_hw_rx(pdu, plaintext);
    }

    /// Write the next link PDU including its header, returning its length.
    /// The radio retains the bytes for retransmission until acknowledged.
    pub fn transmit(&mut self, pdu: &mut [u8; 257]) -> u16 {
        self.ble_ll_hw_tx(pdu)
    }

    /// Whether another PDU is waiting for transmission.
    #[must_use]
    pub fn tx_pending(&self) -> bool {
        self.ble_ll_hw_tx_pending() != 0
    }

    /// Commit a transmission acknowledged by the peer.
    pub fn tx_acked(&mut self) {
        self.ble_ll_hw_tx_acked();
    }

    /// Finish a connection event. Set `received` for a valid reception.
    pub fn event_end(&mut self, counter: u16, received: bool) {
        self.ble_ll_hw_event_end(counter, u8::from(received));
    }
}

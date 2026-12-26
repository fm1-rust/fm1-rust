// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Synchronous radio callbacks for host-side HCI tests.

use super::{Action, State};
use crate::{Connection, ConnectionUpdate, EventPacket, LinkEvent, Received, Scan};
use bt_hci::param::Error as Status;
use core::cell::{Cell, RefCell};
use core::fmt;

/// A deterministic radio for testing a host off the board. Inject radio
/// callbacks through this handle while the host owns the HCI controller.
pub struct SimulatedRadio {
    pub(super) state: RefCell<State>,
    io: RefCell<Io>,
    taken: Cell<bool>,
    #[cfg(test)]
    pub(super) fail_scan_stop: Cell<bool>,
}

impl fmt::Debug for SimulatedRadio {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SimulatedRadio").finish_non_exhaustive()
    }
}

impl Default for SimulatedRadio {
    fn default() -> Self {
        Self::new()
    }
}

impl SimulatedRadio {
    /// Create an idle, unclaimed radio.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            state: RefCell::new(State::new()),
            io: RefCell::new(Io {
                advertising: None,
                request: None,
                now: 0,
                #[cfg(all(test, feature = "hci-pairing"))]
                aes_remaining: None,
            }),
            taken: Cell::new(false),
            #[cfg(test)]
            fail_scan_stop: Cell::new(false),
        }
    }

    pub(super) fn claim(&self) -> bool {
        !self.taken.replace(true)
    }

    pub(super) fn release(&self) {
        let old = self.state.replace(State::new());
        self.io.replace(Io {
            advertising: None,
            request: None,
            now: 0,
            #[cfg(all(test, feature = "hci-pairing"))]
            aes_remaining: None,
        });
        self.taken.set(false);
        drop(old);
    }

    fn with<T>(&self, f: impl FnOnce(&mut State, &mut Io) -> T) -> T {
        let (result, wake) = {
            let mut state = self.state.borrow_mut();
            let result = f(&mut state, &mut self.io.borrow_mut());
            (result, state.take_waker())
        };
        if let Some(waker) = wake {
            waker.wake();
        }
        result
    }

    pub(super) fn run(&self, action: Action) -> Result<(), Status> {
        let mut state = self.state.borrow_mut();
        #[cfg(test)]
        let fail = matches!(action, Action::Scan(None)) && self.fail_scan_stop.replace(false);
        let result = state.run(&mut *self.io.borrow_mut(), action);
        // As on the board, the handler can learn of a failure after the
        // command itself has returned success.
        #[cfg(test)]
        if fail {
            state.stop_failed = true;
        }
        result
    }

    #[cfg(test)]
    pub(super) fn fail_stop_in_irq(&self) {
        self.with(|state, _| state.stop_failed = true);
    }

    /// Whether the host has enabled scanning.
    #[must_use]
    pub fn scanning(&self) -> bool {
        self.state.borrow().scanning()
    }

    /// Include the link header and advertiser address in wire order.
    /// The signal strength is an uncalibrated WL82 reading.
    pub fn advertisement(&self, pdu: &[u8], rssi: u16) {
        self.with(|state, _| state.advertisement(pdu, rssi));
    }

    /// Whether the radio is sending connectable advertisements.
    #[must_use]
    pub fn advertising(&self) -> bool {
        self.io.borrow().advertising.is_some()
    }

    /// Current ADV_IND, including the link header. The total length is
    /// two header bytes plus the payload length in byte 1.
    #[must_use]
    pub fn advertising_data(&self) -> Option<[u8; 39]> {
        self.io.borrow().advertising.map(|(adv, _)| adv)
    }

    /// Current SCAN_RSP, with the same framing as [`Self::advertising_data`].
    #[must_use]
    pub fn scan_response_data(&self) -> Option<[u8; 39]> {
        self.io.borrow().advertising.map(|(_, response)| response)
    }

    /// Present CONNECT_IND to the advertiser. A valid request switches
    /// the radio to data channels pending the central's first packet.
    #[must_use]
    pub fn accept_connection(&self, pdu: &[u8]) -> bool {
        self.with(|state, io| state.accept_connection(io, pdu))
    }

    /// The CONNECT_IND waiting for the selected advertiser, if any.
    #[must_use]
    pub fn connection_request(&self) -> Option<[u8; 36]> {
        self.io.borrow().request
    }

    /// Report transmission of CONNECT_IND. The first successful radio
    /// event establishes the link. A late callback after cancel is ignored.
    pub fn central_connected(&self) {
        self.with(|state, io| {
            io.request = None;
            state.central_connected(io);
        });
    }

    /// Inject a received data-channel packet, including its link header.
    pub fn receive(&self, pdu: &[u8]) {
        self.with(|state, io| state.receive(io, pdu, &mut [0; 251]));
    }

    /// Whether the controller has any data or control packets to send.
    #[must_use]
    pub fn tx_pending(&self) -> bool {
        self.state.borrow().tx_pending()
    }

    /// Write the next packet into `pdu` and return its bytes including the
    /// link header, or `None` when the controller has nothing to send.
    /// Retain the bytes for retransmission until the peer acknowledges them.
    pub fn transmit<'a>(&self, pdu: &'a mut [u8; 257]) -> Option<&'a [u8]> {
        self.with(|state, io| state.transmit(io, pdu))
    }

    /// Acknowledge the oldest outstanding radio packet exactly once.
    pub fn tx_acked(&self) {
        self.with(|state, io| state.tx_acked(io));
    }

    /// Advance the wrapping radio clock and finish one connection event.
    /// Set `received` when the peer sent a valid packet, including an empty one.
    pub fn event_end(&self, counter: u16, received: bool, elapsed_us: u32) {
        self.with(|state, io| {
            io.now = io.now.wrapping_add(elapsed_us);
            state.event_end(io, counter, received);
        });
    }
}

#[cfg(all(test, feature = "hci-pairing"))]
impl SimulatedRadio {
    pub(super) fn fail_aes_after(&self, successful: usize) {
        self.io.borrow_mut().aes_remaining = Some(successful);
    }
}

struct Io {
    #[cfg(all(test, feature = "hci-pairing"))]
    aes_remaining: Option<usize>,
    advertising: Option<([u8; 39], [u8; 39])>,
    request: Option<[u8; 36]>,
    now: u32,
}

impl crate::Radio for Io {
    #[cfg(test)]
    fn with_aes<T>(
        &mut self,
        key: &[u8; 16],
        op: impl FnOnce(&mut dyn FnMut(&[u8; 16]) -> Option<[u8; 16]>) -> T,
    ) -> Option<T> {
        #[cfg(feature = "hci-pairing")]
        if let Some(left) = &mut self.aes_remaining {
            *left = left.checked_sub(1)?;
        }
        crate::stack::simulation::test_aes(key, op)
    }

    fn link(&mut self, _: LinkEvent) {}
    fn midi_in(&mut self, _: Received) {}
    fn midi_peek(&self) -> Option<(EventPacket, u32)> {
        None
    }
    fn midi_pop(&mut self) {}
    fn time_us(&self) -> u32 {
        self.now
    }
    fn rand(&self, out: &mut [u8]) {
        // Use a fixed valid access address for repeatable connection requests.
        let bytes = 0x5065_4a6b_u32.to_le_bytes();
        for chunk in out.chunks_mut(4) {
            chunk.copy_from_slice(&bytes[..chunk.len()]);
        }
    }

    // The test supplies connection events explicitly.
    fn adv_start(&mut self, adv: &[u8], response: &[u8], _: u16, _: u8) {
        let mut packets = ([0; 39], [0; 39]);
        packets.0[..adv.len()].copy_from_slice(adv);
        packets.1[..response.len()].copy_from_slice(response);
        self.advertising = Some(packets);
    }
    fn adv_stop(&mut self) {
        self.advertising = None;
    }
    fn scan_start(&mut self, _: Scan) {}
    fn scan_stop(&mut self) {}
    fn init_start(&mut self, _: u16, _: u16, request: &[u8; 36], _: &Connection) {
        self.request = Some(*request);
    }
    fn init_stop(&mut self) {
        self.request = None;
    }
    fn conn_start(&mut self, _: &Connection) {
        self.advertising = None;
    }
    fn conn_stop(&mut self) {}
    fn conn_update(&mut self, _: &ConnectionUpdate) {}
    fn chmap_update(&mut self, _: &[u8; 5], _: u16) {}
}

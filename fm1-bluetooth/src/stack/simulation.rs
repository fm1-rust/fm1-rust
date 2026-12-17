//! Synchronous peer at the link layer boundary, following the fake baseband
//! in fm1-base's tests/bt/ble_central_test.c and ble_stack_test.c.
//!
//! Each peer runs the real protocols with its own radio, clock, and queues.
//! Two peers can exchange packets in a test without sharing any state.

use super::{Session, Stack};
use crate::{Connection, ConnectionUpdate};
use alloc::vec::Vec;

#[derive(Debug, PartialEq)]
pub(super) enum Event {
    Link(u32, u32, u32),
    Midi([u8; 4], u16, u16),
}

pub(crate) struct Radio {
    events: Vec<Event>,
    request: Option<[u8; 36]>,
    outgoing: Option<(u32, u32)>,
    pairing: bool,
    time_us: u32,
}

impl Radio {
    pub(crate) fn new() -> Self {
        Self {
            events: Vec::new(),
            request: None,
            outgoing: None,
            pairing: false,
            time_us: 1_000_000,
        }
    }
}

pub(crate) struct Peer {
    pub(super) state: Stack,
    radio: Radio,
    plaintext: [u8; 251],
}

impl Peer {
    pub(super) const ADDR: [u8; 6] = [0xcd, 0xab, 3, 4, 5, 0xc0];
    pub(super) const REMOTE: [u8; 6] = [0x37, 0x37, 0x4b, 0x65, 0x79, 0xc4];

    pub(crate) fn new() -> Self {
        Self {
            state: Stack::new(),
            radio: Radio::new(),
            plaintext: [0; 251],
        }
    }

    pub(crate) fn stack(&mut self) -> Session<'_, Radio> {
        self.state.bind(&mut self.radio)
    }

    pub(crate) fn rx(&mut self, packet: &[u8]) {
        self.state
            .bind(&mut self.radio)
            .receive(packet, &mut self.plaintext);
    }

    pub(crate) fn enable_pairing(&mut self) {
        self.radio.pairing = true;
    }

    #[cfg(feature = "hci-pairing")]
    pub(crate) fn request_during_encryption(&mut self) {
        // Queue behind LL_START_ENC_RSP, but ahead of the responder's
        // key distribution. The link layer encrypts both L2CAP requests.
        let link = &mut self.state.controller.link;
        assert!(link.tx_paused);
        assert!(link.send(4, &[2, 185, 0]));
        assert!(link.send(5, &[0x12, 0x45, 8, 0, 9, 0, 12, 0, 0, 0, 200, 0]));
    }

    /// CONNECT_IND queued by the central for the selected advertiser.
    pub(super) fn connection_request(&self) -> Option<&[u8; 36]> {
        self.radio.request.as_ref()
    }

    /// Run just the central's host procedures, without scheduling radio
    /// control traffic or simulating every intervening connection event.
    pub(super) fn central_event(&mut self, elapsed_us: u32) {
        let clock = &mut self.radio.time_us;
        *clock = clock.wrapping_add(elapsed_us);
        self.stack().ble_central_event();
    }

    pub(crate) fn tx(&mut self) -> Vec<u8> {
        // Two link header octets plus at most 255 payload and MIC octets.
        let mut packet = [0; 257];
        let n = self.stack().transmit(&mut packet);
        if n != 0 {
            self.stack().tx_acked();
        }
        packet[..usize::from(n)].to_vec()
    }

    pub(super) fn events(&mut self) -> Vec<Event> {
        core::mem::take(&mut self.radio.events)
    }

    pub(crate) fn send(&mut self, message: [u8; 4], timestamp_ms: u32) {
        let slot = &mut self.radio.outgoing;
        assert!(slot.is_none());
        *slot = Some((u32::from_le_bytes(message), timestamp_ms));
    }
}

impl crate::Radio for Radio {
    fn link(&mut self, connected: bool, subscribed: bool, initiating: bool) {
        self.events.push(Event::Link(
            connected.into(),
            subscribed.into(),
            initiating.into(),
        ));
    }

    fn midi_in(&mut self, packet: u32, time_ms: u16, last_ms: u16) {
        self.events
            .push(Event::Midi(packet.to_le_bytes(), time_ms, last_ms));
    }

    fn midi_peek(&self) -> Option<(u32, u32)> {
        self.outgoing
    }

    fn midi_pop(&mut self) {
        assert!(self.outgoing.take().is_some());
    }

    fn pairing_allowed(&self) -> bool {
        self.pairing
    }

    fn time_us(&self) -> u32 {
        self.time_us
    }

    fn rand(&self, out: &mut [u8]) {
        // Use a fixed valid access address for repeatable connection requests.
        let bytes = 0x5065_4a6b_u32.to_le_bytes();
        for chunk in out.chunks_mut(4) {
            chunk.copy_from_slice(&bytes[..chunk.len()]);
        }
    }

    // The test supplies connection events explicitly.
    fn adv_start(&mut self, _: &[u8; 39], _: u8, _: &[u8; 39], _: u8, _: u16, _: u8) {}
    fn adv_stop(&mut self) {}
    fn scan_start(&mut self, _: u16, _: u16, _: u8, _: u8, _: &[u8; 6]) {}
    fn scan_stop(&mut self) {}
    fn init_start(&mut self, _: u16, _: u16, request: &[u8; 36], _: &Connection) {
        self.request = Some(*request);
    }
    fn init_stop(&mut self) {
        self.request = None;
    }
    fn conn_start(&mut self, _: &Connection) {}
    fn conn_stop(&mut self) {}
    fn conn_update(&mut self, _: &ConnectionUpdate) {}
    fn chmap_update(&mut self, _: &[u8; 5], _: u16) {}
}

// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! GATT client for discovering the remote MIDI characteristic and subscribing.
//!
//! The client has one outstanding ATT request. It keeps the encoded request
//! until the peer answers, so pairing or a full transmit queue can delay a
//! send without restarting discovery. The parser borrows only the response
//! and the client. It releases both before calling back into the stack.

use super::CentralFailure as Failure;
use super::att::MAX_MTU;
use super::host::L2CAP_CID_ATT;
use crate::midi::{MIDI_IO, MIDI_SERVICE};

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Idle,
    Mtu,
    Service,
    Groups,
    Characteristics,
    Descriptors,
    Subscribe,
    Ready,
    Failed,
}

enum Action {
    Send,
    Authenticate(u8),
    Fail(Failure, u8),
    Ready,
    Wait,
}

// Only one ATT request can be outstanding. A request held for security
// or queue space has no response deadline. Every clock tick, including
// zero immediately after wraparound, is a valid send time.
#[derive(Clone, Copy)]
enum Pending {
    Queue,
    Response(u32),
    Security,
    Retry(u32),
}

const RETRY_US: u32 = 700_000;
const RESPONSE_TIMEOUT_US: u32 = 30_000_000;

const NOT_FOUND: u8 = 0x0a;
const NOT_SUPPORTED: u8 = 0x06;
const ENCRYPTION: u8 = 0x0f;
const KEY_SIZE: u8 = 0x0c;
pub(super) const AUTHENTICATION: u8 = 0x05;

pub(super) struct GattClient {
    state: State,
    pending: Pending,
    retries_left: u8,
    // The largest request searches the entire handle range by 128-bit UUID.
    request: [u8; 23],
    len: usize,
    service_end: u16,
    // The last characteristic on the previous page, including non-MIDI
    // characteristics. Only `value` identifies the selected MIDI endpoint.
    last_value: u16,
    value: u16,
    descriptor_end: u16,
}

// Handle zero is reserved, and the final handle of a page may be 0xffff.
// Stop at the search boundary instead of wrapping the next request to zero.
fn next_handle(last: u16, end: u16) -> Option<u16> {
    if last == 0 {
        return None;
    }
    last.checked_add(1).filter(|&next| next <= end)
}

impl GattClient {
    pub(super) const fn new() -> Self {
        Self {
            state: State::Idle,
            pending: Pending::Queue,
            retries_left: 0,
            request: [0; 23],
            len: 0,
            service_end: 0,
            last_value: 0,
            value: 0,
            descriptor_end: 0,
        }
    }

    fn discovering(&self) -> bool {
        !matches!(self.state, State::Idle | State::Ready | State::Failed)
    }

    // ATT handles are little-endian. Range requests share a five-byte prefix
    // and may append a 16-bit attribute type (Core, Vol 3, Part F, 3.4).
    fn range(&mut self, opcode: u8, first: u16, last: u16, kind: Option<u16>) {
        self.request[0] = opcode;
        self.request[1..3].copy_from_slice(&first.to_le_bytes());
        self.request[3..5].copy_from_slice(&last.to_le_bytes());
        self.len = if let Some(uuid) = kind {
            self.request[5..7].copy_from_slice(&uuid.to_le_bytes());
            7
        } else {
            5
        };
    }

    fn characteristics(&mut self, first: u16) -> Action {
        self.state = State::Characteristics;
        self.range(0x08, first, self.service_end, Some(0x2803));
        Action::Send
    }

    fn service(&mut self, first: u16, last: u16) -> Action {
        self.service_end = last;
        self.last_value = 0;
        self.value = 0;
        self.characteristics(first)
    }

    fn descriptors_after(&mut self, last: u16) -> Action {
        let Some(first) = next_handle(last, self.descriptor_end) else {
            return Action::Fail(Failure::NoMidi, 0);
        };
        self.state = State::Descriptors;
        self.range(0x04, first, self.descriptor_end, None);
        Action::Send
    }

    // Validate the entire page before a matching UUID can trigger a write.
    // The next Read By Type starts after the last declaration. Its value
    // can be farther ahead. Carry that bound across pages, even when the
    // UUID width changes, so another declaration cannot overlap the value.
    fn valid_page(&self, width: usize, records: &[u8]) -> bool {
        let first = u16::from_le_bytes([self.request[1], self.request[2]]);
        let last = u16::from_le_bytes([self.request[3], self.request[4]]);
        let mut previous = if self.state == State::Characteristics {
            self.last_value
        } else {
            0
        };
        !records.is_empty()
            && records.len().is_multiple_of(width)
            && records.chunks_exact(width).all(|record| {
                let handle = u16::from_le_bytes([record[0], record[1]]);
                let end = match self.state {
                    State::Service | State::Groups => u16::from_le_bytes([record[2], record[3]]),
                    State::Characteristics => {
                        let value = u16::from_le_bytes([record[3], record[4]]);
                        if value <= handle {
                            return false;
                        }
                        value
                    }
                    State::Descriptors => handle,
                    _ => return false,
                };
                let valid = handle >= first && handle > previous && handle <= end && end <= last;
                previous = end;
                valid
            })
    }

    // A characteristic declaration contains its own handle, the properties,
    // the value handle, and a UUID. Only a notifiable MIDI I/O value is usable.
    fn characteristic_response(&mut self, width: u8, records: &[u8]) -> Action {
        if !matches!(width, 7 | 21) || !self.valid_page(usize::from(width), records) {
            return Action::Fail(Failure::Gatt, 0);
        }
        let mut last = 0;
        for record in records.chunks_exact(usize::from(width)) {
            last = u16::from_le_bytes([record[0], record[1]]);

            // The next declaration bounds the descriptor search. A later
            // characteristic may have its own notification descriptor.
            if self.value != 0 && last > self.value {
                self.descriptor_end = last.saturating_sub(1);
                return self.descriptors_after(self.value);
            }
            self.last_value = u16::from_le_bytes([record[3], record[4]]);
            if self.value == 0 && record[2] & 0x10 != 0 && record[5..] == MIDI_IO {
                self.value = self.last_value;
            }
        }

        if let Some(first) = next_handle(last, self.service_end) {
            return self.characteristics(first);
        }
        if self.value == 0 {
            return Action::Fail(Failure::NoMidi, 0);
        }
        self.descriptor_end = self.service_end;
        self.descriptors_after(self.value)
    }

    fn descriptor_response(&mut self, format: u8, records: &[u8]) -> Action {
        // Find Information returns a handle followed by either a 16-bit or
        // 128-bit UUID. Only the short UUID 0x2902 identifies the CCCD.
        let width = match format {
            1 => 4,
            2 => 18,
            _ => return Action::Fail(Failure::Gatt, 0),
        };
        if !self.valid_page(width, records) {
            return Action::Fail(Failure::Gatt, 0);
        }
        let mut last = 0;
        for record in records.chunks_exact(width) {
            last = u16::from_le_bytes([record[0], record[1]]);
            if record[2..] == [0x02, 0x29] {
                self.state = State::Subscribe;
                self.request[..5].copy_from_slice(&[0x12, record[0], record[1], 1, 0]);
                self.len = 5;
                return Action::Send;
            }
        }
        self.descriptors_after(last)
    }

    fn group_response(&mut self, width: u8, records: &[u8]) -> Action {
        // Read By Group Type prefixes each service UUID with its start and
        // end handles. Resume after the last group if this page has no match.
        if !matches!(width, 6 | 20) || !self.valid_page(usize::from(width), records) {
            return Action::Fail(Failure::Gatt, 0);
        }
        let mut last = 0;
        for record in records.chunks_exact(usize::from(width)) {
            last = u16::from_le_bytes([record[2], record[3]]);
            if record[4..] == MIDI_SERVICE {
                return self.service(u16::from_le_bytes([record[0], record[1]]), last);
            }
        }
        let Some(first) = next_handle(last, u16::MAX) else {
            return Action::Fail(Failure::NoMidi, 0);
        };
        self.range(0x10, first, u16::MAX, Some(0x2800));
        Action::Send
    }

    fn error(&mut self, code: u8) -> Action {
        match (self.state, code) {
            (_, AUTHENTICATION | ENCRYPTION | KEY_SIZE) => Action::Authenticate(code),
            // Fall back to enumerating primary services when the peer
            // cannot look up a service directly by UUID.
            (State::Service, NOT_SUPPORTED) => {
                self.state = State::Groups;
                self.range(0x10, 1, u16::MAX, Some(0x2800));
                Action::Send
            }
            (State::Characteristics, NOT_FOUND) if self.value != 0 => {
                self.descriptor_end = self.service_end;
                self.descriptors_after(self.value)
            }
            (
                State::Service | State::Groups | State::Characteristics | State::Descriptors,
                NOT_FOUND,
            ) => Action::Fail(Failure::NoMidi, code),
            _ => Action::Fail(Failure::Gatt, code),
        }
    }

    fn response(&mut self, opcode: u8, body: &[u8]) -> Action {
        if !self.discovering() || !matches!(self.pending, Pending::Response(_)) {
            return Action::Wait;
        }

        // Only a response to this request may clear its timeout. An Error
        // Response identifies the request in its first operand.
        if opcode == 0x01 {
            if let [request, _, _, code] = body
                && *request == self.request[0]
            {
                return self.error(*code);
            }
            return Action::Wait;
        }
        if opcode != self.request[0].wrapping_add(1) {
            return Action::Wait;
        }
        match (self.state, body) {
            (State::Mtu, _) => {
                self.state = State::Service;
                self.range(0x06, 1, u16::MAX, Some(0x2800));
                self.request[7..].copy_from_slice(&MIDI_SERVICE);
                self.len = self.request.len();
                Action::Send
            }
            (State::Service, &[a, b, c, d, ..]) if self.valid_page(4, body) => {
                self.service(u16::from_le_bytes([a, b]), u16::from_le_bytes([c, d]))
            }
            (State::Service, _) => Action::Fail(Failure::Gatt, 0),
            (State::Groups, [width, records @ ..]) => self.group_response(*width, records),
            (State::Characteristics, [width, records @ ..]) => {
                self.characteristic_response(*width, records)
            }
            (State::Descriptors, [format, records @ ..]) => {
                self.descriptor_response(*format, records)
            }
            (State::Subscribe, _) => {
                self.state = State::Ready;
                Action::Ready
            }
            _ => Action::Wait,
        }
    }
}

impl<R: crate::Radio> super::Session<'_, R> {
    fn gatt_send(&mut self) {
        let client = &mut self.state.gatt;
        client.pending = if self
            .controller
            .link
            .send(L2CAP_CID_ATT, &client.request[..client.len])
        {
            Pending::Response(self.radio.time_us())
        } else {
            Pending::Queue
        };
    }

    fn gatt_fail(&mut self, why: Failure, code: u8) {
        self.state.gatt.state = State::Failed;
        self.central_fail(why, code);
    }

    pub(super) fn ble_gattc_reset(&mut self) {
        self.state.gatt = GattClient::new();
    }

    pub(super) fn ble_gattc_start(&mut self) {
        let mut client = GattClient::new();
        client.state = State::Mtu;
        client.retries_left = 5;
        let [lo, hi] = MAX_MTU.to_le_bytes();
        client.request[..3].copy_from_slice(&[0x02, lo, hi]);
        client.len = 3;
        self.state.gatt = client;
        self.gatt_send();
    }

    pub(super) fn ble_gattc_retry(&mut self) {
        if matches!(self.state.gatt.pending, Pending::Security) {
            self.gatt_send();
        }
    }

    pub(super) fn ble_gattc_midi(&self) -> Option<u16> {
        (self.state.gatt.state == State::Ready).then_some(self.state.gatt.value)
    }

    pub(super) fn ble_gattc_rx(&mut self, pdu: &[u8]) -> bool {
        let Some((&opcode, body)) = pdu.split_first() else {
            return false;
        };

        if matches!(opcode, 0x1b | 0x1d) {
            // Confirm indications even for characteristics unrelated to MIDI.
            if opcode == 0x1d {
                self.controller.link.send(L2CAP_CID_ATT, &[0x1e]);
            }
            if let [a, b, value @ ..] = body
                && self.ble_gattc_midi() == Some(u16::from_le_bytes([*a, *b]))
            {
                self.ble_att_midi_packet(value);
            }
            return true;
        }

        // Leave requests and commands for our own ATT server.
        if opcode & 1 == 0 || opcode > 0x19 {
            return false;
        }

        match self.state.gatt.response(opcode, body) {
            Action::Send => {
                if let &[0x03, a, b] = pdu {
                    self.ble_att_set_mtu(u16::from_le_bytes([a, b]));
                }
                self.gatt_send();
            }
            Action::Ready => self.ble_central_gattc_ready(),
            Action::Fail(why, code) => self.gatt_fail(why, code),
            Action::Authenticate(code) => {
                if self.secure(code) {
                    self.state.gatt.pending = Pending::Security;
                } else if code == ENCRYPTION
                    && self.controller.encrypted()
                    && let Some(remaining) = self.state.gatt.retries_left.checked_sub(1)
                {
                    // An encrypted link may become visible at the peer later.
                    self.state.gatt.retries_left = remaining;
                    self.state.gatt.pending = Pending::Retry(self.radio.time_us());
                } else {
                    self.gatt_fail(Failure::Auth, code);
                }
            }
            Action::Wait => {}
        }
        true
    }

    pub(super) fn ble_gattc_event(&mut self, now: u32) {
        if !self.state.gatt.discovering() {
            return;
        }
        // The radio's 32-bit microsecond timer can roll over while waiting.
        match self.state.gatt.pending {
            Pending::Queue => self.gatt_send(),
            Pending::Retry(since) if now.wrapping_sub(since) >= RETRY_US => self.gatt_send(),
            Pending::Response(sent) if now.wrapping_sub(sent) > RESPONSE_TIMEOUT_US => {
                self.gatt_fail(Failure::Gatt, 0xff);
            }
            _ => (),
        }
    }
}

#[cfg(test)]
mod tests {
    //! Adapted from the central and malformed response cases in [fm1-base].
    //!
    //! [fm1-base]: https://github.com/charlesvestal/fm1-base/blob/a62027dd80f663e1bec8e22662c8343872d76cb8/tests/bt/ble_central_test.c

    mod trouble;

    use super::Failure;
    use crate::stack::simulation::{Event, Peer};

    // L2CAP on the ATT and SMP fixed channels, respectively.
    const EXCHANGE_MTU: [u8; 9] = [2, 7, 3, 0, 4, 0, 0x02, 247, 0];
    const PAIR_REQUEST: [u8; 13] = [2, 11, 7, 0, 6, 0, 1, 0, 0, 5, 16, 3, 3];
    const ENCRYPTION_SUPPORTED: [u8; 11] = [3, 9, 9, 0x21, 0, 0, 0, 0, 0, 0, 0];

    fn start(pairing: crate::Pairing) -> Peer {
        let mut peer = Peer::new();
        peer.set_pairing(pairing);
        peer.stack().start(&Peer::ADDR, crate::Role::Central);
        assert!(peer.stack().connect(Peer::TARGET));
        peer.stack().central_connected();
        assert_eq!(
            peer.events(),
            [
                Event::Link(crate::LinkEvent::Connecting),
                Event::Link(crate::LinkEvent::Connected)
            ]
        );
        peer
    }

    fn connect() -> Peer {
        let mut peer = start(crate::Pairing::Disabled);
        assert_eq!(peer.tx(), EXCHANGE_MTU);
        peer
    }

    #[test]
    fn only_proactive_pairing_can_delay_discovery() {
        for policy in [crate::Pairing::OnRequest, crate::Pairing::Disabled] {
            let mut peer = start(policy);
            assert_eq!(peer.tx(), EXCHANGE_MTU);
            peer.rx(&ENCRYPTION_SUPPORTED);
            peer.central_event(1);
            assert!(peer.tx().is_empty());
        }
    }

    #[test]
    fn pair_once_before_discovery_and_keep_the_rejection_code() {
        let mut peer = start(crate::Pairing::Proactive);
        assert!(peer.tx().is_empty());
        peer.rx(&ENCRYPTION_SUPPORTED);
        peer.central_event(1);
        assert_eq!(peer.tx(), PAIR_REQUEST);
        // A concurrent SMP Security Request must not start a second exchange.
        peer.rx(&[2, 6, 2, 0, 6, 0, 0x0b, 1]);
        peer.central_event(2_000_000);
        assert!(peer.tx().is_empty());

        // Pairing Not Supported must end the attempt without sending ATT.
        peer.rx(&[2, 6, 2, 0, 6, 0, 5, 5]);
        peer.central_event(1);
        assert_eq!(peer.tx(), [3, 2, 2, 0x13]);
        assert_eq!(peer.state.failure(), Some((Failure::Pairing, 5)));
    }

    #[test]
    fn early_security_request_takes_precedence_over_feature_timeout() {
        let mut peer = start(crate::Pairing::Proactive);
        peer.rx(&[2, 6, 2, 0, 6, 0, 0x0b, 1]);
        assert_eq!(peer.tx(), PAIR_REQUEST);
        peer.central_event(2_000_000);
        assert!(peer.tx().is_empty());
        peer.rx(&ENCRYPTION_SUPPORTED);
        peer.central_event(28_000_001);
        assert_eq!(peer.state.failure(), Some((Failure::Pairing, 0xff)));
        peer.central_event(1);
        assert_eq!(peer.tx(), [3, 2, 2, 0x13]);
    }

    #[test]
    fn unsupported_or_missing_features_allow_open_discovery_once() {
        for mask in [Some(0x20), None] {
            let mut peer = start(crate::Pairing::Proactive);
            if let Some(features) = mask {
                peer.rx(&[3, 9, 9, features, 0, 0, 0, 0, 0, 0, 0]);
            } else {
                peer.central_event(1_999_999);
                assert!(peer.tx().is_empty());
            }
            peer.central_event(1);
            assert_eq!(peer.tx(), EXCHANGE_MTU);
            peer.central_event(1);
            assert!(peer.tx().is_empty());
        }
    }

    #[test]
    fn encryption_support_is_independent_of_link_encryption() {
        for (features, supported) in [(0x00, false), (0x20, false), (0x21, true)] {
            let mut peer = connect();
            assert_eq!(peer.state.encryption().supported, None);
            // LL_FEATURE_RSP, including all eight feature octets.
            peer.rx(&[3, 9, 9, features, 0, 0, 0, 0, 0, 0, 0]);
            assert_eq!(peer.state.encryption().supported, Some(supported));
            assert!(!peer.state.encryption().active);

            // LL_TERMINATE_IND takes effect at the end of the event.
            peer.rx(&[3, 2, 2, 0x13]);
            peer.stack().event_end(0, true);
            assert_eq!(peer.state.encryption().supported, None);
        }
    }

    #[test]
    fn missing_feature_octets_do_not_mean_no_encryption_support() {
        let mut peer = connect();
        // A short LL_FEATURE_RSP and an LL_UNKNOWN_RSP to a peripheral
        // feature request supply no usable feature mask.
        peer.rx(&[3, 2, 9, 1]);
        assert_eq!(peer.state.encryption().supported, None);
        peer.rx(&[3, 2, 7, 14]);
        assert_eq!(peer.state.encryption().supported, None);

        // A later LL_PERIPHERAL_FEATURE_REQ supplies the peer's mask.
        peer.rx(&[3, 9, 14, 1, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(peer.state.encryption().supported, Some(true));
    }

    fn exchange_mtu(peer: &mut Peer) {
        // Negotiate an MTU of 185. The central must search the full handle
        // range for the primary service with the BLE-MIDI UUID.
        peer.rx(&[2, 7, 3, 0, 4, 0, 0x03, 185, 0]);
        assert_eq!(
            peer.tx(),
            [
                2, 27, 23, 0, 4, 0, 6, 1, 0, 0xff, 0xff, 0, 0x28, 0, 0xc7, 0xc4, 0x4e, 0xe3, 0x6c,
                0x51, 0xa7, 0x33, 0x4b, 0xe8, 0xed, 0x5a, 0x0e, 0xb8, 3,
            ]
        );
    }

    #[test]
    fn interleaved_peers_keep_independent_discovery_state() {
        let mut active = connect();
        exchange_mtu(&mut active);

        // Let a second central time out during MTU exchange while the first
        // is waiting for the MIDI service. Only the second clock advances.
        let mut stalled = connect();
        stalled.central_event(30_000_001);
        assert_eq!(stalled.state.failure(), Some((Failure::Gatt, 0xff)));

        active.central_event(1);
        assert_eq!(active.state.failure(), None);
        active.rx(&[2, 9, 5, 0, 4, 0, 7, 7, 0, 11, 0]);
        assert_eq!(active.tx(), [2, 11, 7, 0, 4, 0, 8, 7, 0, 11, 0, 3, 0x28]);
    }

    #[test]
    fn paged_discovery_limits_descriptors_to_the_midi_characteristic() {
        use super::{Action, GattClient, MIDI_IO, MIDI_SERVICE, NOT_SUPPORTED, Pending, State};

        let mut client = GattClient::new();
        client.state = State::Service;
        client.pending = Pending::Response(1);
        assert!(matches!(client.error(NOT_SUPPORTED), Action::Send));
        assert_eq!(
            &client.request[..client.len],
            &[0x10, 1, 0, 0xff, 0xff, 0, 0x28]
        );

        // A page of short UUIDs ends at handle 6. The next page uses
        // 128-bit UUIDs and contains the MIDI service at handles 7 to 20.
        assert!(matches!(
            client.response(0x11, &[6, 1, 0, 6, 0, 0, 0x18]),
            Action::Send
        ));
        assert_eq!(
            &client.request[..client.len],
            &[0x10, 7, 0, 0xff, 0xff, 0, 0x28]
        );
        let mut service = [0; 21];
        service[..5].copy_from_slice(&[20, 7, 0, 20, 0]);
        service[5..].copy_from_slice(&MIDI_SERVICE);
        assert!(matches!(client.response(0x11, &service), Action::Send));

        // The next declaration starts at handle 12. Only handles 10 and
        // 11 can describe the MIDI value at 9, even though the service
        // continues through 20.
        let mut characteristic = [0; 22];
        characteristic[..6].copy_from_slice(&[21, 8, 0, 0x10, 9, 0]);
        characteristic[6..].copy_from_slice(&MIDI_IO);
        assert!(matches!(
            client.response(0x09, &characteristic),
            Action::Send
        ));
        assert!(matches!(
            client.response(0x09, &[7, 12, 0, 0x02, 13, 0, 0, 0x2a]),
            Action::Send
        ));
        assert_eq!(&client.request[..client.len], &[0x04, 10, 0, 11, 0]);
    }

    #[test]
    fn descriptor_search_can_finish_at_the_last_handle_without_wrapping() {
        use super::{Action, GattClient};

        // A MIDI value at 0xfffe leaves exactly one possible CCCD handle.
        let mut client = GattClient::new();
        client.descriptor_end = u16::MAX;
        assert!(matches!(client.descriptors_after(0xfffe), Action::Send));
        assert_eq!(&client.request[..client.len], &[4, 0xff, 0xff, 0xff, 0xff]);
        assert!(matches!(
            client.descriptor_response(1, &[0xff, 0xff, 1, 0x29]),
            Action::Fail(Failure::NoMidi, 0)
        ));

        // A matching descriptor at the same handle is still usable.
        assert!(matches!(
            client.descriptor_response(1, &[0xff, 0xff, 2, 0x29]),
            Action::Send
        ));
        assert_eq!(&client.request[..client.len], &[0x12, 0xff, 0xff, 1, 0]);
    }

    #[test]
    fn mtu_request_sent_at_clock_rollover_still_times_out() {
        use crate::Radio;

        let mut peer = Peer::new();
        let now = peer.stack().radio.time_us();
        peer.central_event(0u32.wrapping_sub(now));
        peer.stack().start(&Peer::ADDR, crate::Role::Central);
        assert!(peer.stack().connect(Peer::TARGET));
        peer.stack().central_connected();
        assert_eq!(peer.tx(), EXCHANGE_MTU);
        peer.central_event(30_000_000);
        assert_eq!(peer.state.failure(), None);
        peer.central_event(1);
        assert_eq!(peer.state.failure(), Some((Failure::Gatt, 0xff)));
    }

    // Service range 7..=11, declaration 8, MIDI value 9.
    const DECLARATION: [u8; 29] = [
        2, 27, 23, 0, 4, 0, 9, 21, 8, 0, 0x14, 9, 0, 0xf3, 0x6b, 0x10, 0x9d, 0x66, 0xf2, 0xa9,
        0xa1, 0x12, 0x41, 0x68, 0x38, 0xdb, 0xe5, 0x72, 0x77,
    ];

    fn after_first_declaration() -> Peer {
        let mut peer = connect();
        exchange_mtu(&mut peer);
        peer.rx(&[2, 9, 5, 0, 4, 0, 7, 7, 0, 11, 0]);
        assert_eq!(peer.tx(), [2, 11, 7, 0, 4, 0, 8, 7, 0, 11, 0, 3, 0x28]);
        peer.rx(&DECLARATION);
        assert_eq!(peer.tx(), [2, 11, 7, 0, 4, 0, 8, 9, 0, 11, 0, 3, 0x28]);
        peer
    }

    #[test]
    fn repeated_characteristic_page_cannot_renew_the_deadline() {
        let mut peer = after_first_declaration();
        peer.central_event(29_000_000);
        peer.rx(&DECLARATION);
        peer.central_event(1_000_001);
        assert!(peer.state.failure().is_some());
    }

    #[test]
    fn out_of_range_descriptor_never_becomes_a_write_target() {
        let mut peer = after_first_declaration();
        peer.rx(&[2, 9, 5, 0, 4, 0, 1, 8, 9, 0, 0x0a]);
        assert_eq!(peer.tx(), [2, 9, 5, 0, 4, 0, 4, 10, 0, 11, 0]);
        // Peer claims a CCCD at 99, outside our request for 10..=11.
        peer.rx(&[2, 10, 6, 0, 4, 0, 5, 1, 99, 0, 2, 0x29]);
        assert_eq!(peer.state.failure(), Some((Failure::Gatt, 0)));
        assert_ne!(peer.tx(), [2, 9, 5, 0, 4, 0, 0x12, 99, 0, 1, 0]);
    }

    #[test]
    fn handoff_probe_cross_page_characteristics_do_not_alias() {
        let mut peer = connect();
        exchange_mtu(&mut peer);
        // Service 7..=15. The first page uses a 16-bit UUID. Its
        // declaration at 8 names 11 as the characteristic value.
        peer.rx(&[2, 9, 5, 0, 4, 0, 7, 7, 0, 15, 0]);
        assert_eq!(peer.tx(), [2, 11, 7, 0, 4, 0, 8, 7, 0, 15, 0, 3, 0x28]);
        peer.rx(&[2, 13, 9, 0, 4, 0, 9, 7, 8, 0, 2, 11, 0, 0, 0x2a]);
        // A second page can switch to 128-bit UUIDs. It cannot put
        // a MIDI declaration at 9 and its value at 10 inside that span.
        let request = peer.tx();
        assert_eq!(request[6], 8);
        let mut page = DECLARATION;
        page[8] = 9;
        page[11] = 10;
        peer.rx(&page);
        // Fail at the overlapping declaration, before a CCCD search
        // can start on the first characteristic's value at handle 11.
        assert_eq!(peer.state.failure(), Some((Failure::Gatt, 0)));
        assert_ne!(peer.tx(), [2, 9, 5, 0, 4, 0, 0x12, 11, 0, 1, 0]);
    }

    #[test]
    fn next_page_must_start_strictly_after_the_last_non_midi_value() {
        use super::{Action, GattClient};

        let mut client = GattClient::new();
        assert!(matches!(client.service(7, 15), Action::Send));
        let first = [8, 0, 2, 9, 0, 0, 0x2a, 10, 0, 2, 11, 0, 1, 0x2a];
        assert!(matches!(
            client.characteristic_response(7, &first),
            Action::Send
        ));
        let mut midi = DECLARATION;
        midi[8] = 11;
        midi[11] = 13;
        assert!(matches!(
            client.characteristic_response(21, &midi[8..]),
            Action::Fail(Failure::Gatt, 0)
        ));
        assert_eq!(client.value, 0);
        midi[8] = 12;
        assert!(matches!(
            client.characteristic_response(21, &midi[8..]),
            Action::Send
        ));
        assert_eq!(client.value, 13);
    }

    #[test]
    fn malformed_suffix_cannot_turn_a_valid_prefix_into_a_write() {
        use super::{Action, GattClient};
        let mut client = GattClient::new();
        client.descriptor_end = 11;
        assert!(matches!(client.descriptors_after(9), Action::Send));
        for page in [
            &[10, 0, 2, 0x29, 11][..],
            &[10, 0, 2, 0x29, 10, 0, 1, 0x29],
            &[11, 0, 2, 0x29, 10, 0, 1, 0x29],
        ] {
            assert!(matches!(
                client.descriptor_response(1, page),
                Action::Fail(Failure::Gatt, 0)
            ));
            assert_eq!(&client.request[..client.len], &[4, 10, 0, 11, 0]);
        }
    }

    #[test]
    fn central_receives_note_after_subscription() {
        let mut peer = after_first_declaration();

        // No more characteristics. Find the descriptor at 10 and check the
        // write that enables notifications. Only its response makes us ready.
        peer.rx(&[2, 9, 5, 0, 4, 0, 1, 8, 9, 0, 0x0a]);
        assert_eq!(peer.tx(), [2, 9, 5, 0, 4, 0, 4, 10, 0, 11, 0]);
        peer.rx(&[2, 10, 6, 0, 4, 0, 5, 1, 10, 0, 2, 0x29]);
        assert_eq!(peer.tx(), [2, 9, 5, 0, 4, 0, 0x12, 10, 0, 1, 0]);
        assert!(peer.events().is_empty());
        peer.rx(&[2, 5, 1, 0, 4, 0, 0x13]);
        assert_eq!(peer.events(), [Event::Link(crate::LinkEvent::Ready)]);

        // Ignore a notification from another characteristic. Deliver the
        // original smoke test's Note On exactly once from the discovered one.
        let mut note = [2, 12, 8, 0, 4, 0, 0x1b, 6, 0, 0x80, 0x80, 0x90, 60, 100];
        peer.rx(&note);
        assert!(peer.events().is_empty());
        note[7] = 9;
        peer.rx(&note);
        assert_eq!(peer.events(), [Event::midi([0x09, 0x90, 60, 100], 0)]);

        // In the other direction a central writes without response.
        peer.send([0x09, 0x90, 64, 80], 0);
        peer.stack().ble_att_event();
        assert_eq!(
            peer.tx(),
            [2, 12, 8, 0, 4, 0, 0x52, 9, 0, 0x80, 0x80, 0x90, 64, 80]
        );
    }

    #[test]
    fn disconnect_returns_the_central_to_scanning() {
        let mut peer = connect();
        // A remote termination during discovery must also discard the
        // outstanding MTU request. Late replies cannot make the link ready.
        peer.rx(&[3, 2, 2, 0x13]);
        peer.stack().event_end(0, true);
        assert!(peer.state.controller.scanning());
        assert_eq!(peer.state.failure(), Some((Failure::Lost, 0x13)));
        assert_eq!(peer.events(), [Event::Link(crate::LinkEvent::Idle)]);
        peer.rx(&[2, 7, 3, 0, 4, 0, 0x03, 185, 0]);
        assert!(peer.tx().is_empty());
        assert!(peer.events().is_empty());
    }

    #[test]
    fn missing_midi_service_is_reported() {
        let mut peer = connect();
        exchange_mtu(&mut peer);
        peer.rx(&[2, 9, 5, 0, 4, 0, 1, 6, 1, 0, 0x0a]);
        assert_eq!(peer.state.failure(), Some((Failure::NoMidi, 0x0a)));
    }

    #[test]
    fn zero_length_service_records_end_discovery() {
        let mut peer = connect();
        exchange_mtu(&mut peer);
        // Request Not Supported forces Read By Group Type. A zero record
        // size would leave the parser at the same offset indefinitely.
        peer.rx(&[2, 9, 5, 0, 4, 0, 1, 6, 1, 0, 6]);
        assert_eq!(
            peer.tx(),
            [2, 11, 7, 0, 4, 0, 0x10, 1, 0, 0xff, 0xff, 0, 0x28]
        );
        peer.rx(&[2, 6, 2, 0, 4, 0, 0x11, 0]);
        assert_eq!(peer.state.failure(), Some((Failure::Gatt, 0)));
    }

    #[test]
    fn unrelated_response_does_not_cancel_the_mtu_timeout() {
        let mut peer = connect();
        peer.rx(&[2, 6, 2, 0, 4, 0, 0x0b, 0]);
        // Advance to the 30-second deadline and one microsecond beyond it.
        peer.central_event(30_000_000);
        assert_eq!(peer.state.failure(), None);
        peer.central_event(1);
        assert_eq!(peer.state.failure(), Some((Failure::Gatt, 0xff)));
    }
}

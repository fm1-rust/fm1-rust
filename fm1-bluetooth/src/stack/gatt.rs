// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! GATT client for discovering the remote MIDI characteristic and subscribing.
//!
//! The client has one outstanding ATT request. It keeps the encoded request
//! until the peer answers, so pairing or a full transmit queue can delay a
//! send without restarting discovery. The parser borrows only the response
//! and the client. It releases both before calling back into the stack.

#![deny(unsafe_op_in_unsafe_fn)]

use super::att::{ble_att_midi_packet, ble_att_set_mtu};
use super::central::{
    BLE_CF_AUTH, BLE_CF_GATT, BLE_CF_NO_MIDI, ble_central_gattc_auth, ble_central_gattc_fail,
    ble_central_gattc_ready,
};
use super::host::L2CAP_CID_ATT;
use super::link::{ble_ll_encrypted, ble_ll_send};
use super::midi::{MIDI_IO, MIDI_SERVICE};
use super::radio::ble_hw_time_us;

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
    Fail(u8, u8),
    Ready,
    Wait,
}

const NOT_FOUND: u8 = 0x0a;
const NOT_SUPPORTED: u8 = 0x06;
const ENCRYPTION: u8 = 0x0f;
const KEY_SIZE: u8 = 0x0c;
const AUTHENTICATION: u8 = 0x05;

struct GattClient {
    state: State,
    waiting_for_security: bool,
    due: bool,
    retries: u8,
    retry_at: u32,
    // The largest request searches the entire handle range by 128-bit UUID.
    request: [u8; 23],
    len: usize,
    sent_at: u32,
    service_end: u16,
    value: u16,
    descriptor_end: u16,
}

impl GattClient {
    const fn new() -> Self {
        Self {
            state: State::Idle,
            waiting_for_security: false,
            due: false,
            retries: 0,
            retry_at: 0,
            request: [0; 23],
            len: 0,
            sent_at: 0,
            service_end: 0,
            value: 0,
            descriptor_end: 0,
        }
    }

    fn discovering(&self) -> bool {
        !matches!(self.state, State::Idle | State::Ready | State::Failed)
            && !self.waiting_for_security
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
        self.value = 0;
        self.characteristics(first)
    }

    fn descriptors(&mut self, first: u16) -> Action {
        if first > self.descriptor_end {
            return Action::Fail(BLE_CF_NO_MIDI as u8, 0);
        }
        self.state = State::Descriptors;
        self.range(0x04, first, self.descriptor_end, None);
        Action::Send
    }

    // A characteristic declaration contains its own handle, the properties,
    // the value handle, and a UUID. Only a notifiable MIDI I/O value is usable.
    fn characteristic_response(&mut self, width: u8, records: &[u8]) -> Action {
        if width < 7 {
            return Action::Wait;
        }
        let mut last = 0;
        for record in records.chunks_exact(usize::from(width)) {
            last = u16::from_le_bytes([record[0], record[1]]);

            // The next declaration bounds the descriptor search. A later
            // characteristic may have its own notification descriptor.
            if self.value != 0 && last > self.value {
                self.descriptor_end = last - 1;
                return self.descriptors(self.value.wrapping_add(1));
            }
            if self.value == 0 && record[2] & 0x10 != 0 && record[5..] == MIDI_IO {
                self.value = u16::from_le_bytes([record[3], record[4]]);
            }
        }

        if last != 0 && last < self.service_end {
            return self.characteristics(last + 1);
        }
        if self.value == 0 {
            return Action::Fail(BLE_CF_NO_MIDI as u8, 0);
        }
        self.descriptor_end = self.service_end;
        self.descriptors(self.value.wrapping_add(1))
    }

    fn descriptor_response(&mut self, format: u8, records: &[u8]) -> Action {
        // Find Information returns a handle followed by either a 16-bit or
        // 128-bit UUID. Only the short UUID 0x2902 identifies the CCCD.
        let width = if format == 1 { 4 } else { 18 };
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
        self.descriptors(last.wrapping_add(1))
    }

    fn group_response(&mut self, width: u8, records: &[u8]) -> Action {
        // Read By Group Type prefixes each service UUID with its start and
        // end handles. Resume after the last group if this page has no match.
        if width < 6 {
            return Action::Fail(BLE_CF_GATT as u8, 0);
        }
        let mut last = 0;
        for record in records.chunks_exact(usize::from(width)) {
            last = u16::from_le_bytes([record[2], record[3]]);
            if record[4..] == MIDI_SERVICE {
                return self.service(u16::from_le_bytes([record[0], record[1]]), last);
            }
        }
        if last == 0 || last == u16::MAX {
            return Action::Fail(BLE_CF_NO_MIDI as u8, 0);
        }
        self.range(0x10, last + 1, u16::MAX, Some(0x2800));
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
                self.descriptors(self.value.wrapping_add(1))
            }
            (
                State::Service | State::Groups | State::Characteristics | State::Descriptors,
                NOT_FOUND,
            ) => Action::Fail(BLE_CF_NO_MIDI as u8, code),
            _ => Action::Fail(BLE_CF_GATT as u8, code),
        }
    }

    fn response(&mut self, opcode: u8, body: &[u8]) -> Action {
        if !self.discovering() || self.retry_at != 0 {
            return Action::Wait;
        }

        // Only a response to this request may clear its timeout. An Error
        // Response identifies the request in its first operand.
        if opcode == 0x01 {
            if let [request, _, _, code] = body
                && *request == self.request[0]
            {
                self.sent_at = 0;
                return self.error(*code);
            }
            return Action::Wait;
        }
        if opcode != self.request[0].wrapping_add(1) {
            return Action::Wait;
        }
        self.sent_at = 0;
        match (self.state, body) {
            (State::Mtu, _) => {
                self.state = State::Service;
                self.range(0x06, 1, u16::MAX, Some(0x2800));
                self.request[7..].copy_from_slice(&MIDI_SERVICE);
                self.len = self.request.len();
                Action::Send
            }
            (State::Service, &[a, b, c, d, ..]) => {
                self.service(u16::from_le_bytes([a, b]), u16::from_le_bytes([c, d]))
            }
            (State::Service, _) => Action::Fail(BLE_CF_GATT as u8, 0),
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

// CPU0 serializes all access to this client. End each borrow before invoking
// callbacks, since a callback may query or reset the current link.
static mut CLIENT: GattClient = GattClient::new();

unsafe fn send() {
    // SAFETY: The caller owns the link. The transmit ring copies the request
    // synchronously and the radio cannot modify CLIENT during the copy.
    unsafe {
        let client = &*(&raw const CLIENT);
        CLIENT.due = ble_ll_send(L2CAP_CID_ATT as u16, &client.request[..client.len]) == 0;
        if !CLIENT.due {
            CLIENT.sent_at = ble_hw_time_us();
        }
    }
}

unsafe fn fail(why: u8, code: u8) {
    // SAFETY: The caller owns the link. Publish the failure before notifying
    // the central so callbacks observe the new state.
    unsafe {
        CLIENT.state = State::Failed;
        ble_central_gattc_fail(why, code);
    }
}

pub(super) unsafe fn ble_gattc_reset() {
    // SAFETY: The caller serializes the single client on CPU0.
    unsafe { CLIENT = GattClient::new() };
}

pub(super) unsafe fn ble_gattc_start() {
    // SAFETY: The caller has exclusive access to the newly established link.
    unsafe {
        let mut client = GattClient::new();
        client.state = State::Mtu;
        client.request[..3].copy_from_slice(&[0x02, 247, 0]);
        client.len = 3;
        CLIENT = client;
        send();
    }
}

pub(super) unsafe fn ble_gattc_retry() {
    // SAFETY: The central owns the client during the security transition.
    unsafe {
        if CLIENT.waiting_for_security {
            CLIENT.waiting_for_security = false;
            send();
        }
    }
}

pub(super) unsafe fn ble_gattc_midi() -> u16 {
    // SAFETY: The caller serializes the single client on CPU0.
    unsafe {
        if CLIENT.state == State::Ready {
            CLIENT.value
        } else {
            0
        }
    }
}

pub(super) unsafe fn ble_gattc_rx(pdu: &[u8]) -> bool {
    let Some((&opcode, body)) = pdu.split_first() else {
        return false;
    };

    if matches!(opcode, 0x1b | 0x1d) {
        // SAFETY: The caller owns the link. Indications need confirmation
        // even when the characteristic is unrelated to MIDI.
        unsafe {
            if opcode == 0x1d {
                ble_ll_send(L2CAP_CID_ATT as u16, &[0x1e]);
            }
            if let [a, b, value @ ..] = body
                && CLIENT.state == State::Ready
                && u16::from_le_bytes([*a, *b]) == CLIENT.value
            {
                ble_att_midi_packet(value);
            }
        }
        return true;
    }

    // Leave requests and commands for our own ATT server.
    if opcode & 1 == 0 || opcode > 0x19 {
        return false;
    }

    // SAFETY: The caller owns the link. The parser releases CLIENT before
    // any transition can call back into the stack.
    let action = unsafe { (&mut *(&raw mut CLIENT)).response(opcode, body) };
    // SAFETY: All stack calls below execute synchronously on the owning CPU.
    unsafe {
        match action {
            Action::Send => {
                if let &[0x03, a, b] = pdu {
                    ble_att_set_mtu(u16::from_le_bytes([a, b]).max(23));
                }
                send();
            }
            Action::Ready => ble_central_gattc_ready(),
            Action::Fail(why, code) => fail(why, code),
            Action::Authenticate(code) => {
                if ble_central_gattc_auth(code) != 0 {
                    CLIENT.waiting_for_security = true;
                } else if code == ENCRYPTION && ble_ll_encrypted() != 0 && CLIENT.retries < 5 {
                    // An encrypted link may become visible at the peer later.
                    // Reserve zero as the sentinel for no scheduled retry.
                    CLIENT.retries += 1;
                    CLIENT.retry_at = ble_hw_time_us().wrapping_add(700_000).max(1);
                } else {
                    fail(BLE_CF_AUTH as u8, code);
                }
            }
            Action::Wait => {}
        }
    }
    true
}

pub(super) unsafe fn ble_gattc_event(now: u32) {
    // SAFETY: The caller owns the link for this event. Elapsed and deadline
    // comparisons wrap at the radio's 32-bit microsecond timer rollover.
    unsafe {
        if !(&*(&raw const CLIENT)).discovering() {
            return;
        }
        if CLIENT.retry_at != 0 {
            if now.wrapping_sub(CLIENT.retry_at) as i32 >= 0 {
                CLIENT.retry_at = 0;
                send();
            }
        } else if CLIENT.due {
            send();
        } else if CLIENT.sent_at != 0 && now.wrapping_sub(CLIENT.sent_at) > 30_000_000 {
            fail(BLE_CF_GATT as u8, 0xff);
        }
    }
}

#[cfg(test)]
mod tests {
    //! Adapted from the central and malformed response cases in [fm1-base].
    //!
    //! [fm1-base]: https://github.com/charlesvestal/fm1-base/blob/a62027dd80f663e1bec8e22662c8343872d76cb8/tests/bt/ble_central_test.c

    mod trouble;

    use super::{ble_gattc_event, ble_hw_time_us};
    use crate::stack::att::ble_att_event;
    use crate::stack::central::{
        BLE_CF_GATT, BLE_CF_NO_MIDI, ble_central_code, ble_central_connect, ble_central_fail,
        ble_peer,
    };
    use crate::stack::host::ble_enable;
    use crate::stack::initiator::ble_ll_hw_master_start;
    use crate::stack::radio::{Event, Peer};
    use crate::stack::scan::ble_ll_scan;

    // L2CAP on the ATT and SMP fixed channels, respectively.
    const EXCHANGE_MTU: [u8; 9] = [2, 7, 3, 0, 4, 0, 0x02, 247, 0];
    const PAIR_REQUEST: [u8; 13] = [2, 11, 7, 0, 6, 0, 1, 0, 0, 5, 16, 3, 3];
    const ENCRYPTION_SUPPORTED: [u8; 11] = [3, 9, 9, 0x21, 0, 0, 0, 0, 0, 0, 0];

    fn start(prefer_encryption: bool, allow_pairing: bool) -> Peer {
        let mut peer = Peer::new();
        if allow_pairing {
            peer.enable_pairing();
        }
        let remote = ble_peer {
            addr: [0x37, 0x37, 0x4b, 0x65, 0x79, 0xc4],
            addr_rand: 1,
            bonded: 0,
            sec: 0,
            ltk: [0; 16],
            rand: [0; 8],
            ediv: 0,
        };

        // SAFETY: The peer holds the stack lock. Connection setup copies
        // the address and keys before the simulated radio starts the link.
        unsafe {
            ble_ll_scan(1);
            ble_enable(1);
            assert_eq!(ble_central_connect(&remote, prefer_encryption), 1);
            ble_ll_hw_master_start();
        }
        assert_eq!(peer.events(), [Event::Link(1, 0, 0)]);
        peer
    }

    fn connect() -> Peer {
        let mut peer = start(false, false);
        assert_eq!(peer.tx(), EXCHANGE_MTU);
        peer
    }

    #[test]
    fn proactive_pairing_requires_opt_in_and_local_support() {
        for (prefer, allowed) in [(false, true), (true, false)] {
            let mut peer = start(prefer, allowed);
            assert_eq!(peer.tx(), EXCHANGE_MTU);
            peer.rx(&ENCRYPTION_SUPPORTED);
            peer.central_event(1);
            assert!(peer.tx().is_empty());
        }
    }

    #[test]
    fn pair_once_before_discovery_and_keep_the_rejection_code() {
        let mut peer = start(true, true);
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
        // SAFETY: The peer still holds the stack lock after link teardown.
        assert_eq!(unsafe { ble_central_code() }, 5);
    }

    #[test]
    fn early_security_request_takes_precedence_over_feature_timeout() {
        let mut peer = start(true, true);
        peer.rx(&[2, 6, 2, 0, 6, 0, 0x0b, 1]);
        assert_eq!(peer.tx(), PAIR_REQUEST);
        peer.central_event(2_000_000);
        assert!(peer.tx().is_empty());
        peer.rx(&ENCRYPTION_SUPPORTED);
        peer.central_event(28_000_001);
        // SAFETY: The peer owns the stack and no interrupt can run.
        assert_eq!(unsafe { ble_central_code() }, 0xff);
        peer.central_event(1);
        assert_eq!(peer.tx(), [3, 2, 2, 0x13]);
    }

    #[test]
    fn unsupported_or_missing_features_allow_open_discovery_once() {
        for mask in [Some(0x20), None] {
            let mut peer = start(true, true);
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
        use crate::stack::link::{
            ble_ll_encrypted, ble_ll_encryption_support, ble_ll_hw_event_end,
        };

        for (features, supported) in [(0x00, false), (0x20, false), (0x21, true)] {
            let mut peer = connect();
            // SAFETY: The simulated peer holds the stack lock until drop.
            unsafe {
                assert_eq!(ble_ll_encryption_support(), None);
                // LL_FEATURE_RSP, including all eight feature octets.
                peer.rx(&[3, 9, 9, features, 0, 0, 0, 0, 0, 0, 0]);
                assert_eq!(ble_ll_encryption_support(), Some(supported));
                assert_eq!(ble_ll_encrypted(), 0);

                // LL_TERMINATE_IND takes effect at the end of the event.
                peer.rx(&[3, 2, 2, 0x13]);
                ble_ll_hw_event_end(0, 1);
                assert_eq!(ble_ll_encryption_support(), None);
            }
        }
    }

    #[test]
    fn missing_feature_octets_do_not_mean_no_encryption_support() {
        use crate::stack::link::ble_ll_encryption_support;

        let mut peer = connect();
        // SAFETY: The simulated peer holds the stack lock until drop.
        unsafe {
            // A short LL_FEATURE_RSP and an LL_UNKNOWN_RSP to a peripheral
            // feature request supply no usable feature mask.
            peer.rx(&[3, 2, 9, 1]);
            assert_eq!(ble_ll_encryption_support(), None);
            peer.rx(&[3, 2, 7, 14]);
            assert_eq!(ble_ll_encryption_support(), None);

            // A later LL_PERIPHERAL_FEATURE_REQ supplies the peer's mask.
            peer.rx(&[3, 9, 14, 1, 0, 0, 0, 0, 0, 0, 0]);
            assert_eq!(ble_ll_encryption_support(), Some(true));
        }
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
    fn paged_discovery_limits_descriptors_to_the_midi_characteristic() {
        use super::{Action, GattClient, MIDI_IO, MIDI_SERVICE, NOT_SUPPORTED, State};

        let mut client = GattClient::new();
        client.state = State::Service;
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
    fn central_receives_note_after_subscription() {
        let mut peer = connect();
        exchange_mtu(&mut peer);

        // The peer's service spans handles 7 through 11. Its characteristic
        // declaration at 8 names value handle 9, distinct from our server's 14.
        peer.rx(&[2, 9, 5, 0, 4, 0, 7, 7, 0, 11, 0]);
        assert_eq!(peer.tx(), [2, 11, 7, 0, 4, 0, 8, 7, 0, 11, 0, 3, 0x28]);
        peer.rx(&[
            2, 27, 23, 0, 4, 0, 9, 21, 8, 0, 0x14, 9, 0, 0xf3, 0x6b, 0x10, 0x9d, 0x66, 0xf2, 0xa9,
            0xa1, 0x12, 0x41, 0x68, 0x38, 0xdb, 0xe5, 0x72, 0x77,
        ]);
        assert_eq!(peer.tx(), [2, 11, 7, 0, 4, 0, 8, 9, 0, 11, 0, 3, 0x28]);

        // No more characteristics. Find the descriptor at 10 and check the
        // write that enables notifications. Only its response makes us ready.
        peer.rx(&[2, 9, 5, 0, 4, 0, 1, 8, 9, 0, 0x0a]);
        assert_eq!(peer.tx(), [2, 9, 5, 0, 4, 0, 4, 10, 0, 11, 0]);
        peer.rx(&[2, 10, 6, 0, 4, 0, 5, 1, 10, 0, 2, 0x29]);
        assert_eq!(peer.tx(), [2, 9, 5, 0, 4, 0, 0x12, 10, 0, 1, 0]);
        assert!(peer.events().is_empty());
        peer.rx(&[2, 5, 1, 0, 4, 0, 0x13]);
        assert_eq!(peer.events(), [Event::Link(1, 1, 0)]);

        // Ignore a notification from another characteristic. Deliver the
        // original smoke test's Note On exactly once from the discovered one.
        let mut note = [2, 12, 8, 0, 4, 0, 0x1b, 6, 0, 0x80, 0x80, 0x90, 60, 100];
        peer.rx(&note);
        assert!(peer.events().is_empty());
        note[7] = 9;
        peer.rx(&note);
        assert_eq!(peer.events(), [Event::Midi([0x09, 0x90, 60, 100], 0, 0)]);

        // In the other direction a central writes without response.
        peer.send([0x09, 0x90, 64, 80], 0);
        // SAFETY: The peer owns the connection and queued message.
        unsafe { ble_att_event() };
        assert_eq!(
            peer.tx(),
            [2, 12, 8, 0, 4, 0, 0x52, 9, 0, 0x80, 0x80, 0x90, 64, 80]
        );
    }

    #[test]
    fn disconnect_returns_the_central_to_scanning() {
        use crate::stack::link::ble_ll_hw_event_end;
        use crate::stack::scan::ble_ll_scanning;

        let mut peer = connect();
        // A remote termination during discovery must also discard the
        // outstanding MTU request. Late replies cannot make the link ready.
        peer.rx(&[3, 2, 2, 0x13]);
        // SAFETY: The peer owns the radio through the end of this event.
        unsafe {
            ble_ll_hw_event_end(0, 1);
            assert_eq!(ble_ll_scanning(), 1);
            assert_eq!(ble_central_code(), 0x13);
        }
        assert_eq!(peer.events(), [Event::Link(0, 0, 0)]);
        peer.rx(&[2, 7, 3, 0, 4, 0, 0x03, 185, 0]);
        assert!(peer.tx().is_empty());
        assert!(peer.events().is_empty());
    }

    #[test]
    fn missing_midi_service_is_reported() {
        let mut peer = connect();
        exchange_mtu(&mut peer);
        peer.rx(&[2, 9, 5, 0, 4, 0, 1, 6, 1, 0, 0x0a]);
        // SAFETY: The peer owns the central state.
        assert_eq!(unsafe { u32::from(ble_central_fail()) }, BLE_CF_NO_MIDI);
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
        // SAFETY: The peer owns the central state.
        assert_eq!(unsafe { u32::from(ble_central_fail()) }, BLE_CF_GATT);
    }

    #[test]
    fn unrelated_response_does_not_cancel_the_mtu_timeout() {
        let mut peer = connect();
        peer.rx(&[2, 6, 2, 0, 4, 0, 0x0b, 0]);
        // SAFETY: The peer owns the pending request. Advance the GATT clock
        // to the 30-second deadline and one microsecond beyond it.
        unsafe {
            ble_gattc_event(ble_hw_time_us() + 30_000_000);
            assert_eq!(ble_central_fail(), 0);
            ble_gattc_event(ble_hw_time_us() + 30_000_001);
            assert_eq!(u32::from(ble_central_fail()), BLE_CF_GATT);
            assert_eq!(ble_central_code(), 0xff);
        }
    }
}

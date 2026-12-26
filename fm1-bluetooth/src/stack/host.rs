// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! GAP, L2CAP reassembly, signalling, and dispatch to ATT and SMP.

use super::controller::{Controller, Event, Host};
use super::{Idle, Session, att, central, gatt, security};
use crate::midi::MIDI_SERVICE;

pub(super) const L2CAP_CID_ATT: u16 = 4;
pub(super) const L2CAP_CID_SIG: u16 = 5;
pub(super) const L2CAP_CID_SMP: u16 = 6;

const NAME_LEN: u8 = 9;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Interval {
    Idle,
    Requested,
    Fallback,
    Done,
}

struct LinkKey {
    rand: [u8; 8],
    ltk: [u8; 16],
    ediv: u16,
}

/// State specific to the built-in MIDI host. Each stack remembers one
/// bond in RAM across connections and discards it on reset.
pub(super) struct MidiHost {
    pub(super) idle: Idle,
    pub(super) central: central::CentralState,
    pub(super) security: security::PairingState,
    pub(super) att: att::AttState,
    pub(super) gatt: gatt::GattClient,
    pub(super) remembered: central::Peer,
    gap_name: [u8; NAME_LEN as usize],
    interval: Interval,
    sig_id: u8,
    rx: Reassembly,
    key: Option<LinkKey>,
}

impl MidiHost {
    pub(super) const fn new() -> Self {
        // An unbonded peer is the empty slot, keeping the initial stack
        // zero-initialized in BSS. Set the name before advertising.
        Self {
            idle: Idle::Off,
            central: central::INITIAL,
            security: security::INITIAL,
            att: att::INITIAL,
            gatt: gatt::GattClient::new(),
            remembered: central::INITIAL.peer,
            gap_name: [0; NAME_LEN as usize],
            interval: Interval::Idle,
            sig_id: 0,
            rx: Reassembly::new(),
            key: None,
        }
    }
}

impl<R: crate::Radio> Session<'_, R> {
    fn reset_link(&mut self) {
        self.state.rx.need = 0;
        self.ble_att_reset();
        self.ble_smp_reset();
    }

    pub(super) fn ble_gap_name(&self) -> [u8; 9] {
        self.state.gap_name
    }

    pub(super) fn ble_init(&mut self, addr: &[u8; 6], addr_random: u8) {
        // The advertising data holds the flags followed by a complete list of
        // 128-bit service UUIDs. Each length includes its type and payload.
        let mut ad = [0; 21];
        ad[..5].copy_from_slice(&[2, 0x01, 0x06, 17, 0x07]);
        ad[5..].copy_from_slice(&MIDI_SERVICE);

        // Display the low two address bytes as four hexadecimal digits.
        // BLE supplies the least significant byte first, so display byte 1 first.
        const HEX: &[u8; 16] = b"0123456789ABCDEF";
        let high = addr[1];
        let low = addr[0];
        let mut name = *b"FM-1 0000";
        name[5] = HEX[usize::from(high >> 4)];
        name[6] = HEX[usize::from(high & 15)];
        name[7] = HEX[usize::from(low >> 4)];
        name[8] = HEX[usize::from(low & 15)];
        self.state.gap_name = name;

        // The scan response and the local GATT attribute return the same name.
        let mut response = [0; NAME_LEN as usize + 2];
        response[..2].copy_from_slice(&[NAME_LEN + 1, 0x09]);
        response[2..].copy_from_slice(&name);
        self.driver().initialize(addr, addr_random);
        self.driver().set_advertising_data(&ad, &response);
        self.ble_att_reset();
    }

    fn sig_conn_params(&mut self, lo: u16, hi: u16, timeout: u16) {
        // L2CAP signalling identifiers skip zero. The four payload words
        // specify an interval range, zero peripheral latency (attend every
        // connection event), and the supervision timeout.
        self.state.sig_id = self.state.sig_id.wrapping_add(1).max(1);
        let mut request = [0; 12];
        request[..4].copy_from_slice(&[0x12, self.state.sig_id, 8, 0]);
        request[4..6].copy_from_slice(&lo.to_le_bytes());
        request[6..8].copy_from_slice(&hi.to_le_bytes());
        request[10..].copy_from_slice(&timeout.to_le_bytes());
        self.controller.link.send(L2CAP_CID_SIG, &request);
    }

    pub(super) fn ble_sig_want_fast(&mut self) {
        let interval = self.controller.interval();
        if self.controller.central() || self.state.interval != Interval::Idle || interval == 0 {
            return;
        }

        // Connection intervals use units of 1.25 ms, and timeout uses 10 ms.
        // Prefer 7.5 to 11.25 ms between events and one second of supervision.
        if (6..=9).contains(&interval) {
            self.state.interval = Interval::Done;
        } else {
            self.state.interval = Interval::Requested;
            self.sig_conn_params(6, 9, 100);
        }
    }

    fn sig_rx(&mut self, packet: &[u8]) {
        let Some((code, id, data)) = signal(packet) else {
            return;
        };
        match code {
            0x13 => {
                let &[lo, hi, ..] = data else { return };
                if id != self.state.sig_id {
                    return;
                }
                // A rejected fast interval gets one fallback request for 15 ms.
                if u16::from_le_bytes([lo, hi]) != 0 && self.state.interval == Interval::Requested {
                    self.state.interval = Interval::Fallback;
                    self.sig_conn_params(12, 12, 100);
                } else {
                    self.state.interval = Interval::Done;
                }
            }
            0x01 => {
                if id == self.state.sig_id {
                    self.state.interval = Interval::Done;
                }
            }
            7 | 21 | 22 | 24 | 26 => (),
            0x12 if self.controller.central() => {
                let result = self.ble_central_sig(data);
                self.controller
                    .link
                    .send(L2CAP_CID_SIG, &[0x13, id, 2, 0, result, 0]);
            }
            _ => {
                // Command Reject with reason "command not understood".
                self.controller
                    .link
                    .send(L2CAP_CID_SIG, &[1, id, 2, 0, 0, 0]);
            }
        }
    }

    fn l2cap_frame(&mut self, frame: &[u8]) {
        let &[_, _, lo, hi, ref data @ ..] = frame else {
            return;
        };
        match u16::from_le_bytes([lo, hi]) {
            L2CAP_CID_ATT => self.ble_att_rx(data),
            L2CAP_CID_SIG => self.sig_rx(data),
            L2CAP_CID_SMP => self.ble_smp_rx(data),
            _ => (),
        }
    }

    // Only fragmented frames need this stack copy. Dispatch may close the
    // link and reset the reassembly buffer, so release its borrow first.
    #[inline(never)]
    fn dispatch_reassembled(&mut self, len: usize) {
        let frame = self.state.rx.buf;
        self.l2cap_frame(&frame[..len]);
    }

    pub(super) fn ble_host_rx(&mut self, payload: &[u8], start: bool) {
        if start && let Some(frame) = frame_len(payload).and_then(|len| payload.get(..len)) {
            self.state.rx.need = 0;
            self.l2cap_frame(frame);
            return;
        }

        if let Some(len) = self.state.rx.push(payload, start) {
            self.dispatch_reassembled(len);
        }
    }

    pub(super) fn ble_host_set_key(&mut self, rand: &[u8; 8], ediv: u16, ltk: &[u8; 16]) {
        self.state.key = Some(LinkKey {
            rand: *rand,
            ediv,
            ltk: *ltk,
        });
    }
}

impl<R: crate::Radio> Host<R> for MidiHost {
    // Each interrupt path emits a known variant. Specialize dispatch at
    // the call site so unrelated host procedures stay off the IRQ stack.
    #[inline(always)]
    fn event(&mut self, controller: &mut Controller, radio: &mut R, event: Event<'_>) {
        let mut session = Session {
            state: self,
            controller,
            radio,
        };
        match event {
            Event::Connected => {
                session.reset_link();
                session.state.interval = Interval::Idle;
                session.ble_central_connected();
                session.ble_app_state();
            }
            Event::Disconnected(reason) => {
                session.reset_link();
                session.ble_central_disconnected(reason.code());
                session.ble_app_state();
                session.resume();
            }
            Event::Data { payload, start } => session.ble_host_rx(payload, start),
            Event::Encryption(Ok(())) => session.ble_host_encrypted(),
            Event::Encryption(Err(reason)) => session.ble_host_enc_failed(reason),
            #[cfg(feature = "hci")]
            Event::AclCompleted => {}
            Event::ConnectionEventEnd => {
                session.ble_central_event();
                session.ble_att_event();
            }
        }
    }

    fn encryption_allowed(&self, radio: &R) -> bool {
        radio.pairing() != crate::Pairing::Disabled
    }

    fn key(&self, rand: &[u8; 8], ediv: u16) -> Option<[u8; 16]> {
        // A new pairing's short-term key takes precedence over an old bond.
        self.short_term_key(rand, ediv).or_else(|| {
            self.key
                .as_ref()
                .filter(|key| key.ediv == ediv && key.rand == *rand)
                .map(|key| key.ltk)
        })
    }
}

fn signal(packet: &[u8]) -> Option<(u8, u8, &[u8])> {
    let &[code, id, lo, hi, ref data @ ..] = packet else {
        return None;
    };
    if id == 0 {
        return None;
    }
    let len = usize::from(u16::from_le_bytes([lo, hi]));
    Some((code, id, data.get(..len)?))
}

// The L2CAP Basic header carries a little-endian payload length followed
// by the channel identifier (Bluetooth Core, Vol 3, Part A, section 3).
// Add the four header octets only after checking the 247-byte payload
// limit so even the maximum 16-bit length cannot wrap into a short frame.
const FRAME_SIZE: usize = 251;

fn frame_len(start: &[u8]) -> Option<usize> {
    let &[lo, hi, ..] = start else { return None };
    let len = usize::from(u16::from_le_bytes([lo, hi]));
    (len <= FRAME_SIZE - 4).then(|| len + 4)
}

pub(super) struct Reassembly<const N: usize = FRAME_SIZE> {
    pub(super) buf: [u8; N],
    have: usize,
    need: usize,
}

impl<const N: usize> Reassembly<N> {
    pub(super) const fn new() -> Self {
        Self {
            buf: [0; N],
            have: 0,
            need: 0,
        }
    }

    /// A fresh start supersedes an incomplete frame. Setting need to zero
    /// also discards all continuations of an oversized or malformed start.
    pub(super) fn push(&mut self, bytes: &[u8], start: bool) -> Option<usize> {
        if start {
            self.have = 0;
            self.need = frame_len(bytes).filter(|len| *len <= N).unwrap_or(0);
        }
        if self.need == 0 {
            return None;
        }
        let end = self.have.saturating_add(bytes.len());
        if end > self.need {
            // Do not interpret a prefix of an overlong fragment as a
            // valid setup request or a key distribution packet.
            self.need = 0;
            return None;
        }
        let dst = &mut self.buf[self.have..end];
        dst.copy_from_slice(&bytes[..dst.len()]);
        self.have = end;
        if self.have != self.need {
            return None;
        }
        self.need = 0;
        Some(self.have)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stack::simulation::{Event, Peer};

    #[test]
    fn peers_keep_separate_gap_names_and_partial_frames() {
        let mut first = Peer::new();
        let mut second = Peer::new();
        first.stack().ble_init(&[0x23, 0x01, 3, 4, 5, 0xc0], 1);
        second.stack().ble_init(&[0x67, 0x45, 3, 4, 5, 0xc0], 1);
        assert_eq!(first.stack().ble_gap_name(), *b"FM-1 0123");
        assert_eq!(second.stack().ble_gap_name(), *b"FM-1 4567");

        // Interleave ATT Write Commands to the MIDI characteristic. Each
        // start carries its own timestamp and note. Only the velocity
        // arrives in the continuation, after both peers have begun.
        let a = [8, 0, 4, 0, 0x52, 14, 0, 0x80, 0x81, 0x90, 60];
        let b = [8, 0, 4, 0, 0x52, 14, 0, 0x80, 0x82, 0x90, 64];
        first.stack().ble_host_rx(&a, true);
        second.stack().ble_host_rx(&b, true);
        first.stack().ble_host_rx(&[100], false);
        second.stack().ble_host_rx(&[90], false);
        assert_eq!(first.events(), [Event::midi([9, 0x90, 60, 100], 1)]);
        assert_eq!(second.events(), [Event::midi([9, 0x90, 64, 90], 2)]);
    }

    #[test]
    fn maximum_frame_can_split_inside_the_channel_identifier() {
        let mut rx = Reassembly::<FRAME_SIZE>::new();
        let mut frame = [0xa5; FRAME_SIZE];
        frame[..4].copy_from_slice(&[247, 0, 4, 0]);
        for split in 2..frame.len() {
            assert_eq!(rx.push(&frame[..split], true), None);
            assert_eq!(rx.push(&frame[split..], false), Some(frame.len()));
            assert_eq!(rx.buf, frame);
            assert_eq!(rx.push(&frame[split..], false), None);
        }
    }

    #[test]
    fn new_start_discards_partial_and_oversized_frames() {
        let mut rx = Reassembly::<FRAME_SIZE>::new();
        for start in [&[][..], &[1], &[248, 0], &[0xff, 0xff], &[0xfc, 0xff]] {
            assert_eq!(rx.push(&[2, 0, 4], true), None);
            assert_eq!(rx.push(start, true), None);
            assert_eq!(rx.push(&[0; FRAME_SIZE], false), None);
            assert_eq!(rx.push(&[0, 0, 4, 0], true), Some(4));
        }
    }

    #[test]
    fn signal_respects_declared_length_and_rejects_reserved_identifier() {
        assert_eq!(signal(&[0x13, 0, 2, 0, 1, 0]), None);
        assert_eq!(signal(&[0x13, 1, 2, 0, 1]), None);
        assert_eq!(
            signal(&[0x13, 1, 2, 0, 1, 0, 2]),
            Some((0x13, 1, &[1, 0][..]))
        );
    }
}

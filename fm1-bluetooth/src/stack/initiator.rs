// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Connection initiation and link procedures specific to the central role.

use super::crypto::{BleSession, ble_aes128};
use super::link::{
    BLE_ERR_INVALID_LL_PARAMS, BLE_ERR_UNSPECIFIED, BLE_ERR_UNSUPP_REMOTE, LL_CHANNEL_MAP_IND,
    LL_CONNECTION_PARAM_REQ, LL_CONNECTION_PARAM_RSP, LL_CONNECTION_UPDATE_IND, LL_ENC_REQ,
    LL_ENC_RSP, LL_FEATURE_REQ, LL_FEATURE_RSP, LL_LENGTH_REQ, LL_PAUSE_ENC_REQ, LL_PAUSE_ENC_RSP,
    LL_PERIPHERAL_FEATURE_REQ, LL_PHY_REQ, LL_PHY_UPDATE_IND, LL_REJECT_EXT_IND, LL_REJECT_IND,
    LL_START_ENC_REQ, LL_START_ENC_RSP, LL_TERMINATE_IND, LL_UNKNOWN_RSP, Procedure, State,
    ll_our_lengths, ll_params_ok,
};
use super::prim::ble_aa_valid;
use super::scan;
use crate::{Connection, ConnectionUpdate};

struct Attempt {
    connection: Connection,
    peer: [u8; 6],
    // The address type is an octet in both CONNECT_IND and SMP. Keeping
    // its wire representation also lets Option<Attempt> start at zero.
    peer_type: u8,
}

#[derive(Clone, Copy)]
struct PendingUpdate {
    interval: u16,
    timeout: u16,
}

pub(super) struct InitiatorState {
    attempt: Option<Attempt>,
    pending_update: Option<PendingUpdate>,
    start_encryption: bool,
    ltk: [u8; 16],
    rand: [u8; 8],
    skdm: [u8; 8],
    ivm: [u8; 4],
    ediv: u16,
    pausing: bool,
    held: [u8; 27],
    held_len: u8,
}

pub(super) const INITIAL: InitiatorState = InitiatorState {
    attempt: None,
    pending_update: None,
    start_encryption: false,
    ltk: [0; 16],
    rand: [0; 8],
    skdm: [0; 8],
    ivm: [0; 4],
    ediv: 0,
    pausing: false,
    held: [0; 27],
    held_len: 0,
};

// A connection interval of 9 units of 1.25 ms gives 11.25 ms.
const INTERVAL: u16 = 9;

/// Encode a legacy CONNECT_IND (Bluetooth Core, Vol 6, Part B,
/// section 2.3.3.1). The header is two octets, followed by two
/// six-octet addresses and 22 octets of link-layer parameters.
fn connect_indication(
    c: &Connection,
    own: &[u8; 6],
    own_rand: u8,
    peer: &[u8; 6],
    peer_rand: u8,
) -> [u8; 36] {
    let mut p = [0; 36];
    p[0] = 0x05 | (own_rand << 6) | (peer_rand << 7);
    p[1] = 34;
    p[2..8].copy_from_slice(own);
    p[8..14].copy_from_slice(peer);

    // CRCInit is a 24-bit field. Keep the fourth octet of the
    // little-endian word out of the following window size.
    p[14..18].copy_from_slice(&c.aa.to_le_bytes());
    p[18..21].copy_from_slice(&c.crc_init.to_le_bytes()[..3]);
    p[21] = c.win_size;
    p[22..24].copy_from_slice(&c.win_offset.to_le_bytes());
    p[24..26].copy_from_slice(&c.interval.to_le_bytes());
    p[26..28].copy_from_slice(&c.latency.to_le_bytes());
    p[28..30].copy_from_slice(&c.timeout.to_le_bytes());
    p[30..35].copy_from_slice(&c.chm);
    p[35] = c.hop | (c.sca << 5);
    p
}

impl<R: crate::Radio> super::Session<'_, R> {
    fn random_word(&mut self) -> u32 {
        let mut b = [0; 4];
        self.radio.rand(&mut b);
        u32::from_le_bytes(b)
    }

    pub(super) fn ble_ll_initiating(&self) -> bool {
        self.state.link.state == State::Initiating
    }

    pub(super) fn ble_ll_central(&self) -> bool {
        self.state.connected() && self.state.link.central
    }

    fn connection_parameters(&mut self) -> Connection {
        // Keep the original retry sequence. Mix a different multiple of
        // the odd constant into each retry even if the RNG repeats a word.
        let mut aa = self.random_word();
        let mut k = 1u32;
        while !ble_aa_valid(aa) {
            aa = self.random_word() ^ k.wrapping_mul(0x9e37_79b1);
            k = k.wrapping_add(1);
        }

        // Choose the window offset from the upper half of the interval,
        // then choose the hop increment from the twelve values 5..=16.
        // All 37 data channels are initially available.
        const HALF: u16 = INTERVAL / 2;
        let crc_init = self.random_word() & 0x00ff_ffff;
        let r = self.random_word();
        #[expect(
            clippy::arithmetic_side_effects,
            clippy::cast_possible_truncation,
            reason = "the moduli bound the window offset to 4..=8 and the hop to 5..=16"
        )]
        let (win_offset, hop) = (
            HALF + (r % u32::from(INTERVAL - HALF)) as u16,
            5 + ((r >> 8) % 12) as u8,
        );
        Connection {
            aa,
            crc_init,
            win_size: 2,
            win_offset,
            interval: INTERVAL,
            latency: 0,
            timeout: 200,
            chm: [0xff, 0xff, 0xff, 0xff, 0x1f],
            hop,
            sca: 0,
        }
    }

    pub(super) fn ble_ll_connect(&mut self, peer: &[u8; 6], random: bool) -> bool {
        if !self.ble_ll_scanning() {
            return false;
        }
        self.radio.scan_stop();
        let connection = self.connection_parameters();
        let peer_type = u8::from(random);
        let request = connect_indication(
            &connection,
            &self.state.link.addr,
            self.state.link.addr_rand,
            peer,
            peer_type,
        );
        // The radio retains the encoded PDU. Keep the parameters until
        // it confirms the connection or the application cancels it.
        self.state.initiator.attempt = Some(Attempt {
            connection,
            peer: *peer,
            peer_type,
        });
        self.state.link.state = State::Initiating;
        self.radio
            .init_start(scan::INTERVAL, scan::WINDOW, &request, &connection);
        true
    }

    pub(super) fn ble_ll_connect_cancel(&mut self) {
        if !self.ble_ll_initiating() {
            return;
        }
        self.radio.init_stop();
        self.state.initiator.attempt = None;
        self.state.link.state = State::Off;
        self.ll_idle();
    }

    pub(super) fn ble_ll_hw_master_start(&mut self) {
        if !self.ble_ll_initiating() {
            return;
        }
        let Some(attempt) = self.state.initiator.attempt.take() else {
            return;
        };
        self.ll_conn_begin(&attempt.connection, &attempt.peer, attempt.peer_type, true);
        self.state.initiator.pending_update = None;
        self.state.initiator.held_len = 0;
        self.state.initiator.pausing = false;
        self.state.initiator.start_encryption = false;
        self.ble_host_connected();
    }

    fn schedule_update(&mut self, request: PendingUpdate, now: u32) -> bool {
        // Schedule the change 8..=11 events ahead. Event counters wrap
        // modulo 2^16, including when the update crosses the wrap point.
        let jitter = u16::from(self.random_word().to_le_bytes()[0] & 3);
        let link = &self.state.link;
        if link.lproc != Procedure::None || link.update.is_some() || link.channel_instant.is_some()
        {
            return false;
        }
        let instant = link.last_evt.wrapping_add(8).wrapping_add(jitter);
        let update = ConnectionUpdate {
            win_size: 1,
            win_offset: request.interval / 2,
            interval: request.interval,
            latency: 0,
            timeout: request.timeout,
            instant,
        };
        let mut d = [0; 11];
        d[0] = update.win_size;
        d[1..3].copy_from_slice(&update.win_offset.to_le_bytes());
        d[3..5].copy_from_slice(&update.interval.to_le_bytes());
        d[5..7].copy_from_slice(&update.latency.to_le_bytes());
        d[7..9].copy_from_slice(&update.timeout.to_le_bytes());
        d[9..].copy_from_slice(&update.instant.to_le_bytes());
        if !self.ll_ctrl(LL_CONNECTION_UPDATE_IND, &d) {
            return false;
        }
        self.state.link.update = Some(update);
        self.state.link.begin_procedure(Procedure::Update, now);
        self.radio.conn_update(&update);
        true
    }

    pub(super) fn ble_ll_conn_update(&mut self, min: u16, max: u16, timeout: u16) {
        if !self.ble_ll_central() || min < 6 || min > max {
            return;
        }
        let interval = INTERVAL.clamp(min, max);
        if !ll_params_ok(interval, 0, timeout) {
            return;
        }
        let request = PendingUpdate { interval, timeout };
        let now = self.radio.time_us();
        if !self.schedule_update(request, now) {
            self.state.initiator.pending_update = Some(request);
        }
    }

    pub(super) fn ble_ll_start_enc(&mut self, ltk: &[u8; 16], rand: &[u8; 8], ediv: u16) {
        if !self.ble_ll_central() {
            return;
        }
        self.state.initiator.ltk = *ltk;
        self.state.initiator.rand = *rand;
        self.state.initiator.ediv = ediv;
        self.state.initiator.start_encryption = true;
    }

    fn request_encryption(&mut self, now: u32) -> bool {
        // Send the key identifier and the central's halves of the session
        // key diversifier and initialization vector. Save both halves until
        // the peer sends its own contributions in LL_ENC_RSP.
        let mut d = [0; 22];
        d[..8].copy_from_slice(&self.state.initiator.rand);
        d[8..10].copy_from_slice(&self.state.initiator.ediv.to_le_bytes());
        let mut skdm = [0; 8];
        let mut ivm = [0; 4];
        self.radio.rand(&mut skdm);
        self.radio.rand(&mut ivm);
        self.state.initiator.skdm = skdm;
        self.state.initiator.ivm = ivm;
        d[10..18].copy_from_slice(&skdm);
        d[18..].copy_from_slice(&ivm);

        if !self.ll_ctrl(LL_ENC_REQ, &d) {
            return false;
        }
        self.state.initiator.start_encryption = false;
        self.state.link.enc_tx = false;
        self.state.link.enc_rx = false;
        self.state.link.tx_paused = true;
        self.state.link.begin_procedure(Procedure::Encryption, now);
        true
    }

    fn pause_encryption(&mut self, now: u32) {
        if !self.ll_ctrl(LL_PAUSE_ENC_REQ, &[]) {
            return;
        }
        self.state.initiator.start_encryption = false;
        self.state.initiator.pausing = true;
        self.state.link.tx_paused = true;
        self.state.link.begin_procedure(Procedure::Encryption, now);
    }

    fn encryption_paused(&mut self) {
        self.state.initiator.pausing = false;
        self.state.link.enc_tx = false;
        self.state.link.enc_rx = false;
        if !self.ll_ctrl(LL_PAUSE_ENC_RSP, &[]) {
            self.encryption_failed(BLE_ERR_UNSPECIFIED);
            return;
        }
        let now = self.radio.time_us();
        if !self.request_encryption(now) {
            self.encryption_failed(BLE_ERR_UNSPECIFIED);
        }
    }

    fn encryption_response(&mut self, packet: &[u8]) {
        // Assemble SKDm followed by SKDs in wire order. AES takes both
        // the LTK and the complete diversifier most significant byte first.
        let mut skd = [0; 16];
        skd[..8].copy_from_slice(&self.state.initiator.skdm);
        skd[8..].copy_from_slice(&packet[1..9]);
        skd.reverse();
        let mut ltk = self.state.initiator.ltk;
        ltk.reverse();
        let key = ble_aes128(&ltk, &skd);

        // The IV retains wire order. Both directions start at counter zero
        // and use different direction bits in their CCM nonces.
        let mut iv = [0; 8];
        iv[..4].copy_from_slice(&self.state.initiator.ivm);
        iv[4..].copy_from_slice(&packet[9..13]);
        self.state.link.session = Some(BleSession::new(&key, iv, true));
    }

    fn encryption_failed(&mut self, err: u8) {
        self.state.link.lproc = Procedure::None;
        self.state.link.tx_paused = false;
        if self.state.initiator.pausing {
            self.state.initiator.pausing = false;
        } else {
            self.state.link.enc_tx = false;
            self.state.link.enc_rx = false;
        }
        self.ble_host_enc_failed(err);
    }

    pub(super) fn llc_start_procs(&mut self, now: u32) {
        if self.state.initiator.held_len != 0 {
            // Dispatch can queue a new control PDU. Copy the old one so
            // the callback never shares a borrow of the pending buffer.
            let n = usize::from(self.state.initiator.held_len);
            let held = self.state.initiator.held;
            self.state.initiator.held_len = 0;
            self.ll_rx_ctrl(&held[..n]);
        }

        // Serialize control procedures. Negotiate version, features, and
        // packet size before starting encryption or changing the interval.
        // A full control queue leaves the same procedure due next event.
        if !self.state.link.ver_sent {
            if self.ll_version_send() {
                self.state.link.begin_procedure(Procedure::Version, now);
            }
        } else if self.state.link.features.pending() {
            let mut features = [0; 8];
            features[0] = self.our_features();
            if self.ll_ctrl(LL_FEATURE_REQ, &features) {
                self.state.link.begin_procedure(Procedure::Features, now);
            }
        } else if !self.state.link.len_done
            && self.state.link.features.supports(1 << 5) == Some(true)
        {
            let mut lengths = [0; 8];
            ll_our_lengths(&mut lengths);
            if self.ll_ctrl(LL_LENGTH_REQ, &lengths) {
                self.state.link.begin_procedure(Procedure::Length, now);
            }
        } else if self.state.initiator.start_encryption {
            if self.state.link.enc_tx {
                self.pause_encryption(now);
            } else {
                self.request_encryption(now);
            }
        } else if let Some(request) = self.state.initiator.pending_update
            && self.schedule_update(request, now)
        {
            self.state.initiator.pending_update = None;
        }
    }

    // The link layer checks each opcode's exact length before dispatch.
    // Return false to leave the packet for the role-independent handler.
    pub(super) fn llc_rx_ctrl(&mut self, op: u8, packet: &[u8]) -> bool {
        let encrypting = self.state.link.lproc == Procedure::Encryption;
        if encrypting
            && !matches!(
                op,
                LL_ENC_RSP
                    | LL_START_ENC_REQ
                    | LL_START_ENC_RSP
                    | LL_PAUSE_ENC_RSP
                    | LL_REJECT_IND
                    | LL_REJECT_EXT_IND
                    | LL_UNKNOWN_RSP
                    | LL_TERMINATE_IND
            )
            && let Ok(len @ ..=27) = u8::try_from(packet.len())
        {
            // During encryption keep only the latest unrelated control PDU.
            self.state.initiator.held[..packet.len()].copy_from_slice(packet);
            self.state.initiator.held_len = len;
            return true;
        }

        match op {
            LL_CONNECTION_UPDATE_IND
            | LL_CHANNEL_MAP_IND
            | LL_ENC_REQ
            | LL_PHY_UPDATE_IND
            | LL_FEATURE_REQ => self.ll_unknown(op),
            LL_PERIPHERAL_FEATURE_REQ => self.ll_features(LL_FEATURE_RSP, packet[1]),
            LL_PHY_REQ => {
                self.ll_ctrl(LL_PHY_UPDATE_IND, &[0; 4]);
            }
            LL_CONNECTION_PARAM_REQ => {
                let min = u16::from_le_bytes([packet[1], packet[2]]);
                let max = u16::from_le_bytes([packet[3], packet[4]]);
                let latency = u16::from_le_bytes([packet[5], packet[6]]);
                let timeout = u16::from_le_bytes([packet[7], packet[8]]);
                if !ll_params_ok(max, latency, timeout) || min > max || min < 6 {
                    self.ll_reject(op, BLE_ERR_INVALID_LL_PARAMS);
                } else {
                    self.ble_ll_conn_update(min, max, timeout);
                }
            }
            LL_CONNECTION_PARAM_RSP => {}
            LL_ENC_RSP if encrypting => self.encryption_response(packet),
            LL_PAUSE_ENC_RSP if encrypting && self.state.initiator.pausing => {
                self.encryption_paused();
            }
            LL_START_ENC_REQ if encrypting => {
                self.state.link.enc_tx = true;
                self.state.link.enc_rx = true;
                self.ll_ctrl(LL_START_ENC_RSP, &[]);
            }
            LL_START_ENC_RSP if encrypting && self.state.link.enc_rx => {
                self.state.link.lproc = Procedure::None;
                self.state.link.tx_paused = false;
                self.ble_host_encrypted();
            }
            // Ignore stale replies after the corresponding procedure ends.
            LL_ENC_RSP | LL_PAUSE_ENC_RSP | LL_START_ENC_REQ | LL_START_ENC_RSP => {}
            LL_REJECT_IND if encrypting => self.encryption_failed(packet[1]),
            LL_REJECT_EXT_IND | LL_UNKNOWN_RSP
                if encrypting && matches!(packet[1], LL_ENC_REQ | LL_PAUSE_ENC_REQ) =>
            {
                let reason = if op == LL_REJECT_EXT_IND {
                    packet[2]
                } else {
                    BLE_ERR_UNSUPP_REMOTE
                };
                self.encryption_failed(reason);
            }
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stack::simulation::{Event, Peer};

    #[test]
    fn cancelled_initiation_ignores_a_late_connection_event() {
        let mut peer = Peer::new();
        peer.stack().start(&Peer::ADDR, true);
        assert!(peer.stack().connect(&Peer::REMOTE, true, false));
        assert!(peer.connection_request().is_some());
        assert!(!peer.stack().connect(&Peer::REMOTE, true, false));
        peer.stack().cancel();
        assert_eq!(peer.connection_request(), None);
        peer.stack().central_connected();

        assert_eq!(peer.events(), [Event::Link(0, 0, 1), Event::Link(0, 0, 0)]);
        assert!(peer.stack().ble_ll_scanning());
        assert!(peer.stack().connect(&Peer::REMOTE, true, false));
    }

    #[test]
    fn deferred_interval_update_takes_effect_across_event_counter_wrap() {
        let mut peer = Peer::new();
        peer.stack().start(&Peer::ADDR, true);
        assert!(peer.stack().connect(&Peer::REMOTE, true, false));
        peer.stack().central_connected();
        peer.tx(); // Consume the initial ATT MTU request.

        // The peripheral asks for 12..=16 units while LL_VERSION_IND is
        // outstanding. Both version and feature exchange must finish first.
        peer.stack().event_end(0xfffc, true);
        let version = peer.tx();
        let mut params = [0; 26];
        params[..11].copy_from_slice(&[3, 24, LL_CONNECTION_PARAM_REQ, 12, 0, 16, 0, 0, 0, 44, 1]);
        peer.rx(&params);
        assert!(peer.tx().is_empty());
        peer.rx(&version);
        peer.stack().event_end(0xfffd, true);
        assert_eq!(peer.tx()[2], LL_FEATURE_REQ);
        peer.rx(&[3, 9, LL_FEATURE_RSP, 0, 0, 0, 0, 0, 0, 0, 0]);

        // The simulated RNG ends in 0b11, scheduling the change 8 + 3
        // events after 0xfffe, which wraps to event 9. The preferred
        // interval is below the requested range, so the minimum wins.
        peer.stack().event_end(0xfffe, true);
        assert_eq!(
            peer.tx(),
            [
                3,
                12,
                LL_CONNECTION_UPDATE_IND,
                1,
                6,
                0,
                12,
                0,
                0,
                0,
                44,
                1,
                9,
                0
            ]
        );
        peer.stack().event_end(8, true);
        assert_eq!(peer.stack().ble_ll_interval(), INTERVAL);
        peer.stack().event_end(9, true);
        assert_eq!(peer.stack().ble_ll_interval(), 12);
    }

    #[test]
    fn two_peers_pair_and_exchange_encrypted_midi() {
        let mut peripheral = Peer::new();
        peripheral.enable_pairing();
        peripheral.stack().start(&Peer::REMOTE, false);

        // Deliver the central's CONNECT_IND to the advertiser so that
        // both sides use the same addresses when checking SMP confirms.
        let mut central = Peer::new();
        central.enable_pairing();
        central.stack().start(&Peer::ADDR, true);
        assert!(central.stack().connect(&Peer::REMOTE, true, true));
        assert_eq!(central.events(), [Event::Link(0, 0, 1)]);
        let request = central.connection_request().expect("radio initiation");
        assert!(peripheral.stack().connection_request(request));
        central.stack().central_connected();

        // Exchange at most one data PDU in each direction per connection
        // event. Bound the wait in case either state machine stalls.
        for counter in 0..64 {
            central.stack().event_end(counter, true);
            peripheral.stack().event_end(counter, true);
            peripheral.rx(&central.tx());
            central.rx(&peripheral.tx());
            if central.stack().ble_midi_ready() {
                break;
            }
        }
        let ready = [Event::Link(1, 0, 0), Event::Link(1, 1, 0)];
        assert_eq!(central.events(), ready);
        assert_eq!(peripheral.events(), ready);
        assert!(central.state.encryption().0);
        assert!(peripheral.state.encryption().0);
        let bond = central.state.remembered;
        assert_eq!(bond.addr, Peer::REMOTE);
        assert!(bond.bonded);

        // The central writes without response. The peripheral notifies
        // its subscriber using the opposite CCM direction and counter.
        let note_on = [9, 0x90, 60, 100];
        let note_off = [8, 0x80, 60, 0];
        central.send(note_on, 123);
        peripheral.send(note_off, 456);
        central.stack().ble_att_event();
        peripheral.stack().ble_att_event();
        peripheral.rx(&central.tx());
        central.rx(&peripheral.tx());
        assert_eq!(peripheral.events(), [Event::Midi(note_on, 123, 123)]);
        assert_eq!(central.events(), [Event::Midi(note_off, 456, 456)]);

        // A damaged MIC must close the link before any MIDI is delivered.
        peripheral.send(note_on, 457);
        peripheral.stack().ble_att_event();
        let mut damaged = peripheral.tx();
        *damaged.last_mut().expect("encrypted notification") ^= 1;
        central.rx(&damaged);
        assert_eq!(central.events(), [Event::Link(0, 0, 0)]);
        assert_eq!(
            central.state.failure().1,
            crate::stack::link::BLE_ERR_MIC_FAILURE
        );
    }

    #[test]
    fn connect_indication_preserves_wire_order_and_address_types() {
        let conn = Connection {
            aa: 0x5065_4a6b,
            crc_init: 0x00cd_abef,
            win_size: 2,
            win_offset: 5,
            interval: 9,
            latency: 0,
            timeout: 200,
            chm: [0xff, 0xff, 0xff, 0xff, 0x1f],
            hop: 13,
            sca: 3,
        };
        let own = [1, 2, 3, 4, 5, 6];
        let peer = [7, 8, 9, 10, 11, 12];
        let pdu = connect_indication(&conn, &own, 1, &peer, 0);
        assert_eq!(
            pdu,
            [
                0x45, 34, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 0x6b, 0x4a, 0x65, 0x50, 0xef,
                0xab, 0xcd, 2, 5, 0, 9, 0, 0, 0, 200, 0, 0xff, 0xff, 0xff, 0xff, 0x1f, 0x6d,
            ]
        );
        assert_eq!(connect_indication(&conn, &own, 0, &peer, 1)[0], 0x85);
    }
}

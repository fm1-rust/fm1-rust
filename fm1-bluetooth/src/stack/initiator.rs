// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Connection initiation and link procedures specific to the central role.

use super::crypto::{BleSession, ble_aes128};
use super::link::{
    BLE_ERR_INVALID_LL_PARAMS, BLE_ERR_UNSPECIFIED, BLE_ERR_UNSUPP_REMOTE, LL_ADV, LL_CONN,
    LL_CONNECTION_UPDATE_IND, LL_ENC_REQ, LL_ENC_RSP, LL_FEATURE_REQ, LL_FEATURE_RSP, LL_INIT,
    LL_LENGTH_REQ, LL_OFF, LL_PAUSE_ENC_REQ, LL_PAUSE_ENC_RSP, LL_PHY_UPDATE_IND,
    LL_REJECT_EXT_IND, LL_REJECT_IND, LL_SCAN, LL_START_ENC_REQ, LL_START_ENC_RSP,
    LL_TERMINATE_IND, LL_UNKNOWN_RSP, P_ENC, P_FEAT, P_LEN, P_NONE, P_UPD, P_VER, ll_our_lengths,
    ll_params_ok,
};
use super::prim::ble_aa_valid;
use crate::{Connection, ConnectionUpdate};

pub(super) struct InitiatorState {
    cind: [u8; 36],
    c: Connection,
    peer: [u8; 6],
    peer_rand: u8,
    upd_want: u8,
    upd_interval: u16,
    upd_timeout: u16,
    enc_want: u8,
    ltk: [u8; 16],
    rand: [u8; 8],
    skdm: [u8; 8],
    ivm: [u8; 4],
    ediv: u16,
    pausing: u8,
    held: [u8; 27],
    held_n: u8,
}

pub(super) const INITIAL: InitiatorState = InitiatorState {
    cind: [0; 36],
    c: Connection {
        aa: 0,
        crc_init: 0,
        win_size: 0,
        win_offset: 0,
        interval: 0,
        latency: 0,
        timeout: 0,
        chm: [0; 5],
        hop: 0,
        sca: 0,
    },
    peer: [0; 6],
    peer_rand: 0,
    upd_want: 0,
    upd_interval: 0,
    upd_timeout: 0,
    enc_want: 0,
    ltk: [0; 16],
    rand: [0; 8],
    skdm: [0; 8],
    ivm: [0; 4],
    ediv: 0,
    pausing: 0,
    held: [0; 27],
    held_n: 0,
};

// A connection interval of 9 units of 1.25 ms gives 11.25 ms.
const INTERVAL: u16 = 9;

/// Encode a legacy CONNECT_IND (Bluetooth Core, Vol 6, Part B,
/// section 2.3.3.1). The header is two octets, followed by two
/// six-octet addresses and 22 octets of link-layer parameters.
fn llc_cind(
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
    fn llc_rand32(&mut self) -> u32 {
        let mut b = [0; 4];
        self.radio.rand(&mut b);
        u32::from_le_bytes(b)
    }

    pub(super) fn ble_ll_initiating(&self) -> i32 {
        i32::from(self.state.link.state == LL_INIT as u8)
    }

    pub(super) fn ble_ll_central(&self) -> i32 {
        i32::from(self.state.link.state == LL_CONN as u8 && self.state.link.central != 0)
    }

    fn connection_parameters(&mut self) -> Connection {
        // Keep the original retry sequence. Mix a different multiple of
        // the odd constant into each retry even if the RNG repeats a word.
        let mut aa = self.llc_rand32();
        let mut k = 1u32;
        while ble_aa_valid(aa) == 0 {
            aa = self.llc_rand32() ^ k.wrapping_mul(0x9e37_79b1);
            k = k.wrapping_add(1);
        }

        // Choose the window offset from the upper half of the interval,
        // then choose the hop increment from the twelve values 5..=16.
        // All 37 data channels are initially available.
        let crc_init = self.llc_rand32() & 0x00ff_ffff;
        let r = self.llc_rand32();
        let half = INTERVAL / 2;
        Connection {
            aa,
            crc_init,
            win_size: 2,
            win_offset: half + (r % u32::from(INTERVAL - half)) as u16,
            interval: INTERVAL,
            latency: 0,
            timeout: 200,
            chm: [0xff, 0xff, 0xff, 0xff, 0x1f],
            hop: 5 + ((r >> 8) % 12) as u8,
            sca: 0,
        }
    }

    pub(super) fn ble_ll_connect(&mut self, peer: &[u8; 6], peer_rand: u8) -> i32 {
        if self.state.link.enabled == 0 || self.state.link.state == LL_CONN as u8 {
            return 0;
        }
        if self.state.link.state == LL_ADV as u8 {
            self.radio.adv_stop();
        } else if self.state.link.state == LL_SCAN as u8 {
            self.radio.scan_stop();
        } else if self.state.link.state == LL_INIT as u8 {
            self.radio.init_stop();
        }
        let conn = self.connection_parameters();
        self.state.initiator.c = conn;
        self.state.initiator.peer = *peer;
        self.state.initiator.peer_rand = peer_rand & 1;
        self.state.initiator.cind = llc_cind(
            &conn,
            &self.state.link.addr,
            self.state.link.addr_rand,
            peer,
            self.state.initiator.peer_rand,
        );
        self.state.link.state = LL_INIT as u8;
        self.radio
            .init_start(64, 60, &self.state.initiator.cind, &conn);
        1
    }

    pub(super) fn ble_ll_connect_cancel(&mut self) {
        if self.state.link.state != LL_INIT as u8 {
            return;
        }
        self.radio.init_stop();
        self.state.link.state = LL_OFF as u8;
        self.ll_idle();
    }

    pub(super) fn ble_ll_hw_master_start(&mut self) {
        if self.state.link.state != LL_INIT as u8 {
            return;
        }
        let conn = self.state.initiator.c;
        let peer = self.state.initiator.peer;
        self.ll_conn_begin(&conn, &peer, self.state.initiator.peer_rand, 1);
        self.state.initiator.upd_want = 0;
        self.state.initiator.held_n = 0;
        self.state.initiator.pausing = 0;
        self.state.initiator.enc_want = 0;
        self.ble_host_connected();
    }

    fn llc_update(&mut self, interval: u16, timeout: u16, now: u32) -> i32 {
        // Schedule the change 8..=11 events ahead. Event counters wrap
        // modulo 2^16, including when the update crosses the wrap point.
        let instant = self
            .state
            .link
            .last_evt
            .wrapping_add(8 + (self.llc_rand32() % 4) as u16);
        if self.state.link.lproc != P_NONE as u8
            || self.state.link.upd_pending != 0
            || self.state.link.chm_pending != 0
        {
            return 0;
        }
        let update = ConnectionUpdate {
            win_size: 1,
            win_offset: interval / 2,
            interval,
            latency: 0,
            timeout,
            instant,
        };
        let mut d = [0; 11];
        d[0] = update.win_size;
        d[1..3].copy_from_slice(&update.win_offset.to_le_bytes());
        d[3..5].copy_from_slice(&update.interval.to_le_bytes());
        d[5..7].copy_from_slice(&update.latency.to_le_bytes());
        d[7..9].copy_from_slice(&update.timeout.to_le_bytes());
        d[9..].copy_from_slice(&update.instant.to_le_bytes());
        if self.ll_ctrl(LL_CONNECTION_UPDATE_IND as u8, &d) == 0 {
            return 0;
        }
        self.state.link.upd = update;
        self.state.link.upd_pending = 1;
        self.state.link.lproc = P_UPD as u8;
        self.state.link.lproc_t = now;
        self.radio.conn_update(&update);
        1
    }

    pub(super) fn ble_ll_conn_update(&mut self, imin: u16, imax: u16, timeout: u16) -> i32 {
        if self.ble_ll_central() == 0 || imin < 6 || imin > imax {
            return 0;
        }
        let iv = INTERVAL.clamp(imin, imax);
        if ll_params_ok(u32::from(iv), 0, u32::from(timeout)) == 0 {
            return 0;
        }
        let now = self.radio.time_us();
        if self.llc_update(iv, timeout, now) != 0 {
            return 1;
        }
        self.state.initiator.upd_want = 1;
        self.state.initiator.upd_interval = iv;
        self.state.initiator.upd_timeout = timeout;
        0
    }

    pub(super) fn ble_ll_start_enc(&mut self, ltk: &[u8; 16], rand: &[u8; 8], ediv: u16) {
        if self.ble_ll_central() == 0 {
            return;
        }
        self.state.initiator.ltk = *ltk;
        self.state.initiator.rand = *rand;
        self.state.initiator.ediv = ediv;
        self.state.initiator.enc_want = 1;
    }

    fn llc_enc_req(&mut self, now: u32) -> i32 {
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

        if self.ll_ctrl(LL_ENC_REQ as u8, &d) == 0 {
            return 0;
        }
        self.state.initiator.enc_want = 0;
        self.state.link.enc_tx = 0;
        self.state.link.enc_rx = 0;
        self.state.link.tx_paused = 1;
        self.state.link.lproc = P_ENC as u8;
        self.state.link.lproc_t = now;
        1
    }

    fn llc_pause_req(&mut self, now: u32) -> i32 {
        if self.ll_ctrl(LL_PAUSE_ENC_REQ as u8, &[]) == 0 {
            return 0;
        }
        self.state.initiator.enc_want = 0;
        self.state.initiator.pausing = 1;
        self.state.link.tx_paused = 1;
        self.state.link.lproc = P_ENC as u8;
        self.state.link.lproc_t = now;
        1
    }

    fn llc_pause_rsp(&mut self) {
        self.state.initiator.pausing = 0;
        self.state.link.enc_tx = 0;
        self.state.link.enc_rx = 0;
        if self.ll_ctrl(LL_PAUSE_ENC_RSP as u8, &[]) == 0 {
            self.llc_enc_failed(BLE_ERR_UNSPECIFIED as u8);
            return;
        }
        let now = self.radio.time_us();
        if self.llc_enc_req(now) == 0 {
            self.llc_enc_failed(BLE_ERR_UNSPECIFIED as u8);
        }
    }

    fn llc_enc_rsp(&mut self, packet: &[u8]) {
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

    fn llc_enc_failed(&mut self, err: u8) {
        self.state.link.lproc = P_NONE as u8;
        self.state.link.tx_paused = 0;
        if self.state.initiator.pausing != 0 {
            self.state.initiator.pausing = 0;
        } else {
            self.state.link.enc_tx = 0;
            self.state.link.enc_rx = 0;
        }
        self.ble_host_enc_failed(err);
    }

    pub(super) fn llc_start_procs(&mut self, now: u32) {
        if self.state.initiator.held_n != 0 {
            // Dispatch can queue a new control PDU. Copy the old one so
            // the callback never shares a borrow of the pending buffer.
            let n = usize::from(self.state.initiator.held_n);
            let held = self.state.initiator.held;
            self.state.initiator.held_n = 0;
            self.ll_rx_ctrl(&held[..n]);
        }
        if self.state.link.ver_sent == 0 {
            if self.ll_version_send() != 0 {
                self.state.link.lproc = P_VER as u8;
                self.state.link.lproc_t = now;
            }
            return;
        }
        if self.state.link.features.pending() {
            // Always advertise connection parameters, extended rejection,
            // peripheral feature exchange, and data length extension. Only
            // include encryption and LE Ping when pairing is available.
            let mut features = [0; 8];
            features[0] = 0x2e;
            if self.pairing_allowed() != 0 {
                features[0] |= 0x11;
            }
            if self.ll_ctrl(LL_FEATURE_REQ as u8, &features) != 0 {
                self.state.link.lproc = P_FEAT as u8;
                self.state.link.lproc_t = now;
            }
            return;
        }
        if self.state.link.len_done == 0 && self.state.link.features.supports(1 << 5) == Some(true)
        {
            let mut lengths = [0; 8];
            ll_our_lengths(&mut lengths);
            if self.ll_ctrl(LL_LENGTH_REQ as u8, &lengths) != 0 {
                self.state.link.lproc = P_LEN as u8;
                self.state.link.lproc_t = now;
            }
            return;
        }
        if self.state.initiator.enc_want != 0 {
            if self.state.link.enc_tx != 0 {
                self.llc_pause_req(now);
            } else {
                self.llc_enc_req(now);
            }
            return;
        }
        if self.state.initiator.upd_want != 0
            && self.llc_update(
                self.state.initiator.upd_interval,
                self.state.initiator.upd_timeout,
                now,
            ) != 0
        {
            self.state.initiator.upd_want = 0;
        }
    }

    // The link layer checks each opcode's exact length before dispatch.
    // Return zero to leave the packet for the role-independent handler.
    pub(super) fn llc_rx_ctrl(&mut self, op: u8, packet: &[u8]) -> i32 {
        let encrypting = self.state.link.lproc == P_ENC as u8;
        if encrypting
            && !matches!(
                u32::from(op),
                LL_ENC_RSP
                    | LL_START_ENC_REQ
                    | LL_START_ENC_RSP
                    | LL_PAUSE_ENC_RSP
                    | LL_REJECT_IND
                    | LL_REJECT_EXT_IND
                    | LL_UNKNOWN_RSP
                    | LL_TERMINATE_IND
            )
            && packet.len() <= 27
        {
            let mut held = [0; 27];
            held[..packet.len()].copy_from_slice(packet);
            self.state.initiator.held = held;
            self.state.initiator.held_n = packet.len() as u8;
            return 1;
        }

        match u32::from(op) {
            0 | 1 | 3 | 24 | 8 => self.ll_unknown(op),
            14 => self.ll_features(LL_FEATURE_RSP as u8, packet[1]),
            22 => {
                self.ll_ctrl(LL_PHY_UPDATE_IND as u8, &[0; 4]);
            }
            15 => {
                let min = u16::from_le_bytes([packet[1], packet[2]]);
                let max = u16::from_le_bytes([packet[3], packet[4]]);
                let latency = u16::from_le_bytes([packet[5], packet[6]]);
                let timeout = u16::from_le_bytes([packet[7], packet[8]]);
                if ll_params_ok(u32::from(max), u32::from(latency), u32::from(timeout)) == 0
                    || min > max
                    || min < 6
                {
                    self.ll_reject(op, BLE_ERR_INVALID_LL_PARAMS as u8);
                } else {
                    self.ble_ll_conn_update(min, max, timeout);
                }
            }
            16 => {}
            LL_ENC_RSP => {
                if encrypting {
                    self.llc_enc_rsp(packet);
                }
            }
            LL_PAUSE_ENC_RSP => {
                if encrypting && self.state.initiator.pausing != 0 {
                    self.llc_pause_rsp();
                }
            }
            LL_START_ENC_REQ => {
                if encrypting {
                    self.state.link.enc_tx = 1;
                    self.state.link.enc_rx = 1;
                    self.ll_ctrl(LL_START_ENC_RSP as u8, &[]);
                }
            }
            LL_START_ENC_RSP => {
                if encrypting && self.state.link.enc_rx != 0 {
                    self.state.link.lproc = P_NONE as u8;
                    self.state.link.tx_paused = 0;
                    self.ble_host_encrypted();
                }
            }
            LL_REJECT_IND if encrypting => self.llc_enc_failed(packet[1]),
            LL_REJECT_EXT_IND | LL_UNKNOWN_RSP
                if encrypting && matches!(u32::from(packet[1]), LL_ENC_REQ | LL_PAUSE_ENC_REQ) =>
            {
                let reason = if u32::from(op) == LL_REJECT_EXT_IND {
                    packet[2]
                } else {
                    BLE_ERR_UNSUPP_REMOTE as u8
                };
                self.llc_enc_failed(reason);
            }
            _ => return 0,
        }
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stack::simulation::{Event, Peer};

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
        let request = &central.state.initiator.cind;
        assert!(peripheral.stack().connection_request(request));
        central.stack().central_connected();

        // Exchange at most one data PDU in each direction per connection
        // event. Bound the wait in case either state machine stalls.
        for counter in 0..64 {
            central.stack().event_end(counter, true);
            peripheral.stack().event_end(counter, true);
            peripheral.rx(&central.tx());
            central.rx(&peripheral.tx());
            if central.stack().ble_midi_ready() != 0 {
                break;
            }
        }
        let ready = [Event::Link(1, 0, 0), Event::Link(1, 1, 0)];
        assert_eq!(central.events(), ready);
        assert_eq!(peripheral.events(), ready);
        assert!(central.state.encryption().0);
        assert!(peripheral.state.encryption().0);
        let bond = central.state.remembered.expect("peer distributed keys");
        assert_eq!(bond.addr, Peer::REMOTE);
        assert_eq!(bond.bonded, 1);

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
            u32::from(central.state.failure().1),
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
        let pdu = llc_cind(&conn, &own, 1, &peer, 0);
        assert_eq!(
            pdu,
            [
                0x45, 34, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 0x6b, 0x4a, 0x65, 0x50, 0xef,
                0xab, 0xcd, 2, 5, 0, 9, 0, 0, 0, 200, 0, 0xff, 0xff, 0xff, 0xff, 0x1f, 0x6d,
            ]
        );
        assert_eq!(llc_cind(&conn, &own, 0, &peer, 1)[0], 0x85);
    }
}

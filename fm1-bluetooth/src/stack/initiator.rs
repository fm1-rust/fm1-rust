// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Connection initiation and link procedures specific to the central role.

use super::baseband::{ble_hw_conn, ble_hw_conn_upd, ble_hw_init};
use super::central::ble_host_enc_failed;
use super::crypto::ble_aes128;
use super::host::ble_host_connected;
use super::link::{
    BLE_ERR_INVALID_LL_PARAMS, BLE_ERR_UNSPECIFIED, BLE_ERR_UNSUPP_REMOTE, LL_ADV, LL_CONN,
    LL_CONNECTION_UPDATE_IND, LL_ENC_REQ, LL_ENC_RSP, LL_FEATURE_REQ, LL_FEATURE_RSP, LL_INIT,
    LL_LENGTH_REQ, LL_OFF, LL_PAUSE_ENC_REQ, LL_PAUSE_ENC_RSP, LL_PHY_UPDATE_IND,
    LL_REJECT_EXT_IND, LL_REJECT_IND, LL_SCAN, LL_START_ENC_REQ, LL_START_ENC_RSP,
    LL_TERMINATE_IND, LL_UNKNOWN_RSP, P_ENC, P_FEAT, P_LEN, P_NONE, P_UPD, P_VER, bll,
    ll_conn_begin, ll_ctrl, ll_features, ll_idle, ll_our_lengths, ll_params_ok, ll_reject,
    ll_rx_ctrl, ll_unknown, ll_version_send,
};
use super::prim::ble_aa_valid;
use super::radio::{
    ble_hw_adv_stop, ble_hw_conn_update, ble_hw_init_start, ble_hw_init_stop, ble_hw_rand,
    ble_hw_scan_stop, ble_hw_time_us,
};
use super::security::ble_host_encrypted;
use crate::platform::fm1_ble_pairing_allowed;

#[derive(Copy, Clone)]
#[repr(C)]
struct InitiatorState {
    cind: [u8; 36],
    c: ble_hw_conn,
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

static mut llc: InitiatorState = InitiatorState {
    cind: [0; 36],
    c: ble_hw_conn {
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

unsafe fn llc_rand32() -> u32 {
    let mut b = [0; 4];
    ble_hw_rand(&mut b);
    u32::from_le_bytes(b)
}

pub(super) unsafe fn ble_ll_initiating() -> i32 {
    i32::from(bll.state == LL_INIT as u8)
}

pub(super) unsafe fn ble_ll_central() -> i32 {
    i32::from(bll.state == LL_CONN as u8 && bll.central != 0)
}

// A connection interval of 9 units of 1.25 ms gives 11.25 ms.
const INTERVAL: u16 = 9;

unsafe fn connection_parameters() -> ble_hw_conn {
    // Keep the original retry sequence. Mix a different multiple of
    // the odd constant into each retry even if the RNG repeats a word.
    let mut aa = llc_rand32();
    let mut k = 1u32;
    while ble_aa_valid(aa) == 0 {
        aa = llc_rand32() ^ k.wrapping_mul(0x9e37_79b1);
        k = k.wrapping_add(1);
    }

    // Choose the window offset from the upper half of the interval,
    // then choose the hop increment from the twelve values 5..=16.
    // All 37 data channels are initially available.
    let crc_init = llc_rand32() & 0x00ff_ffff;
    let r = llc_rand32();
    let half = INTERVAL / 2;
    ble_hw_conn {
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

/// Encode a legacy CONNECT_IND (Bluetooth Core, Vol 6, Part B,
/// section 2.3.3.1). The header is two octets, followed by two
/// six-octet addresses and 22 octets of link-layer parameters.
fn llc_cind(
    c: &ble_hw_conn,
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

pub(super) unsafe fn ble_ll_connect(peer: &[u8; 6], peer_rand: u8) -> i32 {
    if bll.enabled == 0 || bll.state == LL_CONN as u8 {
        return 0;
    }
    if bll.state == LL_ADV as u8 {
        ble_hw_adv_stop();
    } else if bll.state == LL_SCAN as u8 {
        ble_hw_scan_stop();
    } else if bll.state == LL_INIT as u8 {
        ble_hw_init_stop();
    }
    let conn = connection_parameters();
    llc.c = conn;
    llc.peer = *peer;
    llc.peer_rand = peer_rand & 1;
    llc.cind = llc_cind(&conn, &{ bll.addr }, bll.addr_rand, peer, llc.peer_rand);
    let init = ble_hw_init {
        interval: 64,
        window: 60,
        cind: (&raw const llc.cind).cast(),
        conn,
    };
    bll.state = LL_INIT as u8;
    ble_hw_init_start(&init);
    1
}

pub(super) unsafe fn ble_ll_connect_cancel() {
    if bll.state != LL_INIT as u8 {
        return;
    }
    ble_hw_init_stop();
    bll.state = LL_OFF as u8;
    ll_idle();
}

pub(super) unsafe fn ble_ll_hw_master_start() {
    if bll.state != LL_INIT as u8 {
        return;
    }
    ll_conn_begin(&{ llc.c }, &{ llc.peer }, llc.peer_rand, 1);
    llc.upd_want = 0;
    llc.held_n = 0;
    llc.pausing = 0;
    llc.enc_want = 0;
    ble_host_connected();
}

unsafe fn llc_update(interval: u16, timeout: u16, now: u32) -> i32 {
    // Schedule the change 8..=11 events ahead. Event counters wrap
    // modulo 2^16, including when the update crosses the wrap point.
    let instant = bll.last_evt.wrapping_add(8 + (llc_rand32() % 4) as u16);
    if bll.lproc != P_NONE as u8 || bll.upd_pending != 0 || bll.chm_pending != 0 {
        return 0;
    }
    let update = ble_hw_conn_upd {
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
    if ll_ctrl(LL_CONNECTION_UPDATE_IND as u8, &d) == 0 {
        return 0;
    }
    bll.upd = update;
    bll.upd_pending = 1;
    bll.lproc = P_UPD as u8;
    bll.lproc_t = now;
    ble_hw_conn_update(&update);
    1
}

pub(super) unsafe fn ble_ll_conn_update(imin: u16, imax: u16, timeout: u16) -> i32 {
    if ble_ll_central() == 0 || imin < 6 || imin > imax {
        return 0;
    }
    let iv = INTERVAL.clamp(imin, imax);
    if ll_params_ok(u32::from(iv), 0, u32::from(timeout)) == 0 {
        return 0;
    }
    if llc_update(iv, timeout, ble_hw_time_us()) != 0 {
        return 1;
    }
    llc.upd_want = 1;
    llc.upd_interval = iv;
    llc.upd_timeout = timeout;
    0
}

pub(super) unsafe fn ble_ll_start_enc(ltk: &[u8; 16], rand: &[u8; 8], ediv: u16) {
    if ble_ll_central() == 0 {
        return;
    }
    llc.ltk = *ltk;
    llc.rand = *rand;
    llc.ediv = ediv;
    llc.enc_want = 1;
}

unsafe fn llc_enc_req(now: u32) -> i32 {
    // Send the key identifier and the central's halves of the session
    // key diversifier and initialization vector. Save both halves until
    // the peer sends its own contributions in LL_ENC_RSP.
    let mut d = [0; 22];
    d[..8].copy_from_slice(&{ llc.rand });
    d[8..10].copy_from_slice(&llc.ediv.to_le_bytes());
    let mut skdm = [0; 8];
    let mut ivm = [0; 4];
    ble_hw_rand(&mut skdm);
    ble_hw_rand(&mut ivm);
    llc.skdm = skdm;
    llc.ivm = ivm;
    d[10..18].copy_from_slice(&skdm);
    d[18..].copy_from_slice(&ivm);

    if ll_ctrl(LL_ENC_REQ as u8, &d) == 0 {
        return 0;
    }
    llc.enc_want = 0;
    bll.enc_tx = 0;
    bll.enc_rx = 0;
    bll.tx_paused = 1;
    bll.lproc = P_ENC as u8;
    bll.lproc_t = now;
    1
}

unsafe fn llc_pause_req(now: u32) -> i32 {
    if ll_ctrl(LL_PAUSE_ENC_REQ as u8, &[]) == 0 {
        return 0;
    }
    llc.enc_want = 0;
    llc.pausing = 1;
    bll.tx_paused = 1;
    bll.lproc = P_ENC as u8;
    bll.lproc_t = now;
    1
}

unsafe fn llc_pause_rsp() {
    llc.pausing = 0;
    bll.enc_tx = 0;
    bll.enc_rx = 0;
    if ll_ctrl(LL_PAUSE_ENC_RSP as u8, &[]) == 0 || llc_enc_req(ble_hw_time_us()) == 0 {
        llc_enc_failed(BLE_ERR_UNSPECIFIED as u8);
    }
}

unsafe fn llc_enc_rsp(packet: &[u8]) {
    // Assemble SKDm followed by SKDs in wire order. AES takes both
    // the LTK and the complete diversifier most significant byte first.
    let mut skd = [0; 16];
    skd[..8].copy_from_slice(&{ llc.skdm });
    skd[8..].copy_from_slice(&packet[1..9]);
    skd.reverse();
    let mut ltk = llc.ltk;
    ltk.reverse();
    bll.ccm_tx.key = ble_aes128(&ltk, &skd);

    // The IV retains wire order. Both directions start at counter zero
    // and use different direction bits in their CCM nonces.
    let mut iv = [0; 8];
    iv[..4].copy_from_slice(&{ llc.ivm });
    iv[4..].copy_from_slice(&packet[9..13]);
    bll.ccm_tx.iv = iv;
    bll.ccm_tx.ctr = 0;
    bll.ccm_tx.ctr_hi = 0;
    bll.ccm_rx = bll.ccm_tx;
    bll.ccm_tx.dir = 1;
    bll.ccm_rx.dir = 0;
}

unsafe fn llc_enc_failed(err: u8) {
    bll.lproc = P_NONE as u8;
    bll.tx_paused = 0;
    if llc.pausing != 0 {
        llc.pausing = 0;
    } else {
        bll.enc_tx = 0;
        bll.enc_rx = 0;
    }
    ble_host_enc_failed(err);
}

pub(super) unsafe fn llc_start_procs(now: u32) {
    if llc.held_n != 0 {
        // Dispatch can queue a new control PDU. Copy the old one so
        // the callback never shares a borrow of the pending buffer.
        let n = usize::from(llc.held_n);
        let held = llc.held;
        llc.held_n = 0;
        ll_rx_ctrl(&held[..n]);
    }
    if bll.ver_sent == 0 {
        if ll_version_send() != 0 {
            bll.lproc = P_VER as u8;
            bll.lproc_t = now;
        }
        return;
    }
    if bll.features.pending() {
        // Always advertise connection parameters, extended rejection,
        // peripheral feature exchange, and data length extension. Only
        // include encryption and LE Ping when pairing is available.
        let mut features = [0; 8];
        features[0] = 0x2e;
        if fm1_ble_pairing_allowed() != 0 {
            features[0] |= 0x11;
        }
        if ll_ctrl(LL_FEATURE_REQ as u8, &features) != 0 {
            bll.lproc = P_FEAT as u8;
            bll.lproc_t = now;
        }
        return;
    }
    if bll.len_done == 0 && bll.features.supports(1 << 5) == Some(true) {
        let mut lengths = [0; 8];
        ll_our_lengths(&mut lengths);
        if ll_ctrl(LL_LENGTH_REQ as u8, &lengths) != 0 {
            bll.lproc = P_LEN as u8;
            bll.lproc_t = now;
        }
        return;
    }
    if llc.enc_want != 0 {
        if bll.enc_tx != 0 {
            llc_pause_req(now);
        } else {
            llc_enc_req(now);
        }
        return;
    }
    if llc.upd_want != 0 && llc_update(llc.upd_interval, llc.upd_timeout, now) != 0 {
        llc.upd_want = 0;
    }
}

// The link layer checks each opcode's exact length before dispatch.
// Return zero to leave the packet for the role-independent handler.
pub(super) unsafe fn llc_rx_ctrl(op: u8, packet: &[u8]) -> i32 {
    let encrypting = bll.lproc == P_ENC as u8;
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
        llc.held = held;
        llc.held_n = packet.len() as u8;
        return 1;
    }

    match u32::from(op) {
        0 | 1 | 3 | 24 | 8 => ll_unknown(op),
        14 => ll_features(LL_FEATURE_RSP as u8, packet[1]),
        22 => {
            ll_ctrl(LL_PHY_UPDATE_IND as u8, &[0; 4]);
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
                ll_reject(op, BLE_ERR_INVALID_LL_PARAMS as u8);
            } else {
                ble_ll_conn_update(min, max, timeout);
            }
        }
        16 => {}
        LL_ENC_RSP => {
            if encrypting {
                llc_enc_rsp(packet);
            }
        }
        LL_PAUSE_ENC_RSP => {
            if encrypting && llc.pausing != 0 {
                llc_pause_rsp();
            }
        }
        LL_START_ENC_REQ => {
            if encrypting {
                bll.enc_tx = 1;
                bll.enc_rx = 1;
                ll_ctrl(LL_START_ENC_RSP as u8, &[]);
            }
        }
        LL_START_ENC_RSP => {
            if encrypting && bll.enc_rx != 0 {
                bll.lproc = P_NONE as u8;
                bll.tx_paused = 0;
                ble_host_encrypted();
            }
        }
        LL_REJECT_IND if encrypting => llc_enc_failed(packet[1]),
        LL_REJECT_EXT_IND | LL_UNKNOWN_RSP
            if encrypting && matches!(u32::from(packet[1]), LL_ENC_REQ | LL_PAUSE_ENC_REQ) =>
        {
            let reason = if u32::from(op) == LL_REJECT_EXT_IND {
                packet[2]
            } else {
                BLE_ERR_UNSUPP_REMOTE as u8
            };
            llc_enc_failed(reason);
        }
        _ => return 0,
    }
    1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connect_indication_preserves_wire_order_and_address_types() {
        let conn = ble_hw_conn {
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

// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Link layer state, control procedures, and the transmit and receive paths.

use super::baseband::{ble_hw_adv, ble_hw_conn, ble_hw_conn_upd};
use super::crypto::{ble_aes128, ble_ccm, ble_ccm_decrypt, ble_ccm_encrypt};
use super::host::{
    ble_host_audio, ble_host_connected, ble_host_disconnected, ble_host_event, ble_host_ltk,
    ble_host_rx,
};
use super::initiator::{llc_rx_ctrl, llc_start_procs};
use super::prim::{ble_chmap, ble_chmap_set};
use super::radio::{
    ble_hw_adv_start, ble_hw_adv_stop, ble_hw_chmap_update, ble_hw_conn_start, ble_hw_conn_stop,
    ble_hw_conn_update, ble_hw_init_stop, ble_hw_rand, ble_hw_scan_stop, ble_hw_set_lengths,
    ble_hw_time_us, ble_hw_tx_kick,
};
use super::scan::ll_scan_start;
use super::security::ble_host_encrypted;
use crate::platform::fm1_ble_pairing_allowed;

// A peer can reject feature exchange without reporting a feature octet.
// Stop requesting features in that case, but keep it distinct from a
// valid response with all bits clear.
#[derive(Clone, Copy)]
#[repr(u8)]
pub(super) enum FeatureExchange {
    Pending = 0,
    Unavailable,
    Received(u8),
}

impl FeatureExchange {
    pub(super) fn pending(self) -> bool {
        matches!(self, Self::Pending)
    }

    pub(super) fn supports(self, mask: u8) -> Option<bool> {
        match self {
            Self::Received(features) => Some(features & mask != 0),
            Self::Pending | Self::Unavailable => None,
        }
    }
}

const LL_MIN_USED_CHANNELS_IND: u32 = 25;
pub(super) const LL_PHY_UPDATE_IND: u32 = 24;
const LL_PHY_RSP: u32 = 23;
const LL_PHY_REQ: u32 = 22;
const LL_LENGTH_RSP: u32 = 21;
pub(super) const LL_LENGTH_REQ: u32 = 20;
const LL_PING_RSP: u32 = 19;
const LL_PING_REQ: u32 = 18;
pub(super) const LL_REJECT_EXT_IND: u32 = 17;
const LL_CONNECTION_PARAM_RSP: u32 = 16;
const LL_CONNECTION_PARAM_REQ: u32 = 15;
const LL_PERIPHERAL_FEATURE_REQ: u32 = 14;
pub(super) const LL_REJECT_IND: u32 = 13;
const LL_VERSION_IND: u32 = 12;
pub(super) const LL_PAUSE_ENC_RSP: u32 = 11;
pub(super) const LL_PAUSE_ENC_REQ: u32 = 10;
pub(super) const LL_FEATURE_RSP: u32 = 9;
pub(super) const LL_FEATURE_REQ: u32 = 8;
pub(super) const LL_UNKNOWN_RSP: u32 = 7;
pub(super) const LL_START_ENC_RSP: u32 = 6;
pub(super) const LL_START_ENC_REQ: u32 = 5;
pub(super) const LL_ENC_RSP: u32 = 4;
pub(super) const LL_ENC_REQ: u32 = 3;
pub(super) const LL_TERMINATE_IND: u32 = 2;
const LL_CHANNEL_MAP_IND: u32 = 1;
pub(super) const LL_CONNECTION_UPDATE_IND: u32 = 0;
const BLE_ERR_CONN_FAILED: u32 = 62;
pub(super) const BLE_ERR_MIC_FAILURE: u32 = 61;
const BLE_ERR_UNACCEPT_PARAMS: u32 = 59;
pub(super) const BLE_ERR_UNSPECIFIED: u32 = 31;
const BLE_ERR_INSTANT_PASSED: u32 = 40;
const BLE_ERR_LL_RSP_TIMEOUT: u32 = 34;
pub(super) const BLE_ERR_INVALID_LL_PARAMS: u32 = 30;
pub(super) const BLE_ERR_UNSUPP_REMOTE: u32 = 26;
pub(super) const BLE_ERR_LOCAL_HOST: u32 = 22;
pub(super) const BLE_ERR_REMOTE_USER: u32 = 19;
const BLE_ERR_CONN_TIMEOUT: u32 = 8;
pub(super) const BLE_ERR_PIN_KEY_MISSING: u32 = 6;
const BLE_ERR_UNKNOWN_CMD: u32 = 1;
pub(super) const LL_ADV: u32 = 1;

#[derive(Copy, Clone)]
#[repr(C)]
pub(super) struct LinkState {
    pub(super) state: u8,
    pub(super) enabled: u8,
    pub(super) addr_rand: u8,
    pub(super) scan_want: u8,
    pub(super) addr: [u8; 6],
    pub(super) adv: [u8; 39],
    pub(super) adv_len: u8,
    pub(super) sr: [u8; 39],
    pub(super) sr_len: u8,
    pub(super) interval: u16,
    pub(super) timeout: u16,
    pub(super) last_evt: u16,
    pub(super) win_size: u8,
    pub(super) established: u8,
    pub(super) chm: [u8; 5],
    pub(super) win_offset: u16,
    pub(super) t_start: u32,
    pub(super) t_rx: u32,
    pub(super) max_tx: u8,
    pub(super) max_rx: u8,
    pub(super) peer_len: [u16; 4],
    pub(super) features: FeatureExchange,
    pub(super) ver_sent: u8,
    pub(super) len_done: u8,
    pub(super) peer: [u8; 6],
    pub(super) peer_rand: u8,
    pub(super) central: u8,
    pub(super) upd_pending: u8,
    pub(super) chm_pending: u8,
    pub(super) upd: ble_hw_conn_upd,
    pub(super) new_chm: [u8; 5],
    pub(super) chm_instant: u16,
    pub(super) lproc: u8,
    pub(super) rproc: u8,
    pub(super) lproc_t: u32,
    pub(super) rproc_t: u32,
    pub(super) term_rx: u8,
    pub(super) term_reason: u8,
    pub(super) handed: u8,
    pub(super) acked: u8,
    pub(super) term_seq: u8,
    pub(super) term_out: u8,
    pub(super) ctrl: [[u8; 24]; 4],
    pub(super) ctrl_len: [u8; 4],
    pub(super) ctrl_rd: u8,
    pub(super) ctrl_n: u8,
    pub(super) ring: [u8; 1024],
    pub(super) wr: u32,
    pub(super) rd: u32,
    pub(super) off: u32,
    pub(super) enc_rx: u8,
    pub(super) enc_tx: u8,
    pub(super) tx_paused: u8,
    pub(super) ccm_rx: ble_ccm,
    pub(super) ccm_tx: ble_ccm,
    pub(super) rxbuf: [u8; 255],
}
const P_TERM: u32 = 3;
pub(super) const LL_CONN: u32 = 2;
pub(super) const LL_OFF: u32 = 0;
pub(super) const LL_INIT: u32 = 4;
pub(super) const LL_SCAN: u32 = 3;
pub(super) const UPD_CONN: u32 = 1;
pub(super) const P_UPD: u32 = 4;
pub(super) const P_NONE: u32 = 0;
pub(super) const UPD_CHM: u32 = 2;
pub(super) const P_ENC: u32 = 6;
pub(super) const P_LEN: u32 = 2;
pub(super) const P_FEAT: u32 = 1;
const BDC_PROTOCOL: u32 = 5;
const BDC_PEER: u32 = 1;
const BDC_ESTABLISH: u32 = 3;
const BDC_SUPERVISION: u32 = 2;
const P_PHY: u32 = 5;
pub(super) const P_VER: u32 = 7;
pub(super) const BDC_LOCAL: u32 = 0;
const BDC_PROC_TIMEOUT: u32 = 4;
const BDC_TERM_UNACKED: u32 = 6;

pub(super) static mut bll: LinkState = EMPTY;

const EMPTY: LinkState = LinkState {
    state: 0,
    enabled: 0,
    addr_rand: 0,
    scan_want: 0,
    addr: [0; 6],
    adv: [0; 39],
    adv_len: 0,
    sr: [0; 39],
    sr_len: 0,
    interval: 0,
    timeout: 0,
    last_evt: 0,
    win_size: 0,
    established: 0,
    chm: [0; 5],
    win_offset: 0,
    t_start: 0,
    t_rx: 0,
    max_tx: 0,
    max_rx: 0,
    peer_len: [0; 4],
    features: FeatureExchange::Pending,
    ver_sent: 0,
    len_done: 0,
    peer: [0; 6],
    peer_rand: 0,
    central: 0,
    upd_pending: 0,
    chm_pending: 0,
    upd: ble_hw_conn_upd {
        win_size: 0,
        win_offset: 0,
        interval: 0,
        latency: 0,
        timeout: 0,
        instant: 0,
    },
    new_chm: [0; 5],
    chm_instant: 0,
    lproc: 0,
    rproc: 0,
    lproc_t: 0,
    rproc_t: 0,
    term_rx: 0,
    term_reason: 0,
    handed: 0,
    acked: 0,
    term_seq: 0,
    term_out: 0,
    ctrl: [[0; 24]; 4],
    ctrl_len: [0; 4],
    ctrl_rd: 0,
    ctrl_n: 0,
    ring: [0; 1024],
    wr: 0,
    rd: 0,
    off: 0,
    enc_rx: 0,
    enc_tx: 0,
    tx_paused: 0,
    ccm_rx: ble_ccm {
        key: [0; 16],
        iv: [0; 8],
        ctr: 0,
        ctr_hi: 0,
        dir: 0,
    },
    ccm_tx: ble_ccm {
        key: [0; 16],
        iv: [0; 8],
        ctr: 0,
        ctr_hi: 0,
        dir: 0,
    },
    rxbuf: [0; 255],
};

pub(super) unsafe fn ble_ll_init(addr: &[u8; 6], addr_random: u8) {
    bll = EMPTY;
    bll.addr = *addr;
    bll.addr_rand = u8::from(addr_random != 0);
    ble_ll_set_adv_data(&[], &[]);
}

fn ll_adv_pdu(pdu: &mut [u8; 39], header: u8, addr: &[u8; 6], data: &[u8]) -> u8 {
    // Legacy advertising has a 37-byte payload, including the address.
    let n = data.len().min(31);
    pdu[0] = header;
    pdu[1] = (6 + n) as u8;
    pdu[2..8].copy_from_slice(addr);
    pdu[8..8 + n].copy_from_slice(&data[..n]);
    (8 + n) as u8
}

pub(super) unsafe fn ll_adv_start() {
    let mut a: ble_hw_adv = ble_hw_adv {
        adv: core::ptr::null::<u8>(),
        adv_len: 0,
        scan_rsp: core::ptr::null::<u8>(),
        scan_rsp_len: 0,
        interval: 0,
        channels: 0,
    };
    a.adv = &raw mut bll.adv as *mut u8;
    a.adv_len = bll.adv_len;
    a.scan_rsp = &raw mut bll.sr as *mut u8;
    a.scan_rsp_len = bll.sr_len;
    a.interval = 160;
    a.channels = 7;
    bll.state = LL_ADV as u8;
    ble_hw_adv_start(&raw mut a);
}

pub(super) unsafe fn ble_ll_set_adv_data(ad: &[u8], sr: &[u8]) {
    let address = bll.addr;
    let tx_add = bll.addr_rand << 6;
    bll.adv_len = ll_adv_pdu(&mut *(&raw mut bll.adv), tx_add, &address, ad);
    bll.sr_len = ll_adv_pdu(&mut *(&raw mut bll.sr), 4 | tx_add, &address, sr);
    if bll.state == LL_ADV as u8 {
        ll_adv_start();
    }
}

pub(super) unsafe fn ble_ll_connected() -> i32 {
    return (bll.state as i32 == LL_CONN as i32) as i32;
}

pub(super) unsafe fn ble_ll_interval() -> u16 {
    return (if bll.state as i32 == LL_CONN as i32 {
        bll.interval as i32
    } else {
        0i32
    }) as u16;
}

pub(super) unsafe fn ble_ll_addrs(own: &mut [u8; 6], peer: &mut [u8; 6]) -> u8 {
    *own = bll.addr;
    *peer = bll.peer;
    bll.addr_rand | (bll.peer_rand << 1)
}

pub(super) unsafe fn ble_ll_encrypted() -> i32 {
    return (bll.state as i32 == LL_CONN as i32 && bll.enc_tx != 0) as i32;
}

pub(super) unsafe fn ble_ll_encryption_support() -> Option<bool> {
    // Bluetooth Core, Vol 6, Part B, sections 4.6 and 5.1.4. Bit 0 of
    // the response is shared LE Encryption support. A peer request
    // carries its own bit, so the caller must also enable it locally.
    if bll.state == LL_CONN as u8 {
        bll.features.supports(1)
    } else {
        None
    }
}

pub(super) unsafe fn ll_close_by(reason: u8, by: u8) {
    ble_hw_time_us();
    ble_hw_conn_stop();
    bll.state = LL_OFF as u8;
    ble_host_disconnected(reason);
    ll_idle();
}

unsafe fn ll_close(reason: u8) {
    ll_close_by(reason, BDC_PROTOCOL as u8);
}

pub(super) unsafe fn ll_idle() {
    if bll.enabled != 0 && bll.scan_want != 0 {
        ll_scan_start();
        return;
    }
    if bll.enabled != 0 {
        ll_adv_start();
    }
}

pub(super) unsafe fn ble_ll_enable(on: i32) {
    bll.enabled = (if on != 0 { 1u32 } else { 0u32 }) as u8;
    if on != 0 && bll.state as i32 == LL_OFF as i32 {
        ll_idle();
    } else if on == 0 && bll.state as i32 == LL_ADV as i32 {
        ble_hw_adv_stop();
        bll.state = LL_OFF as u8;
    } else if on == 0 && bll.state as i32 == LL_SCAN as i32 {
        ble_hw_scan_stop();
        bll.state = LL_OFF as u8;
    } else if on == 0 && bll.state as i32 == LL_INIT as i32 {
        ble_hw_init_stop();
        bll.state = LL_OFF as u8;
    } else if on == 0 && bll.state as i32 == LL_CONN as i32 {
        ble_ll_disconnect(BLE_ERR_REMOTE_USER as u8);
    }
}

pub(super) fn ll_params_ok(interval: u32, latency: u32, timeout: u32) -> i32 {
    // The supervision timeout (10 ms units) must exceed two full gaps
    // between attended events. Each gap spans latency + 1 intervals of
    // 1.25 ms units, giving timeout * 10 > 2 * (latency + 1) * interval * 1.25.
    // Divide by 2.5 to compare in integer units (Core, Vol 6, Part B, 4.5.2).
    i32::from(
        (6..=3200).contains(&interval)
            && (10..=3200).contains(&timeout)
            && latency <= 499
            && timeout * 4 > (latency + 1) * interval,
    )
}

// CONNECT_IND contains two addresses followed by 22 octets of LLData
// (Bluetooth Core, Vol 6, Part B, section 2.3.3.1). Decode from octets
// so the 24-bit CRC seed and unaligned fields do not require pointer casts.
fn connection_request(
    pdu: &[u8],
    addr: &[u8; 6],
    random: u8,
) -> Option<(ble_hw_conn, [u8; 6], u8)> {
    let p = pdu.first_chunk::<36>()?;
    if p[0] & 0x0f != 5 || p[1] != 34 || p[0] >> 7 != random || p[8..14] != *addr {
        return None;
    }
    let peer = [p[2], p[3], p[4], p[5], p[6], p[7]];
    let c = ble_hw_conn {
        aa: u32::from_le_bytes([p[14], p[15], p[16], p[17]]),
        crc_init: u32::from_le_bytes([p[18], p[19], p[20], 0]),
        win_size: p[21],
        win_offset: u16::from_le_bytes([p[22], p[23]]),
        interval: u16::from_le_bytes([p[24], p[25]]),
        latency: u16::from_le_bytes([p[26], p[27]]),
        timeout: u16::from_le_bytes([p[28], p[29]]),
        chm: [p[30], p[31], p[32], p[33], p[34] & 0x1f],
        hop: p[35] & 0x1f,
        sca: p[35] >> 5,
    };
    let mut map = ble_chmap {
        used: [0; 37],
        n: 0,
    };
    if ll_params_ok(c.interval.into(), c.latency.into(), c.timeout.into()) == 0
        || !(1..=8).contains(&c.win_size)
        || u16::from(c.win_size) >= c.interval
        || c.win_offset > c.interval
        || !(5..=16).contains(&c.hop)
        || ble_chmap_set(&mut map, &c.chm) == 0
        || c.aa == 0x8e89_bed6
    {
        return None;
    }
    Some((c, peer, (p[0] >> 6) & 1))
}

pub(super) unsafe fn ll_conn_begin(c: &ble_hw_conn, peer: &[u8; 6], peer_rand: u8, central: u8) {
    // Keep the local identity, advertising configuration, and scan policy.
    // Reset the per-connection fields without borrowing the entire radio
    // state or clearing the 1 KiB ring. Equal cursors discard old packets.
    bll.established = 0;
    bll.peer_len = [0; 4];
    bll.features = FeatureExchange::Pending;
    bll.ver_sent = 0;
    bll.len_done = 0;
    bll.upd_pending = 0;
    bll.chm_pending = 0;
    bll.upd = EMPTY.upd;
    bll.new_chm = [0; 5];
    bll.chm_instant = 0;
    bll.lproc = P_NONE as u8;
    bll.rproc = P_NONE as u8;
    bll.lproc_t = 0;
    bll.rproc_t = 0;
    bll.term_rx = 0;
    bll.term_reason = 0;
    bll.handed = 0;
    bll.acked = 0;
    bll.term_seq = 0;
    bll.term_out = 0;
    bll.ctrl = EMPTY.ctrl;
    bll.ctrl_len = [0; 4];
    bll.ctrl_rd = 0;
    bll.ctrl_n = 0;
    bll.off = 0;
    bll.rd = 0;
    bll.wr = 0;
    bll.tx_paused = 0;
    bll.enc_tx = 0;
    bll.enc_rx = 0;
    bll.chm = c.chm;
    bll.peer = *peer;
    bll.peer_rand = peer_rand;
    bll.central = central;
    bll.interval = c.interval;
    bll.timeout = c.timeout;
    bll.win_size = c.win_size;
    bll.win_offset = c.win_offset;
    bll.last_evt = 0xffff;
    bll.max_rx = 27;
    bll.max_tx = bll.max_rx;
    bll.state = LL_CONN as u8;
    bll.t_rx = ble_hw_time_us();
    bll.t_start = bll.t_rx;
}

pub(super) unsafe fn ble_ll_hw_connect_ind(pdu: &[u8]) -> i32 {
    if bll.state != LL_ADV as u8 {
        return 0;
    }
    let Some((mut conn, peer, random)) = connection_request(pdu, &{ bll.addr }, bll.addr_rand)
    else {
        return 0;
    };
    ll_conn_begin(&conn, &peer, random, 0);
    conn.latency = 0;
    ble_hw_conn_start(&conn);
    ble_host_connected();
    1
}

pub(super) unsafe fn ll_ctrl(op: u8, data: &[u8]) -> i32 {
    if bll.ctrl_n >= 4 || data.len() > 23 {
        return 0;
    }
    let i = usize::from((bll.ctrl_rd + bll.ctrl_n) % 4);
    let slot = &mut *(&raw mut bll.ctrl[i]);
    slot[0] = op;
    slot[1..1 + data.len()].copy_from_slice(data);
    bll.ctrl_len[i] = (1 + data.len()) as u8;
    bll.ctrl_n += 1;
    ble_hw_tx_kick();
    1
}

pub(super) unsafe fn ll_unknown(op: u8) {
    ll_ctrl(LL_UNKNOWN_RSP as u8, &[op]);
}

pub(super) unsafe fn ll_reject(op: u8, err: u8) {
    if bll.features.supports(1 << 2) == Some(true) {
        ll_ctrl(LL_REJECT_EXT_IND as u8, &[op, err]);
    } else {
        ll_ctrl(LL_REJECT_IND as u8, &[err]);
    }
}

pub(super) unsafe fn ble_ll_tx_room() -> u32 {
    let used: u32 = bll.wr.wrapping_sub(bll.rd);
    if bll.state as i32 != LL_CONN as i32 || used.wrapping_add(4) >= 1024 {
        return 0;
    }
    return 1024u32.wrapping_sub(used).wrapping_sub(4);
}

fn enqueue(ring: &mut [u8; 1024], mut wr: u32, cid: u16, data: &[u8]) -> u32 {
    // The L2CAP length excludes its four-byte header. Advance the free
    // running counter even when the physical index wraps within the header.
    let [lo, hi] = (data.len() as u16).to_le_bytes();
    let [a, b] = cid.to_le_bytes();
    for byte in [lo, hi, a, b].into_iter().chain(data.iter().copied()) {
        ring[(wr & 1023) as usize] = byte;
        wr = wr.wrapping_add(1);
    }
    wr
}

pub(super) unsafe fn ble_ll_send(cid: u16, data: &[u8]) -> i32 {
    if data.len() > ble_ll_tx_room() as usize || bll.lproc == P_TERM as u8 {
        return 0;
    }
    bll.wr = enqueue(&mut *(&raw mut bll.ring), bll.wr, cid, data);
    ble_hw_tx_kick();
    1
}

unsafe fn ll_head_len() -> u32 {
    let lo = bll.ring[(bll.rd & 1023) as usize];
    let hi = bll.ring[(bll.rd.wrapping_add(1) & 1023) as usize];
    4 + u32::from(u16::from_le_bytes([lo, hi]))
}

unsafe fn ll_data_ready() -> bool {
    bll.tx_paused == 0 && bll.rd != bll.wr
}

pub(super) unsafe fn ble_ll_hw_tx(pdu: &mut [u8; 257]) -> u16 {
    if bll.state != LL_CONN as u8 {
        return 0;
    }
    let mut n;
    if bll.ctrl_n != 0 {
        let i = usize::from(bll.ctrl_rd);
        n = usize::from(bll.ctrl_len[i]);
        pdu[0] = 3;
        let slot = &*(&raw const bll.ctrl[i]);
        pdu[2..2 + n].copy_from_slice(&slot[..n]);
        if pdu[2] == LL_TERMINATE_IND as u8 {
            bll.term_seq = bll.handed.wrapping_add(1);
            bll.term_out = 1;
        }
        bll.ctrl_rd = (bll.ctrl_rd + 1) % 4;
        bll.ctrl_n -= 1;
    } else if ll_data_ready() {
        // The first fragment carries the L2CAP header. Keep rd on that
        // header until all fragments of this frame have been submitted.
        let total = ll_head_len();
        n = (total - bll.off).min(u32::from(bll.max_tx)) as usize;
        pdu[0] = if bll.off == 0 { 2 } else { 1 };
        let start = bll.rd.wrapping_add(bll.off);
        for (i, byte) in pdu[2..2 + n].iter_mut().enumerate() {
            *byte = bll.ring[(start.wrapping_add(i as u32) & 1023) as usize];
        }
        bll.off += n as u32;
        if bll.off == total {
            bll.rd = bll.rd.wrapping_add(total);
            bll.off = 0;
        }
    } else {
        return 0;
    }
    if bll.ctrl_n != 0 || ll_data_ready() {
        pdu[0] |= 0x10;
    }
    if bll.enc_tx != 0 {
        n += 4;
        if !ble_ccm_encrypt(&mut *(&raw mut bll.ccm_tx), pdu[0], &mut pdu[2..2 + n]) {
            return 0;
        }
    }
    pdu[1] = n as u8;
    bll.handed = bll.handed.wrapping_add(1);
    (2 + n) as u16
}

pub(super) unsafe fn ble_ll_hw_tx_pending() -> i32 {
    return (bll.state as i32 == LL_CONN as i32 && (bll.ctrl_n != 0 || ll_data_ready())) as i32;
}

pub(super) unsafe fn ble_ll_hw_tx_acked() {
    if bll.state as i32 != LL_CONN as i32 || bll.acked as i32 == bll.handed as i32 {
        return;
    }
    bll.acked = bll.acked.wrapping_add(1);
    if bll.term_out != 0 && bll.acked as i32 == bll.term_seq as i32 {
        ll_close_by(BLE_ERR_LOCAL_HOST as u8, BDC_LOCAL as u8);
    }
}

pub(super) unsafe fn ble_ll_disconnect(reason: u8) {
    if bll.state as i32 != LL_CONN as i32 || bll.lproc as i32 == P_TERM as i32 {
        return;
    }
    bll.ctrl_n = 0;
    bll.rd = bll.wr;
    bll.off = 0;
    bll.lproc = P_TERM as u8;
    bll.lproc_t = ble_hw_time_us();
    ll_ctrl(LL_TERMINATE_IND as u8, &[reason]);
}

// On LE 1M, each octet takes 8 us. Preamble, access address, header,
// MIC, and CRC add 1 + 4 + 2 + 4 + 3 = 14 octets to an encrypted packet.
// The original stack floors both peer limits at the default 27 octets.
fn length_limit(octets: u16, time_us: u16) -> u8 {
    let by_time = (time_us / 8).saturating_sub(14);
    octets.min(by_time).clamp(27, 251) as u8
}

unsafe fn ll_lengths(d: &[u8]) {
    let [a, b, c, d, e, f, g, h] = *d else {
        return;
    };
    let limits = [[a, b], [c, d], [e, f], [g, h]].map(u16::from_le_bytes);
    bll.peer_len = limits;
    // The peer's receive limits bound our transmissions and vice versa.
    bll.max_tx = length_limit(limits[0], limits[1]);
    bll.max_rx = length_limit(limits[2], limits[3]);
    bll.len_done = 1;
    ble_hw_set_lengths(bll.max_tx, bll.max_rx);
}

pub(super) fn ll_our_lengths(d: &mut [u8; 8]) {
    let [lo, hi] = ((251_u16 + 14) * 8).to_le_bytes();
    *d = [251, 0, lo, hi, 251, 0, lo, hi];
}

unsafe fn our_features() -> u8 {
    // Bits 0 (encryption) and 4 (ping) depend on pairing policy.
    if fm1_ble_pairing_allowed() != 0 {
        0x3f
    } else {
        0x2e
    }
}

pub(super) unsafe fn ll_features(op: u8, peer: u8) {
    bll.features = FeatureExchange::Received(peer);
    if op != 0 {
        let mut features = [0; 8];
        features[0] = our_features() & peer;
        ll_ctrl(op, &features);
    }
}

pub(super) unsafe fn ll_version_send() -> i32 {
    if bll.ver_sent != 0 {
        return 0;
    }
    bll.ver_sent = ll_ctrl(LL_VERSION_IND as u8, &[9, 0xff, 0xff, 1, 0]) as u8;
    i32::from(bll.ver_sent)
}

unsafe fn ll_instant_ok(instant: u16) -> i32 {
    return (((instant as i32 - (bll.last_evt as u32).wrapping_add(1) as u16 as i32) as u16 as u32)
        < 32767) as i32;
}

pub(super) unsafe fn ll_rx_ctrl(p: &[u8]) {
    // Complete PDU lengths, including the opcode. Validate once before
    // indexing the fields in either role's opcode handlers.
    const LEN: [u8; 26] = [
        12, 8, 2, 23, 13, 1, 1, 2, 9, 9, 1, 1, 6, 2, 9, 24, 24, 3, 1, 1, 9, 9, 3, 3, 5, 3,
    ];
    let Some(&op) = p.first() else {
        return;
    };
    if LEN.get(usize::from(op)).copied().map(usize::from) != Some(p.len()) {
        ll_unknown(op);
        return;
    }
    let word = |i: usize| u16::from_le_bytes([p[i], p[i + 1]]);
    if (op as i32 == LL_ENC_RSP as i32
        || op as i32 == LL_START_ENC_REQ as i32
        || op as i32 == LL_START_ENC_RSP as i32
        || op as i32 == LL_PAUSE_ENC_RSP as i32)
        && fm1_ble_pairing_allowed() == 0
    {
        ll_unknown(op);
        return;
    }
    if bll.central != 0 && llc_rx_ctrl(op, p) != 0 {
        return;
    }
    match op as i32 {
        0 => {
            let instant: u16 = word(10);
            if ll_instant_ok(instant) == 0 {
                ll_close(BLE_ERR_INSTANT_PASSED as u8);
                return;
            }
            bll.upd.win_size = p[1];
            bll.upd.win_offset = word(2);
            bll.upd.interval = word(4);
            bll.upd.latency = 0;
            bll.upd.timeout = word(8);
            bll.upd.instant = instant;
            if ll_params_ok(
                bll.upd.interval as u32,
                word(6) as u32,
                bll.upd.timeout as u32,
            ) == 0
            {
                ll_close(BLE_ERR_INVALID_LL_PARAMS as u8);
                return;
            }
            bll.upd_pending = 1;
            ble_hw_conn_update(&raw mut bll.upd);
            if bll.rproc as i32 == P_UPD as i32 {
                bll.rproc = P_NONE as u8;
            }
            return;
        }
        1 => {
            let mut m: ble_chmap = ble_chmap {
                used: [0; 37],
                n: 0,
            };
            let instant_0: u16 = word(6);
            if ll_instant_ok(instant_0) == 0 {
                ll_close(BLE_ERR_INSTANT_PASSED as u8);
                return;
            }
            bll.new_chm = [p[1], p[2], p[3], p[4], p[5] & 0x1f];
            if ble_chmap_set(&mut m, &{ bll.new_chm }) == 0 {
                ll_close(BLE_ERR_INVALID_LL_PARAMS as u8);
                return;
            }
            bll.chm_instant = instant_0;
            bll.chm_pending = 1;
            ble_hw_chmap_update(&raw mut bll.new_chm as *const u8, instant_0);
            return;
        }
        2 => {
            bll.term_rx = 1;
            bll.term_reason = p[1];
            return;
        }
        8 => {
            ll_features(LL_FEATURE_RSP as u8, p[1]);
            return;
        }
        9 => {
            ll_features(0, p[1]);
            if bll.lproc as i32 == P_FEAT as i32 {
                bll.lproc = P_NONE as u8;
            }
            return;
        }
        12 => {
            if bll.lproc as i32 == P_VER as i32 {
                bll.lproc = P_NONE as u8;
            }
            ll_version_send();
            return;
        }
        18 => {
            ll_ctrl(LL_PING_RSP as u8, &[]);
            return;
        }
        20 => {
            ll_lengths(&p[1..]);
            let mut d = [0; 8];
            ll_our_lengths(&mut d);
            ll_ctrl(LL_LENGTH_RSP as u8, &d);
            return;
        }
        21 => {
            ll_lengths(&p[1..]);
            if bll.lproc as i32 == P_LEN as i32 {
                bll.lproc = P_NONE as u8;
            }
            return;
        }
        22 => {
            ll_ctrl(LL_PHY_RSP as u8, &[1, 1]);
            bll.rproc = P_PHY as u8;
            bll.rproc_t = ble_hw_time_us();
            return;
        }
        24 => {
            if bll.rproc as i32 == P_PHY as i32 {
                bll.rproc = P_NONE as u8;
            }
            if (p[1] as i32 | p[2] as i32) as u32 & !1u32 != 0 {
                ll_close(BLE_ERR_UNSUPP_REMOTE as u8);
            }
            return;
        }
        15 => {
            if ll_params_ok(word(3) as u32, word(5) as u32, word(7) as u32) == 0
                || word(1) as i32 > word(3) as i32
                || (word(1) as u32) < 6
            {
                ll_reject(op, BLE_ERR_INVALID_LL_PARAMS as u8);
                return;
            }
            if ble_host_audio() != 0 && (word(3) as u32) < 24 {
                ll_reject(op, BLE_ERR_UNACCEPT_PARAMS as u8);
                return;
            }
            ll_ctrl(LL_CONNECTION_PARAM_RSP as u8, &p[1..]);
            bll.rproc = P_UPD as u8;
            bll.rproc_t = ble_hw_time_us();
            return;
        }
        7 | 13 | 17 => {
            // A legacy reject omits the rejected opcode. Only associate it
            // with feature exchange while that procedure is outstanding.
            let feature_rejected = match u32::from(op) {
                LL_REJECT_IND => bll.lproc == P_FEAT as u8,
                _ => matches!(u32::from(p[1]), LL_FEATURE_REQ | LL_PERIPHERAL_FEATURE_REQ),
            };
            if feature_rejected && bll.features.pending() {
                bll.features = FeatureExchange::Unavailable;
            }
            if bll.lproc as i32 == P_FEAT as i32 || bll.lproc as i32 == P_LEN as i32 {
                bll.lproc = P_NONE as u8;
            }
            if op as i32 == LL_UNKNOWN_RSP as i32 && p[1] as i32 == LL_LENGTH_REQ as i32 {
                bll.len_done = 1;
            }
            return;
        }
        3 => {
            if fm1_ble_pairing_allowed() == 0 {
                ll_reject(op, BLE_ERR_UNSUPP_REMOTE as u8);
                return;
            }
            bll.tx_paused = 1;
            let mut response = [0; 12];
            ble_hw_rand(&mut response);
            ll_ctrl(LL_ENC_RSP as u8, &response);
            let rand = [p[1], p[2], p[3], p[4], p[5], p[6], p[7], p[8]];
            let mut ltk = [0; 16];
            if ble_host_ltk(&rand, word(9), &mut ltk) == 0 {
                bll.tx_paused = 0;
                ll_reject(op, BLE_ERR_PIN_KEY_MISSING as u8);
                return;
            }
            // The central sends the low half of the session key diversifier.
            // Convert the complete SKD and LTK from wire order to AES order.
            let mut skd = [0; 16];
            skd[..8].copy_from_slice(&p[11..19]);
            skd[8..].copy_from_slice(&response[..8]);
            skd.reverse();
            ltk.reverse();
            bll.ccm_rx.key = ble_aes128(&ltk, &skd);
            bll.ccm_rx.iv = [
                p[19],
                p[20],
                p[21],
                p[22],
                response[8],
                response[9],
                response[10],
                response[11],
            ];
            bll.ccm_rx.ctr = 0;
            bll.ccm_rx.ctr_hi = 0;
            bll.ccm_tx = bll.ccm_rx;
            bll.ccm_rx.dir = 1;
            bll.ccm_tx.dir = 0;
            ll_ctrl(LL_START_ENC_REQ as u8, &[]);
            bll.enc_rx = 1;
            bll.rproc = P_ENC as u8;
            bll.rproc_t = ble_hw_time_us();
            return;
        }
        6 => {
            if bll.rproc as i32 != P_ENC as i32 || bll.enc_rx == 0 {
                return;
            }
            bll.enc_tx = 1;
            ll_ctrl(LL_START_ENC_RSP as u8, &[]);
            bll.tx_paused = 0;
            bll.rproc = P_NONE as u8;
            ble_host_encrypted();
            return;
        }
        _ => {
            ll_unknown(op);
            return;
        }
    };
}

pub(super) unsafe fn ble_ll_hw_rx(pdu: &[u8]) {
    let &[header, length, ref body @ ..] = pdu else {
        return;
    };
    let Some(mut payload) = body.get(..usize::from(length)) else {
        return;
    };
    if bll.state != LL_CONN as u8 {
        return;
    }
    bll.established = 1;
    if bll.enc_rx != 0 && !payload.is_empty() {
        // The radio owns the input buffer. Only the receive path borrows
        // this scratch space, and it consumes the plaintext synchronously.
        let rxbuf = &mut *(&raw mut bll.rxbuf);
        let packet = &mut rxbuf[..payload.len()];
        packet.copy_from_slice(payload);
        if !ble_ccm_decrypt(&mut *(&raw mut bll.ccm_rx), header, packet) {
            ll_close(BLE_ERR_MIC_FAILURE as u8);
            return;
        }
        payload = &packet[..packet.len() - 4];
    }
    if payload.len() > 251 {
        return;
    }
    match header & 3 {
        3 => ll_rx_ctrl(payload),
        id @ (1 | 2) if !payload.is_empty() && bll.lproc != P_TERM as u8 => {
            ble_host_rx(payload, id == 2)
        }
        _ => {}
    }
}

unsafe fn ll_start_procs(now: u32) {
    let mut d: [u8; 8] = [0; 8];
    if bll.lproc as i32 != P_NONE as i32 || bll.established == 0 {
        return;
    }
    if bll.central != 0 {
        llc_start_procs(now);
        return;
    }
    let elapsed = bll.last_evt.wrapping_add(1) >= 6;
    let length_supported = bll.features.supports(1 << 5) == Some(true);
    if bll.len_done == 0
        && (if bll.features.pending() {
            elapsed
        } else {
            length_supported
        })
    {
        ll_our_lengths(&mut d);
        if ll_ctrl(LL_LENGTH_REQ as u8, &d) != 0 {
            bll.lproc = P_LEN as u8;
            bll.lproc_t = now;
        }
    } else if bll.features.pending() && elapsed {
        d[0] = our_features();
        if ll_ctrl(LL_PERIPHERAL_FEATURE_REQ as u8, &d) != 0 {
            bll.lproc = P_FEAT as u8;
            bll.lproc_t = now;
        }
    }
}

pub(super) unsafe fn ble_ll_hw_event_end(counter: u16, rx_ok: u8) {
    let now: u32 = ble_hw_time_us();
    if bll.state as i32 != LL_CONN as i32 {
        return;
    }
    bll.last_evt = counter;
    if rx_ok != 0 {
        bll.t_rx = now;
        bll.established = 1;
    }
    if bll.term_rx != 0 {
        ll_close_by(bll.term_reason, BDC_PEER as u8);
        return;
    }
    if bll.upd_pending != 0 && ((counter as i32 - bll.upd.instant as i32) as u16 as u32) < 0x8000 {
        bll.upd_pending = 0;
        bll.interval = bll.upd.interval;
        bll.timeout = bll.upd.timeout;
        bll.t_rx = now;
        if bll.lproc as i32 == P_UPD as i32 {
            bll.lproc = P_NONE as u8;
        }
    }
    if bll.chm_pending != 0 && ((counter as i32 - bll.chm_instant as i32) as u16 as u32) < 0x8000 {
        bll.chm_pending = 0;
        bll.chm = bll.new_chm;
        if bll.lproc as i32 == P_UPD as i32 {
            bll.lproc = P_NONE as u8;
        }
    }
    if bll.established == 0 {
        if now.wrapping_sub(bll.t_start)
            > 1u32
                .wrapping_add(bll.win_offset as u32)
                .wrapping_add(bll.win_size as u32)
                .wrapping_add(6u32.wrapping_mul(bll.interval as u32))
                .wrapping_mul(1250)
        {
            ll_close_by(BLE_ERR_CONN_FAILED as u8, BDC_ESTABLISH as u8);
            return;
        }
    } else if now.wrapping_sub(bll.t_rx) > (bll.timeout as u32).wrapping_mul(10000) {
        ll_close_by(BLE_ERR_CONN_TIMEOUT as u8, BDC_SUPERVISION as u8);
        return;
    }
    if bll.lproc as i32 == P_TERM as i32
        && now.wrapping_sub(bll.lproc_t) > (bll.timeout as u32).wrapping_mul(10000)
    {
        ll_close_by(BLE_ERR_LOCAL_HOST as u8, BDC_TERM_UNACKED as u8);
        return;
    }
    if bll.lproc as i32 != P_NONE as i32
        && bll.lproc as i32 != P_TERM as i32
        && now.wrapping_sub(bll.lproc_t) > 40000000
        || bll.rproc as i32 != P_NONE as i32 && now.wrapping_sub(bll.rproc_t) > 40000000
    {
        ll_close_by(BLE_ERR_LL_RSP_TIMEOUT as u8, BDC_PROC_TIMEOUT as u8);
        return;
    }
    ll_start_procs(now);
    if bll.lproc as i32 != P_TERM as i32 {
        ble_host_event();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connection_fields_can_start_at_odd_offsets() {
        let mut bytes = [0; 37];
        let p = &mut bytes[1..];
        p[..8].copy_from_slice(&[0xc5, 34, 1, 2, 3, 4, 5, 6]);
        p[14..].copy_from_slice(&[
            0x6b, 0x4a, 0x65, 0x50, 0x12, 0x34, 0x56, 2, 1, 0, 24, 0, 0, 0, 100, 0, 3, 0, 0, 0,
            0xe0, 0x45,
        ]);
        for n in 0..36 {
            assert!(connection_request(&p[..n], &[0; 6], 1).is_none());
        }
        let (conn, peer, kind) = connection_request(p, &[0; 6], 1).expect("valid CONNECT_IND");
        assert_eq!(peer, [1, 2, 3, 4, 5, 6]);
        assert_eq!(kind, 1);
        assert_eq!(conn.aa, 0x5065_4a6b);
        assert_eq!(conn.crc_init, 0x56_3412);
        assert_eq!(conn.interval, 24);
        assert_eq!(conn.chm, [3, 0, 0, 0, 0]);
        assert_eq!((conn.hop, conn.sca), (5, 2));
        p[30] = 1;
        assert!(connection_request(p, &[0; 6], 1).is_none());
    }

    #[test]
    fn l2cap_header_wraps_with_the_write_counter() {
        let mut ring = [0; 1024];
        let end = enqueue(&mut ring, u32::MAX, 0x1234, &[5, 6]);
        assert_eq!(ring[1023], 2);
        assert_eq!(&ring[..5], &[0, 0x34, 0x12, 5, 6]);
        assert_eq!(end, 5);
    }

    #[test]
    fn peer_airtime_and_octet_limits_both_apply() {
        assert_eq!(length_limit(251, 0), 27);
        assert_eq!(length_limit(251, 335), 27);
        assert_eq!(length_limit(251, 336), 28);
        assert_eq!(length_limit(120, 2120), 120);
        assert_eq!(length_limit(u16::MAX, u16::MAX), 251);
    }
}

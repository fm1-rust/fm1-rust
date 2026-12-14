// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Link layer state, control procedures, and the transmit and receive paths.

use super::crypto::{BleSession, ble_aes128};
use super::prim::{ble_chmap, ble_chmap_set};
use crate::{Connection, ConnectionUpdate};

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
    pub(super) upd: ConnectionUpdate,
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
    pub(super) session: Option<BleSession>,
}
const P_TERM: u32 = 3;
pub(super) const LL_CONN: u32 = 2;
pub(super) const LL_OFF: u32 = 0;
pub(super) const LL_INIT: u32 = 4;
pub(super) const LL_SCAN: u32 = 3;
pub(super) const P_UPD: u32 = 4;
pub(super) const P_NONE: u32 = 0;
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

pub(super) const EMPTY: LinkState = LinkState {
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
    upd: ConnectionUpdate {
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
    session: None,
};

fn ll_adv_pdu(pdu: &mut [u8; 39], header: u8, addr: &[u8; 6], data: &[u8]) -> u8 {
    // Legacy advertising has a 37-byte payload, including the address.
    let n = data.len().min(31);
    pdu[0] = header;
    pdu[1] = (6 + n) as u8;
    pdu[2..8].copy_from_slice(addr);
    pdu[8..8 + n].copy_from_slice(&data[..n]);
    (8 + n) as u8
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
fn connection_request(pdu: &[u8], addr: &[u8; 6], random: u8) -> Option<(Connection, [u8; 6], u8)> {
    let p = pdu.first_chunk::<36>()?;
    if p[0] & 0x0f != 5 || p[1] != 34 || p[0] >> 7 != random || p[8..14] != *addr {
        return None;
    }
    let peer = [p[2], p[3], p[4], p[5], p[6], p[7]];
    let c = Connection {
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

// On LE 1M, each octet takes 8 us. Preamble, access address, header,
// MIC, and CRC add 1 + 4 + 2 + 4 + 3 = 14 octets to an encrypted packet.
// The original stack floors both peer limits at the default 27 octets.
fn length_limit(octets: u16, time_us: u16) -> u8 {
    let by_time = (time_us / 8).saturating_sub(14);
    octets.min(by_time).clamp(27, 251) as u8
}

pub(super) fn ll_our_lengths(d: &mut [u8; 8]) {
    let [lo, hi] = ((251_u16 + 14) * 8).to_le_bytes();
    *d = [251, 0, lo, hi, 251, 0, lo, hi];
}

impl LinkState {
    pub(super) fn tx_room(&self) -> u32 {
        if self.state != LL_CONN as u8 {
            return 0;
        }
        // The read and write cursors count bytes across ring wraps.
        // Reserve four bytes for the L2CAP header on the next packet.
        let used = self.wr.wrapping_sub(self.rd);
        (self.ring.len() as u32 - 4).saturating_sub(used)
    }

    // ATT and GATT can lend their own buffers while we mutate only the
    // transmit queue. The driver drains it at connection events.
    pub(super) fn send(&mut self, cid: u16, data: &[u8]) -> i32 {
        if data.len() > self.tx_room() as usize || self.lproc == P_TERM as u8 {
            return 0;
        }
        self.wr = enqueue(&mut self.ring, self.wr, cid, data);
        1
    }
}

impl super::Stack {
    pub(super) fn connected(&self) -> bool {
        self.link.state == LL_CONN as u8
    }

    pub(super) fn encrypted(&self) -> bool {
        self.connected() && self.link.enc_tx != 0
    }

    pub(super) fn encryption_support(&self) -> Option<bool> {
        // Bluetooth Core, Vol 6, Part B, sections 4.6 and 5.1.4. Bit 0 of
        // the response is shared LE Encryption support. A peer request
        // carries its own bit, so the caller must also enable it locally.
        if self.connected() {
            self.link.features.supports(1)
        } else {
            None
        }
    }
}

impl<R: crate::Radio> super::Session<'_, R> {
    pub(super) fn ble_ll_init(&mut self, addr: &[u8; 6], addr_random: u8) {
        self.state.link = EMPTY;
        self.state.link.addr = *addr;
        self.state.link.addr_rand = u8::from(addr_random != 0);
        self.ble_ll_set_adv_data(&[], &[]);
    }

    pub(super) fn ll_adv_start(&mut self) {
        // Legacy advertising uses 625 us units and a bit per primary
        // channel. Advertise every 100 ms on channels 37, 38, and 39.
        self.state.link.state = LL_ADV as u8;
        self.radio.adv_start(
            &self.state.link.adv,
            self.state.link.adv_len,
            &self.state.link.sr,
            self.state.link.sr_len,
            160,
            7,
        );
    }

    pub(super) fn ble_ll_set_adv_data(&mut self, ad: &[u8], sr: &[u8]) {
        let address = self.state.link.addr;
        let tx_add = self.state.link.addr_rand << 6;
        self.state.link.adv_len = ll_adv_pdu(&mut self.state.link.adv, tx_add, &address, ad);
        self.state.link.sr_len = ll_adv_pdu(&mut self.state.link.sr, 4 | tx_add, &address, sr);
        if self.state.link.state == LL_ADV as u8 {
            self.ll_adv_start();
        }
    }

    pub(super) fn ble_ll_interval(&self) -> u16 {
        if self.state.link.state == LL_CONN as u8 {
            self.state.link.interval
        } else {
            0
        }
    }

    pub(super) fn ble_ll_addrs(&self, own: &mut [u8; 6], peer: &mut [u8; 6]) -> u8 {
        *own = self.state.link.addr;
        *peer = self.state.link.peer;
        self.state.link.addr_rand | (self.state.link.peer_rand << 1)
    }

    pub(super) fn ll_close_by(&mut self, reason: u8, by: u8) {
        self.radio.time_us();
        self.radio.conn_stop();
        self.state.link.session = None;
        self.state.link.state = LL_OFF as u8;
        self.ble_host_disconnected(reason);
        self.ll_idle();
    }

    fn ll_close(&mut self, reason: u8) {
        self.ll_close_by(reason, BDC_PROTOCOL as u8);
    }

    pub(super) fn ll_idle(&mut self) {
        if self.state.link.enabled != 0 && self.state.link.scan_want != 0 {
            self.ll_scan_start();
            return;
        }
        if self.state.link.enabled != 0 {
            self.ll_adv_start();
        }
    }

    pub(super) fn ble_ll_enable(&mut self, on: i32) {
        self.state.link.enabled = u8::from(on != 0);
        if on != 0 {
            if self.state.link.state == LL_OFF as u8 {
                self.ll_idle();
            }
            return;
        }
        match u32::from(self.state.link.state) {
            LL_ADV => self.radio.adv_stop(),
            LL_SCAN => self.radio.scan_stop(),
            LL_INIT => self.radio.init_stop(),
            LL_CONN => return self.ble_ll_disconnect(BLE_ERR_REMOTE_USER as u8),
            _ => return,
        }
        self.state.link.state = LL_OFF as u8;
    }

    pub(super) fn ll_conn_begin(
        &mut self,
        c: &Connection,
        peer: &[u8; 6],
        peer_rand: u8,
        central: u8,
    ) {
        // Keep the local identity, advertising configuration, and scan policy.
        // Equal cursors discard old packets without clearing the 1 KiB ring.
        self.state.link.established = 0;
        self.state.link.peer_len = [0; 4];
        self.state.link.features = FeatureExchange::Pending;
        self.state.link.ver_sent = 0;
        self.state.link.len_done = 0;
        self.state.link.upd_pending = 0;
        self.state.link.chm_pending = 0;
        self.state.link.upd = EMPTY.upd;
        self.state.link.new_chm = [0; 5];
        self.state.link.chm_instant = 0;
        self.state.link.lproc = P_NONE as u8;
        self.state.link.rproc = P_NONE as u8;
        self.state.link.lproc_t = 0;
        self.state.link.rproc_t = 0;
        self.state.link.term_rx = 0;
        self.state.link.term_reason = 0;
        self.state.link.handed = 0;
        self.state.link.acked = 0;
        self.state.link.term_seq = 0;
        self.state.link.term_out = 0;
        self.state.link.ctrl = EMPTY.ctrl;
        self.state.link.ctrl_len = [0; 4];
        self.state.link.ctrl_rd = 0;
        self.state.link.ctrl_n = 0;
        self.state.link.off = 0;
        self.state.link.rd = 0;
        self.state.link.wr = 0;
        self.state.link.tx_paused = 0;
        self.state.link.enc_tx = 0;
        self.state.link.enc_rx = 0;
        self.state.link.chm = c.chm;
        self.state.link.peer = *peer;
        self.state.link.peer_rand = peer_rand;
        self.state.link.central = central;
        self.state.link.interval = c.interval;
        self.state.link.timeout = c.timeout;
        self.state.link.win_size = c.win_size;
        self.state.link.win_offset = c.win_offset;
        self.state.link.last_evt = 0xffff;
        self.state.link.max_rx = 27;
        self.state.link.max_tx = self.state.link.max_rx;
        self.state.link.state = LL_CONN as u8;
        self.state.link.t_rx = self.radio.time_us();
        self.state.link.t_start = self.state.link.t_rx;
    }

    pub(super) fn ble_ll_hw_connect_ind(&mut self, pdu: &[u8]) -> i32 {
        if self.state.link.state != LL_ADV as u8 {
            return 0;
        }
        let Some((mut conn, peer, random)) =
            connection_request(pdu, &self.state.link.addr, self.state.link.addr_rand)
        else {
            return 0;
        };
        self.ll_conn_begin(&conn, &peer, random, 0);
        conn.latency = 0;
        self.radio.conn_start(&conn);
        self.ble_host_connected();
        1
    }

    pub(super) fn ll_ctrl(&mut self, op: u8, data: &[u8]) -> i32 {
        if self.state.link.ctrl_n >= 4 || data.len() > 23 {
            return 0;
        }
        let i = usize::from((self.state.link.ctrl_rd + self.state.link.ctrl_n) % 4);
        let slot = &mut self.state.link.ctrl[i];
        slot[0] = op;
        slot[1..1 + data.len()].copy_from_slice(data);
        self.state.link.ctrl_len[i] = (1 + data.len()) as u8;
        self.state.link.ctrl_n += 1;
        1
    }

    pub(super) fn ll_unknown(&mut self, op: u8) {
        self.ll_ctrl(LL_UNKNOWN_RSP as u8, &[op]);
    }

    pub(super) fn ll_reject(&mut self, op: u8, err: u8) {
        if self.state.link.features.supports(1 << 2) == Some(true) {
            self.ll_ctrl(LL_REJECT_EXT_IND as u8, &[op, err]);
        } else {
            self.ll_ctrl(LL_REJECT_IND as u8, &[err]);
        }
    }

    pub(super) fn ble_ll_tx_room(&self) -> u32 {
        self.state.link.tx_room()
    }

    pub(super) fn ble_ll_send(&mut self, cid: u16, data: &[u8]) -> i32 {
        self.state.link.send(cid, data)
    }

    fn ll_head_len(&self) -> u32 {
        let lo = self.state.link.ring[(self.state.link.rd & 1023) as usize];
        let hi = self.state.link.ring[(self.state.link.rd.wrapping_add(1) & 1023) as usize];
        4 + u32::from(u16::from_le_bytes([lo, hi]))
    }

    fn ll_data_ready(&self) -> bool {
        self.state.link.tx_paused == 0 && self.state.link.rd != self.state.link.wr
    }

    pub(super) fn ble_ll_hw_tx(&mut self, pdu: &mut [u8; 257]) -> u16 {
        if self.state.link.state != LL_CONN as u8 {
            return 0;
        }
        let mut n;
        if self.state.link.ctrl_n != 0 {
            let i = usize::from(self.state.link.ctrl_rd);
            n = usize::from(self.state.link.ctrl_len[i]);
            pdu[0] = 3;
            let slot = &self.state.link.ctrl[i];
            pdu[2..2 + n].copy_from_slice(&slot[..n]);
            if pdu[2] == LL_TERMINATE_IND as u8 {
                self.state.link.term_seq = self.state.link.handed.wrapping_add(1);
                self.state.link.term_out = 1;
            }
            self.state.link.ctrl_rd = (self.state.link.ctrl_rd + 1) % 4;
            self.state.link.ctrl_n -= 1;
        } else if self.ll_data_ready() {
            // The first fragment carries the L2CAP header. Keep rd on that
            // header until all fragments of this frame have been submitted.
            let total = self.ll_head_len();
            n = (total - self.state.link.off).min(u32::from(self.state.link.max_tx)) as usize;
            pdu[0] = if self.state.link.off == 0 { 2 } else { 1 };
            let start = self.state.link.rd.wrapping_add(self.state.link.off);
            for (i, byte) in pdu[2..2 + n].iter_mut().enumerate() {
                *byte = self.state.link.ring[(start.wrapping_add(i as u32) & 1023) as usize];
            }
            self.state.link.off += n as u32;
            if self.state.link.off == total {
                self.state.link.rd = self.state.link.rd.wrapping_add(total);
                self.state.link.off = 0;
            }
        } else {
            return 0;
        }
        if self.state.link.ctrl_n != 0 || self.ll_data_ready() {
            pdu[0] |= 0x10;
        }
        if self.state.link.enc_tx != 0 {
            n += 4;
            let session = &mut self.state.link.session;
            if !session
                .as_mut()
                .is_some_and(|s| s.encrypt(pdu[0], &mut pdu[2..2 + n]))
            {
                return 0;
            }
        }
        pdu[1] = n as u8;
        self.state.link.handed = self.state.link.handed.wrapping_add(1);
        (2 + n) as u16
    }

    pub(super) fn ble_ll_hw_tx_pending(&self) -> i32 {
        i32::from(
            self.state.link.state == LL_CONN as u8
                && (self.state.link.ctrl_n != 0 || self.ll_data_ready()),
        )
    }

    pub(super) fn ble_ll_hw_tx_acked(&mut self) {
        if self.state.link.state != LL_CONN as u8 || self.state.link.acked == self.state.link.handed
        {
            return;
        }
        self.state.link.acked = self.state.link.acked.wrapping_add(1);
        if self.state.link.term_out != 0 && self.state.link.acked == self.state.link.term_seq {
            self.ll_close_by(BLE_ERR_LOCAL_HOST as u8, BDC_LOCAL as u8);
        }
    }

    pub(super) fn ble_ll_disconnect(&mut self, reason: u8) {
        if self.state.link.state != LL_CONN as u8 || self.state.link.lproc == P_TERM as u8 {
            return;
        }
        self.state.link.ctrl_n = 0;
        self.state.link.rd = self.state.link.wr;
        self.state.link.off = 0;
        self.state.link.lproc = P_TERM as u8;
        self.state.link.lproc_t = self.radio.time_us();
        self.ll_ctrl(LL_TERMINATE_IND as u8, &[reason]);
    }

    fn ll_lengths(&mut self, d: &[u8]) {
        let [a, b, c, d, e, f, g, h] = *d else {
            return;
        };
        let limits = [[a, b], [c, d], [e, f], [g, h]].map(u16::from_le_bytes);
        self.state.link.peer_len = limits;
        // The peer's receive limits bound our transmissions and vice versa.
        self.state.link.max_tx = length_limit(limits[0], limits[1]);
        self.state.link.max_rx = length_limit(limits[2], limits[3]);
        self.state.link.len_done = 1;
    }

    fn our_features(&self) -> u8 {
        // Bits 0 (encryption) and 4 (ping) depend on pairing policy.
        if self.pairing_allowed() != 0 {
            0x3f
        } else {
            0x2e
        }
    }

    pub(super) fn ll_features(&mut self, op: u8, peer: u8) {
        self.state.link.features = FeatureExchange::Received(peer);
        if op != 0 {
            let mut features = [0; 8];
            features[0] = self.our_features() & peer;
            self.ll_ctrl(op, &features);
        }
    }

    pub(super) fn ll_version_send(&mut self) -> i32 {
        if self.state.link.ver_sent != 0 {
            return 0;
        }
        self.state.link.ver_sent = self.ll_ctrl(LL_VERSION_IND as u8, &[9, 0xff, 0xff, 1, 0]) as u8;
        i32::from(self.state.link.ver_sent)
    }

    fn ll_instant_ok(&self, instant: u16) -> bool {
        let next_event = self.state.link.last_evt.wrapping_add(1);
        instant.wrapping_sub(next_event) < 32767
    }

    pub(super) fn ll_rx_ctrl(&mut self, p: &[u8]) {
        // Complete PDU lengths, including the opcode. Validate once before
        // indexing the fields in either role's opcode handlers.
        const LEN: [u8; 26] = [
            12, 8, 2, 23, 13, 1, 1, 2, 9, 9, 1, 1, 6, 2, 9, 24, 24, 3, 1, 1, 9, 9, 3, 3, 5, 3,
        ];
        let Some(&op) = p.first() else {
            return;
        };
        if LEN.get(usize::from(op)).copied().map(usize::from) != Some(p.len()) {
            self.ll_unknown(op);
            return;
        }
        let word = |i: usize| u16::from_le_bytes([p[i], p[i + 1]]);
        if matches!(
            u32::from(op),
            LL_ENC_RSP | LL_START_ENC_REQ | LL_START_ENC_RSP | LL_PAUSE_ENC_RSP
        ) && self.pairing_allowed() == 0
        {
            self.ll_unknown(op);
            return;
        }
        if self.state.link.central != 0 && self.llc_rx_ctrl(op, p) != 0 {
            return;
        }
        match u32::from(op) {
            LL_CONNECTION_UPDATE_IND => {
                let instant: u16 = word(10);
                if !self.ll_instant_ok(instant) {
                    self.ll_close(BLE_ERR_INSTANT_PASSED as u8);
                    return;
                }
                self.state.link.upd.win_size = p[1];
                self.state.link.upd.win_offset = word(2);
                self.state.link.upd.interval = word(4);
                self.state.link.upd.latency = 0;
                self.state.link.upd.timeout = word(8);
                self.state.link.upd.instant = instant;
                if ll_params_ok(
                    self.state.link.upd.interval as u32,
                    word(6) as u32,
                    self.state.link.upd.timeout as u32,
                ) == 0
                {
                    self.ll_close(BLE_ERR_INVALID_LL_PARAMS as u8);
                    return;
                }
                self.state.link.upd_pending = 1;
                self.radio.conn_update(&self.state.link.upd);
                if self.state.link.rproc == P_UPD as u8 {
                    self.state.link.rproc = P_NONE as u8;
                }
            }
            LL_CHANNEL_MAP_IND => {
                let mut m: ble_chmap = ble_chmap {
                    used: [0; 37],
                    n: 0,
                };
                let instant_0: u16 = word(6);
                if !self.ll_instant_ok(instant_0) {
                    self.ll_close(BLE_ERR_INSTANT_PASSED as u8);
                    return;
                }
                self.state.link.new_chm = [p[1], p[2], p[3], p[4], p[5] & 0x1f];
                if ble_chmap_set(&mut m, &self.state.link.new_chm) == 0 {
                    self.ll_close(BLE_ERR_INVALID_LL_PARAMS as u8);
                    return;
                }
                self.state.link.chm_instant = instant_0;
                self.state.link.chm_pending = 1;
                self.radio.chmap_update(&self.state.link.new_chm, instant_0);
            }
            LL_TERMINATE_IND => {
                self.state.link.term_rx = 1;
                self.state.link.term_reason = p[1];
            }
            LL_FEATURE_REQ => {
                self.ll_features(LL_FEATURE_RSP as u8, p[1]);
            }
            LL_FEATURE_RSP => {
                self.ll_features(0, p[1]);
                if self.state.link.lproc == P_FEAT as u8 {
                    self.state.link.lproc = P_NONE as u8;
                }
            }
            LL_VERSION_IND => {
                if self.state.link.lproc == P_VER as u8 {
                    self.state.link.lproc = P_NONE as u8;
                }
                self.ll_version_send();
            }
            LL_PING_REQ => {
                self.ll_ctrl(LL_PING_RSP as u8, &[]);
            }
            LL_LENGTH_REQ => {
                self.ll_lengths(&p[1..]);
                let mut d = [0; 8];
                ll_our_lengths(&mut d);
                self.ll_ctrl(LL_LENGTH_RSP as u8, &d);
            }
            LL_LENGTH_RSP => {
                self.ll_lengths(&p[1..]);
                if self.state.link.lproc == P_LEN as u8 {
                    self.state.link.lproc = P_NONE as u8;
                }
            }
            LL_PHY_REQ => {
                self.ll_ctrl(LL_PHY_RSP as u8, &[1, 1]);
                self.state.link.rproc = P_PHY as u8;
                self.state.link.rproc_t = self.radio.time_us();
            }
            LL_PHY_UPDATE_IND => {
                if self.state.link.rproc == P_PHY as u8 {
                    self.state.link.rproc = P_NONE as u8;
                }
                if (p[1] | p[2]) & !1 != 0 {
                    self.ll_close(BLE_ERR_UNSUPP_REMOTE as u8);
                }
            }
            LL_CONNECTION_PARAM_REQ => {
                if ll_params_ok(word(3) as u32, word(5) as u32, word(7) as u32) == 0
                    || word(1) > word(3)
                    || word(1) < 6
                {
                    self.ll_reject(op, BLE_ERR_INVALID_LL_PARAMS as u8);
                    return;
                }
                if self.ble_host_audio() != 0 && word(3) < 24 {
                    self.ll_reject(op, BLE_ERR_UNACCEPT_PARAMS as u8);
                    return;
                }
                self.ll_ctrl(LL_CONNECTION_PARAM_RSP as u8, &p[1..]);
                self.state.link.rproc = P_UPD as u8;
                self.state.link.rproc_t = self.radio.time_us();
            }
            LL_UNKNOWN_RSP | LL_REJECT_IND | LL_REJECT_EXT_IND => {
                // A legacy reject omits the rejected opcode. Only associate it
                // with feature exchange while that procedure is outstanding.
                let feature_rejected = match u32::from(op) {
                    LL_REJECT_IND => self.state.link.lproc == P_FEAT as u8,
                    _ => matches!(u32::from(p[1]), LL_FEATURE_REQ | LL_PERIPHERAL_FEATURE_REQ),
                };
                if feature_rejected && self.state.link.features.pending() {
                    self.state.link.features = FeatureExchange::Unavailable;
                }
                if matches!(u32::from(self.state.link.lproc), P_FEAT | P_LEN) {
                    self.state.link.lproc = P_NONE as u8;
                }
                if op == LL_UNKNOWN_RSP as u8 && p[1] == LL_LENGTH_REQ as u8 {
                    self.state.link.len_done = 1;
                }
            }
            LL_ENC_REQ => {
                if self.pairing_allowed() == 0 {
                    self.ll_reject(op, BLE_ERR_UNSUPP_REMOTE as u8);
                    return;
                }
                self.state.link.tx_paused = 1;
                let mut response = [0; 12];
                self.radio.rand(&mut response);
                self.ll_ctrl(LL_ENC_RSP as u8, &response);
                let rand = [p[1], p[2], p[3], p[4], p[5], p[6], p[7], p[8]];
                let mut ltk = [0; 16];
                if self.ble_host_ltk(&rand, word(9), &mut ltk) == 0 {
                    self.state.link.tx_paused = 0;
                    self.ll_reject(op, BLE_ERR_PIN_KEY_MISSING as u8);
                    return;
                }
                // The central sends the low half of the session key diversifier.
                // Convert the complete SKD and LTK from wire order to AES order.
                let mut skd = [0; 16];
                skd[..8].copy_from_slice(&p[11..19]);
                skd[8..].copy_from_slice(&response[..8]);
                skd.reverse();
                ltk.reverse();
                let key = ble_aes128(&ltk, &skd);
                let iv = [
                    p[19],
                    p[20],
                    p[21],
                    p[22],
                    response[8],
                    response[9],
                    response[10],
                    response[11],
                ];
                self.state.link.session = Some(BleSession::new(&key, iv, false));
                self.ll_ctrl(LL_START_ENC_REQ as u8, &[]);
                self.state.link.enc_rx = 1;
                self.state.link.rproc = P_ENC as u8;
                self.state.link.rproc_t = self.radio.time_us();
            }
            LL_START_ENC_RSP => {
                if self.state.link.rproc != P_ENC as u8 || self.state.link.enc_rx == 0 {
                    return;
                }
                self.state.link.enc_tx = 1;
                self.ll_ctrl(LL_START_ENC_RSP as u8, &[]);
                self.state.link.tx_paused = 0;
                self.state.link.rproc = P_NONE as u8;
                self.ble_host_encrypted();
            }
            _ => self.ll_unknown(op),
        }
    }

    pub(super) fn ble_ll_hw_rx(&mut self, pdu: &[u8], rxbuf: &mut [u8; 251]) {
        let &[header, length, ref body @ ..] = pdu else {
            return;
        };
        let Some(mut payload) = body.get(..usize::from(length)) else {
            return;
        };
        if self.state.link.state != LL_CONN as u8 {
            return;
        }
        self.state.link.established = 1;
        if self.state.link.enc_rx != 0 && !payload.is_empty() {
            // The radio owns the input buffer. Only the receive path borrows
            // this scratch space, and it consumes the plaintext synchronously.
            let plaintext = &mut rxbuf[..payload.len().saturating_sub(4)];
            let session = &mut self.state.link.session;
            if !session
                .as_mut()
                .is_some_and(|s| s.decrypt(header, payload, plaintext))
            {
                self.ll_close(BLE_ERR_MIC_FAILURE as u8);
                return;
            }
            payload = plaintext;
        }
        if payload.len() > 251 {
            return;
        }
        match header & 3 {
            3 => self.ll_rx_ctrl(payload),
            id @ (1 | 2) if !payload.is_empty() && self.state.link.lproc != P_TERM as u8 => {
                self.ble_host_rx(payload, id == 2)
            }
            _ => {}
        }
    }

    fn ll_start_procs(&mut self, now: u32) {
        let mut d: [u8; 8] = [0; 8];
        if self.state.link.lproc != P_NONE as u8 || self.state.link.established == 0 {
            return;
        }
        if self.state.link.central != 0 {
            self.llc_start_procs(now);
            return;
        }
        let elapsed = self.state.link.last_evt.wrapping_add(1) >= 6;
        let length_supported = self.state.link.features.supports(1 << 5) == Some(true);
        if self.state.link.len_done == 0
            && (if self.state.link.features.pending() {
                elapsed
            } else {
                length_supported
            })
        {
            ll_our_lengths(&mut d);
            if self.ll_ctrl(LL_LENGTH_REQ as u8, &d) != 0 {
                self.state.link.lproc = P_LEN as u8;
                self.state.link.lproc_t = now;
            }
        } else if self.state.link.features.pending() && elapsed {
            d[0] = self.our_features();
            if self.ll_ctrl(LL_PERIPHERAL_FEATURE_REQ as u8, &d) != 0 {
                self.state.link.lproc = P_FEAT as u8;
                self.state.link.lproc_t = now;
            }
        }
    }

    pub(super) fn ble_ll_hw_event_end(&mut self, counter: u16, rx_ok: u8) {
        let now = self.radio.time_us();
        if self.state.link.state != LL_CONN as u8 {
            return;
        }
        self.state.link.last_evt = counter;
        if rx_ok != 0 {
            self.state.link.t_rx = now;
            self.state.link.established = 1;
        }
        if self.state.link.term_rx != 0 {
            self.ll_close_by(self.state.link.term_reason, BDC_PEER as u8);
            return;
        }
        // Event counters are 16 bits. Interpret the lower half of the
        // modular difference as an instant that has arrived or passed.
        if self.state.link.upd_pending != 0
            && counter.wrapping_sub(self.state.link.upd.instant) < 0x8000
        {
            self.state.link.upd_pending = 0;
            self.state.link.interval = self.state.link.upd.interval;
            self.state.link.timeout = self.state.link.upd.timeout;
            self.state.link.t_rx = now;
            if self.state.link.lproc == P_UPD as u8 {
                self.state.link.lproc = P_NONE as u8;
            }
        }
        if self.state.link.chm_pending != 0
            && counter.wrapping_sub(self.state.link.chm_instant) < 0x8000
        {
            self.state.link.chm_pending = 0;
            self.state.link.chm = self.state.link.new_chm;
            if self.state.link.lproc == P_UPD as u8 {
                self.state.link.lproc = P_NONE as u8;
            }
        }
        if self.state.link.established == 0 {
            if now.wrapping_sub(self.state.link.t_start)
                > 1u32
                    .wrapping_add(self.state.link.win_offset as u32)
                    .wrapping_add(self.state.link.win_size as u32)
                    .wrapping_add(6u32.wrapping_mul(self.state.link.interval as u32))
                    .wrapping_mul(1250)
            {
                self.ll_close_by(BLE_ERR_CONN_FAILED as u8, BDC_ESTABLISH as u8);
                return;
            }
        } else if now.wrapping_sub(self.state.link.t_rx)
            > (self.state.link.timeout as u32).wrapping_mul(10000)
        {
            self.ll_close_by(BLE_ERR_CONN_TIMEOUT as u8, BDC_SUPERVISION as u8);
            return;
        }
        if self.state.link.lproc == P_TERM as u8
            && now.wrapping_sub(self.state.link.lproc_t)
                > (self.state.link.timeout as u32).wrapping_mul(10000)
        {
            self.ll_close_by(BLE_ERR_LOCAL_HOST as u8, BDC_TERM_UNACKED as u8);
            return;
        }
        if !matches!(u32::from(self.state.link.lproc), P_NONE | P_TERM)
            && now.wrapping_sub(self.state.link.lproc_t) > 40_000_000
            || self.state.link.rproc != P_NONE as u8
                && now.wrapping_sub(self.state.link.rproc_t) > 40_000_000
        {
            self.ll_close_by(BLE_ERR_LL_RSP_TIMEOUT as u8, BDC_PROC_TIMEOUT as u8);
            return;
        }
        self.ll_start_procs(now);
        if self.state.link.lproc != P_TERM as u8 {
            self.ble_host_event();
        }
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
    fn transmit_room_is_per_link_and_reserves_an_l2cap_header() {
        let mut first = EMPTY;
        let mut second = EMPTY;
        assert_eq!(first.tx_room(), 0);
        first.state = LL_CONN as u8;
        second.state = LL_CONN as u8;
        first.rd = u32::MAX;
        first.wr = enqueue(&mut first.ring, first.rd, 4, &[0; 1015]);
        assert_eq!(first.tx_room(), 1);
        first.wr = enqueue(&mut first.ring, first.wr, 4, &[0]);
        assert_eq!(first.tx_room(), 0);
        assert_eq!(second.tx_room(), 1020);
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

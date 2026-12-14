// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Link layer state, control procedures, and the transmit and receive paths.

mod tx;

use super::crypto::{BleSession, ble_aes128};
use super::prim::valid_channel_map;
use crate::{Connection, ConnectionUpdate};
use tx::{ControlQueue, DataQueue};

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

pub(super) const LL_PHY_UPDATE_IND: u8 = 24;
const LL_PHY_RSP: u8 = 23;
pub(super) const LL_PHY_REQ: u8 = 22;
const LL_LENGTH_RSP: u8 = 21;
pub(super) const LL_LENGTH_REQ: u8 = 20;
const LL_PING_RSP: u8 = 19;
const LL_PING_REQ: u8 = 18;
pub(super) const LL_REJECT_EXT_IND: u8 = 17;
pub(super) const LL_CONNECTION_PARAM_RSP: u8 = 16;
pub(super) const LL_CONNECTION_PARAM_REQ: u8 = 15;
pub(super) const LL_PERIPHERAL_FEATURE_REQ: u8 = 14;
pub(super) const LL_REJECT_IND: u8 = 13;
const LL_VERSION_IND: u8 = 12;
pub(super) const LL_PAUSE_ENC_RSP: u8 = 11;
pub(super) const LL_PAUSE_ENC_REQ: u8 = 10;
pub(super) const LL_FEATURE_RSP: u8 = 9;
pub(super) const LL_FEATURE_REQ: u8 = 8;
pub(super) const LL_UNKNOWN_RSP: u8 = 7;
pub(super) const LL_START_ENC_RSP: u8 = 6;
pub(super) const LL_START_ENC_REQ: u8 = 5;
pub(super) const LL_ENC_RSP: u8 = 4;
pub(super) const LL_ENC_REQ: u8 = 3;
pub(super) const LL_TERMINATE_IND: u8 = 2;
pub(super) const LL_CHANNEL_MAP_IND: u8 = 1;
pub(super) const LL_CONNECTION_UPDATE_IND: u8 = 0;
const BLE_ERR_CONN_FAILED: u8 = 62;
pub(super) const BLE_ERR_MIC_FAILURE: u8 = 61;
pub(super) const BLE_ERR_UNSPECIFIED: u8 = 31;
const BLE_ERR_INSTANT_PASSED: u8 = 40;
const BLE_ERR_LL_RSP_TIMEOUT: u8 = 34;
pub(super) const BLE_ERR_INVALID_LL_PARAMS: u8 = 30;
pub(super) const BLE_ERR_UNSUPP_REMOTE: u8 = 26;
pub(super) const BLE_ERR_LOCAL_HOST: u8 = 22;
pub(super) const BLE_ERR_REMOTE_USER: u8 = 19;
const BLE_ERR_CONN_TIMEOUT: u8 = 8;
pub(super) const BLE_ERR_PIN_KEY_MISSING: u8 = 6;

/// Each state selects exactly one radio procedure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum State {
    Off,
    Advertising,
    Scanning,
    Initiating,
    Connected,
}

/// Local and remote control procedures have independent response timers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Procedure {
    None,
    Features,
    Length,
    Terminate,
    Update,
    Phy,
    Encryption,
    Version,
}

pub(super) struct LinkState {
    pub(super) state: State,
    enabled: bool,
    pub(super) addr_rand: u8,
    pub(super) scan_want: bool,
    pub(super) addr: [u8; 6],
    pub(super) adv: [u8; 39],
    pub(super) adv_len: u8,
    pub(super) sr: [u8; 39],
    pub(super) sr_len: u8,
    interval: u16,
    timeout: u16,
    pub(super) last_evt: u16,
    win_size: u8,
    established: bool,
    win_offset: u16,
    t_start: u32,
    t_rx: u32,
    max_tx: u8,
    pub(super) features: FeatureExchange,
    pub(super) ver_sent: bool,
    pub(super) len_done: bool,
    pub(super) peer: [u8; 6],
    pub(super) peer_rand: u8,
    pub(super) central: bool,
    pub(super) update: Option<ConnectionUpdate>,
    pub(super) channel_instant: Option<u16>,
    pub(super) lproc: Procedure,
    rproc: Procedure,
    lproc_t: u32,
    rproc_t: u32,
    remote_termination: Option<u8>,
    handed: u8,
    acked: u8,
    local_termination: Option<u8>,
    control: ControlQueue,
    data: DataQueue,
    pub(super) enc_rx: bool,
    pub(super) enc_tx: bool,
    pub(super) tx_paused: bool,
    pub(super) session: Option<BleSession>,
}

pub(super) const EMPTY: LinkState = LinkState {
    state: State::Off,
    enabled: false,
    addr_rand: 0,
    scan_want: false,
    addr: [0; 6],
    adv: [0; 39],
    adv_len: 0,
    sr: [0; 39],
    sr_len: 0,
    interval: 0,
    timeout: 0,
    last_evt: 0,
    win_size: 0,
    established: false,
    win_offset: 0,
    t_start: 0,
    t_rx: 0,
    max_tx: 0,
    features: FeatureExchange::Pending,
    ver_sent: false,
    len_done: false,
    peer: [0; 6],
    peer_rand: 0,
    central: false,
    update: None,
    channel_instant: None,
    lproc: Procedure::None,
    rproc: Procedure::None,
    lproc_t: 0,
    rproc_t: 0,
    remote_termination: None,
    handed: 0,
    acked: 0,
    local_termination: None,
    control: ControlQueue::new(),
    data: DataQueue::new(),
    enc_rx: false,
    enc_tx: false,
    tx_paused: false,
    session: None,
};

#[expect(
    clippy::arithmetic_side_effects,
    reason = "31 data bytes plus 8 header and address bytes fit in u8"
)]
fn ll_adv_pdu(pdu: &mut [u8; 39], header: u8, addr: &[u8; 6], data: &[u8]) -> u8 {
    // Legacy advertising has a 37-byte payload, including the address.
    let n = data.len().min(31);
    pdu[0] = header;
    let payload = u8::try_from(n).expect("advertising data is at most 31 bytes");
    pdu[1] = 6 + payload;
    pdu[2..8].copy_from_slice(addr);
    pdu[8..][..n].copy_from_slice(&data[..n]);
    8 + payload
}

pub(super) fn ll_params_ok(interval: u16, latency: u16, timeout: u16) -> bool {
    // The supervision timeout (10 ms units) must exceed two full gaps
    // between attended events. Each gap spans latency + 1 intervals of
    // 1.25 ms units, giving timeout * 10 > 2 * (latency + 1) * interval * 1.25.
    // Divide by 2.5 to compare in integer units (Core, Vol 6, Part B, 4.5.2).
    // The largest permitted product, 500 x 3200, fits in 32 bits.
    (6..=3200).contains(&interval)
        && (10..=3200).contains(&timeout)
        && latency <= 499
        && u32::from(timeout) * 4 > (u32::from(latency) + 1).saturating_mul(u32::from(interval))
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
    if !ll_params_ok(c.interval, c.latency, c.timeout)
        || !(1..=8).contains(&c.win_size)
        || u16::from(c.win_size) >= c.interval
        || c.win_offset > c.interval
        || !(5..=16).contains(&c.hop)
        || !valid_channel_map(&c.chm)
        || c.aa == 0x8e89_bed6
    {
        return None;
    }
    Some((c, peer, (p[0] >> 6) & 1))
}

// On LE 1M, each octet takes 8 us. Preamble, access address, header,
// MIC, and CRC add 1 + 4 + 2 + 4 + 3 = 14 octets to an encrypted packet.
// The original stack floors both peer limits at the default 27 octets.
fn length_limit(octets: u16, time_us: u16) -> u8 {
    let by_time = (time_us / 8).saturating_sub(14);
    u8::try_from(octets.min(by_time).clamp(27, 251)).expect("octet limit fits in a byte")
}

pub(super) fn ll_our_lengths(d: &mut [u8; 8]) {
    let [lo, hi] = ((251_u16 + 14) * 8).to_le_bytes();
    *d = [251, 0, lo, hi, 251, 0, lo, hi];
}

impl LinkState {
    // The first transmit window starts one slot plus win_offset slots
    // after CONNECT_IND. Allow its full width and six connection intervals
    // before declaring establishment failed. Each slot lasts 1.25 ms.
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "even (1 + 65535 + 255 + 6 x 65535) x 1250 fits in u32"
    )]
    fn establishment_timeout_us(&self) -> u32 {
        let window = 1 + u32::from(self.win_offset) + u32::from(self.win_size);
        let slots = window + 6 * u32::from(self.interval);
        slots * 1250
    }

    // Apply scheduled changes before checking timeouts. Return the reason
    // for closing the link, if any, without calling back into the radio.
    fn finish_event(&mut self, counter: u16, received: bool, now: u32) -> Option<u8> {
        self.last_evt = counter;
        if received {
            self.t_rx = now;
            self.established = true;
        }
        if self.remote_termination.is_some() {
            return self.remote_termination;
        }

        // Event counters are 16 bits. A modular difference in the lower
        // half of that range means an instant has arrived or passed.
        let due = |instant| counter.wrapping_sub(instant) < 0x8000;
        let update = self.update.take_if(|update| due(update.instant));
        let channel_change = self.channel_instant.take_if(|instant| due(*instant));
        if let Some(update) = update {
            self.interval = update.interval;
            self.timeout = update.timeout;
            self.t_rx = now;
        }
        if (update.is_some() || channel_change.is_some()) && self.lproc == Procedure::Update {
            self.lproc = Procedure::None;
        }

        // Established links use the supervision timeout, in 10 ms units.
        let supervision_us = u32::from(self.timeout) * 10_000;
        if !self.established {
            if now.wrapping_sub(self.t_start) > self.establishment_timeout_us() {
                return Some(BLE_ERR_CONN_FAILED);
            }
        } else if now.wrapping_sub(self.t_rx) > supervision_us {
            return Some(BLE_ERR_CONN_TIMEOUT);
        }

        // A local terminate waits for its acknowledgement for at most
        // one supervision timeout. Other LL procedures use the 40-second
        // response timeout (Bluetooth Core, Vol 6, Part B, section 5.2).
        const RESPONSE_US: u32 = 40_000_000;
        let elapsed = now.wrapping_sub(self.lproc_t);
        if self.lproc == Procedure::Terminate {
            if elapsed > supervision_us {
                return Some(BLE_ERR_LOCAL_HOST);
            }
        } else if self.lproc != Procedure::None && elapsed > RESPONSE_US {
            return Some(BLE_ERR_LL_RSP_TIMEOUT);
        }
        if self.rproc != Procedure::None && now.wrapping_sub(self.rproc_t) > RESPONSE_US {
            return Some(BLE_ERR_LL_RSP_TIMEOUT);
        }
        None
    }

    pub(super) fn begin_procedure(&mut self, procedure: Procedure, now: u32) {
        self.lproc = procedure;
        self.lproc_t = now;
    }

    pub(super) fn tx_empty(&self) -> bool {
        self.data.is_empty()
    }

    fn pending(&self) -> bool {
        !self.control.is_empty() || (!self.tx_paused && !self.tx_empty())
    }

    fn can_send(&self) -> bool {
        self.state == State::Connected && self.lproc != Procedure::Terminate
    }

    pub(super) fn tx_room(&self) -> usize {
        if self.can_send() { self.data.room() } else { 0 }
    }

    // ATT and GATT can lend their own buffers while we mutate only the
    // transmit queue. The driver drains it at connection events.
    pub(super) fn send(&mut self, cid: u16, data: &[u8]) -> bool {
        self.can_send() && self.data.push(cid, data)
    }
}

impl super::Stack {
    pub(super) fn connected(&self) -> bool {
        self.link.state == State::Connected
    }

    pub(super) fn encrypted(&self) -> bool {
        self.connected() && self.link.enc_tx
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
    }

    fn ll_adv_start(&mut self) {
        // Legacy advertising uses 625 us units and a bit per primary
        // channel. Advertise every 100 ms on channels 37, 38, and 39.
        self.state.link.state = State::Advertising;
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
    }

    pub(super) fn ble_ll_interval(&self) -> u16 {
        if self.state.link.state == State::Connected {
            self.state.link.interval
        } else {
            0
        }
    }

    pub(super) fn ll_close(&mut self, reason: u8) {
        self.radio.time_us();
        self.radio.conn_stop();
        self.state.link.session = None;
        self.state.link.state = State::Off;
        self.ble_host_disconnected(reason);
        self.ll_idle();
    }

    pub(super) fn ll_idle(&mut self) {
        if self.state.link.enabled && self.state.link.scan_want {
            self.ll_scan_start();
            return;
        }
        if self.state.link.enabled {
            self.ll_adv_start();
        }
    }

    pub(super) fn ble_ll_enable(&mut self, on: bool) {
        self.state.link.enabled = on;
        if on {
            if self.state.link.state == State::Off {
                self.ll_idle();
            }
            return;
        }
        match self.state.link.state {
            State::Advertising => self.radio.adv_stop(),
            State::Scanning => self.radio.scan_stop(),
            State::Initiating => self.radio.init_stop(),
            State::Connected => return self.ble_ll_disconnect(BLE_ERR_REMOTE_USER),
            State::Off => return,
        }
        self.state.link.state = State::Off;
    }

    pub(super) fn ll_conn_begin(
        &mut self,
        c: &Connection,
        peer: &[u8; 6],
        peer_rand: u8,
        central: bool,
    ) {
        let link = &mut self.state.link;
        // Keep the local identity, advertising configuration, and scan policy.
        // Equal cursors discard old packets without clearing the 1 KiB ring.
        link.established = false;
        link.features = FeatureExchange::Pending;
        link.ver_sent = false;
        link.len_done = false;
        link.update = None;
        link.channel_instant = None;
        link.lproc = Procedure::None;
        link.rproc = Procedure::None;
        link.lproc_t = 0;
        link.rproc_t = 0;
        link.remote_termination = None;
        link.local_termination = None;
        link.handed = 0;
        link.acked = 0;
        link.control.clear();
        link.data.clear();
        link.tx_paused = false;
        link.enc_tx = false;
        link.enc_rx = false;
        link.peer = *peer;
        link.peer_rand = peer_rand;
        link.central = central;
        link.interval = c.interval;
        link.timeout = c.timeout;
        link.win_size = c.win_size;
        link.win_offset = c.win_offset;
        link.last_evt = 0xffff;
        link.max_tx = 27;
        link.state = State::Connected;
        link.t_rx = self.radio.time_us();
        link.t_start = link.t_rx;
    }

    pub(super) fn ble_ll_hw_connect_ind(&mut self, pdu: &[u8]) -> bool {
        if self.state.link.state != State::Advertising {
            return false;
        }
        let Some((mut conn, peer, random)) =
            connection_request(pdu, &self.state.link.addr, self.state.link.addr_rand)
        else {
            return false;
        };
        self.ll_conn_begin(&conn, &peer, random, false);
        conn.latency = 0;
        self.radio.conn_start(&conn);
        self.ble_host_connected();
        true
    }

    pub(super) fn ll_ctrl(&mut self, op: u8, data: &[u8]) -> bool {
        self.state.link.control.push(op, data)
    }

    pub(super) fn ll_unknown(&mut self, op: u8) {
        self.ll_ctrl(LL_UNKNOWN_RSP, &[op]);
    }

    pub(super) fn ll_reject(&mut self, op: u8, err: u8) {
        if self.state.link.features.supports(1 << 2) == Some(true) {
            self.ll_ctrl(LL_REJECT_EXT_IND, &[op, err]);
        } else {
            self.ll_ctrl(LL_REJECT_IND, &[err]);
        }
    }

    pub(super) fn ble_ll_hw_tx(&mut self, pdu: &mut [u8; 257]) -> u16 {
        let link = &mut self.state.link;
        if link.state != State::Connected {
            return 0;
        }
        let [header, length, payload @ ..] = pdu;
        let (llid, n) = if let Some(control) = link.control.pop() {
            if control[0] == LL_TERMINATE_IND {
                // Wait for the radio to acknowledge this exact transmission
                // before closing a locally terminated link.
                link.local_termination = Some(link.handed.wrapping_add(1));
            }
            payload[..control.len()].copy_from_slice(control);
            (3, control.len())
        } else if !link.tx_paused
            && let Some(fragment) = link.data.fragment(&mut payload[..usize::from(link.max_tx)])
        {
            fragment
        } else {
            return 0;
        };

        // The MD bit (bit 4) asks for another exchange in this event.
        // The length includes the four-byte MIC on an encrypted link.
        *header = llid | (u8::from(link.pending()) << 4);
        let length_with_mic = if link.enc_tx {
            let Some(encrypted) = payload.get_mut(..n.saturating_add(4)) else {
                return 0;
            };
            if !link
                .session
                .as_mut()
                .is_some_and(|s| s.encrypt(*header, encrypted))
            {
                return 0;
            }
            encrypted.len()
        } else {
            n
        };
        *length = u8::try_from(length_with_mic).expect("at most 251 data bytes and a 4-byte MIC");
        link.handed = link.handed.wrapping_add(1);
        2 + u16::from(*length)
    }

    pub(super) fn ble_ll_hw_tx_pending(&self) -> bool {
        self.state.connected() && self.state.link.pending()
    }

    pub(super) fn ble_ll_hw_tx_acked(&mut self) {
        if self.state.link.state != State::Connected
            || self.state.link.acked == self.state.link.handed
        {
            return;
        }
        self.state.link.acked = self.state.link.acked.wrapping_add(1);
        if self.state.link.local_termination == Some(self.state.link.acked) {
            self.ll_close(BLE_ERR_LOCAL_HOST);
        }
    }

    pub(super) fn ble_ll_disconnect(&mut self, reason: u8) {
        if self.state.link.state != State::Connected
            || self.state.link.lproc == Procedure::Terminate
        {
            return;
        }
        self.state.link.control.clear();
        self.state.link.data.clear();
        self.state
            .link
            .begin_procedure(Procedure::Terminate, self.radio.time_us());
        self.ll_ctrl(LL_TERMINATE_IND, &[reason]);
    }

    fn ll_lengths(&mut self, d: &[u8]) {
        let [a, b, c, d, _, _, _, _] = *d else {
            return;
        };
        // The peer's maximum receive octets and time bound our transmissions.
        self.state.link.max_tx =
            length_limit(u16::from_le_bytes([a, b]), u16::from_le_bytes([c, d]));
        self.state.link.len_done = true;
    }

    pub(super) fn our_features(&self) -> u8 {
        // Bits 0 (encryption) and 4 (ping) depend on pairing policy.
        if self.radio.pairing_allowed() {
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

    pub(super) fn ll_version_send(&mut self) -> bool {
        if self.state.link.ver_sent {
            return false;
        }
        self.state.link.ver_sent = self.ll_ctrl(LL_VERSION_IND, &[9, 0xff, 0xff, 1, 0]);
        self.state.link.ver_sent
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
        let word = |i: usize| {
            let bytes = &p[i..];
            u16::from_le_bytes([bytes[0], bytes[1]])
        };
        if matches!(
            op,
            LL_ENC_RSP | LL_START_ENC_REQ | LL_START_ENC_RSP | LL_PAUSE_ENC_RSP
        ) && !self.radio.pairing_allowed()
        {
            self.ll_unknown(op);
            return;
        }
        if self.state.link.central && self.llc_rx_ctrl(op, p) {
            return;
        }
        match op {
            LL_CONNECTION_UPDATE_IND => {
                let instant = word(10);
                if !self.ll_instant_ok(instant) {
                    self.ll_close(BLE_ERR_INSTANT_PASSED);
                    return;
                }
                let update = ConnectionUpdate {
                    win_size: p[1],
                    win_offset: word(2),
                    interval: word(4),
                    // Validate the peer's latency below. Our radio attends every event.
                    latency: 0,
                    timeout: word(8),
                    instant,
                };
                if !ll_params_ok(update.interval, word(6), update.timeout) {
                    self.ll_close(BLE_ERR_INVALID_LL_PARAMS);
                    return;
                }
                self.state.link.update = Some(update);
                self.radio.conn_update(&update);
                if self.state.link.rproc == Procedure::Update {
                    self.state.link.rproc = Procedure::None;
                }
            }
            LL_CHANNEL_MAP_IND => {
                let instant = word(6);
                if !self.ll_instant_ok(instant) {
                    self.ll_close(BLE_ERR_INSTANT_PASSED);
                    return;
                }
                let channels = [p[1], p[2], p[3], p[4], p[5] & 0x1f];
                if !valid_channel_map(&channels) {
                    self.ll_close(BLE_ERR_INVALID_LL_PARAMS);
                    return;
                }
                self.state.link.channel_instant = Some(instant);
                self.radio.chmap_update(&channels, instant);
            }
            LL_TERMINATE_IND => {
                self.state.link.remote_termination = Some(p[1]);
            }
            LL_FEATURE_REQ => {
                self.ll_features(LL_FEATURE_RSP, p[1]);
            }
            LL_FEATURE_RSP => {
                self.ll_features(0, p[1]);
                if self.state.link.lproc == Procedure::Features {
                    self.state.link.lproc = Procedure::None;
                }
            }
            LL_VERSION_IND => {
                if self.state.link.lproc == Procedure::Version {
                    self.state.link.lproc = Procedure::None;
                }
                self.ll_version_send();
            }
            LL_PING_REQ => {
                self.ll_ctrl(LL_PING_RSP, &[]);
            }
            LL_LENGTH_REQ => {
                self.ll_lengths(&p[1..]);
                let mut d = [0; 8];
                ll_our_lengths(&mut d);
                self.ll_ctrl(LL_LENGTH_RSP, &d);
            }
            LL_LENGTH_RSP => {
                self.ll_lengths(&p[1..]);
                if self.state.link.lproc == Procedure::Length {
                    self.state.link.lproc = Procedure::None;
                }
            }
            LL_PHY_REQ => {
                self.ll_ctrl(LL_PHY_RSP, &[1, 1]);
                self.state.link.rproc = Procedure::Phy;
                self.state.link.rproc_t = self.radio.time_us();
            }
            LL_PHY_UPDATE_IND => {
                if self.state.link.rproc == Procedure::Phy {
                    self.state.link.rproc = Procedure::None;
                }
                if (p[1] | p[2]) & !1 != 0 {
                    self.ll_close(BLE_ERR_UNSUPP_REMOTE);
                }
            }
            LL_CONNECTION_PARAM_REQ => {
                if !ll_params_ok(word(3), word(5), word(7)) || word(1) > word(3) || word(1) < 6 {
                    self.ll_reject(op, BLE_ERR_INVALID_LL_PARAMS);
                    return;
                }
                self.ll_ctrl(LL_CONNECTION_PARAM_RSP, &p[1..]);
                self.state.link.rproc = Procedure::Update;
                self.state.link.rproc_t = self.radio.time_us();
            }
            LL_UNKNOWN_RSP | LL_REJECT_IND | LL_REJECT_EXT_IND => {
                // A legacy reject omits the rejected opcode. Only associate it
                // with feature exchange while that procedure is outstanding.
                let feature_rejected = match op {
                    LL_REJECT_IND => self.state.link.lproc == Procedure::Features,
                    _ => matches!(p[1], LL_FEATURE_REQ | LL_PERIPHERAL_FEATURE_REQ),
                };
                if feature_rejected && self.state.link.features.pending() {
                    self.state.link.features = FeatureExchange::Unavailable;
                }
                if matches!(
                    self.state.link.lproc,
                    Procedure::Features | Procedure::Length
                ) {
                    self.state.link.lproc = Procedure::None;
                }
                if op == LL_UNKNOWN_RSP && p[1] == LL_LENGTH_REQ {
                    self.state.link.len_done = true;
                }
            }
            LL_ENC_REQ => {
                if !self.radio.pairing_allowed() {
                    self.ll_reject(op, BLE_ERR_UNSUPP_REMOTE);
                    return;
                }
                self.state.link.tx_paused = true;
                let mut response = [0; 12];
                self.radio.rand(&mut response);
                self.ll_ctrl(LL_ENC_RSP, &response);
                let rand = [p[1], p[2], p[3], p[4], p[5], p[6], p[7], p[8]];
                let Some(mut ltk) = self.ble_host_ltk(&rand, word(9)) else {
                    self.state.link.tx_paused = false;
                    self.ll_reject(op, BLE_ERR_PIN_KEY_MISSING);
                    return;
                };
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
                self.ll_ctrl(LL_START_ENC_REQ, &[]);
                self.state.link.enc_rx = true;
                self.state.link.rproc = Procedure::Encryption;
                self.state.link.rproc_t = self.radio.time_us();
            }
            LL_START_ENC_RSP => {
                if self.state.link.rproc != Procedure::Encryption || !self.state.link.enc_rx {
                    return;
                }
                self.state.link.enc_tx = true;
                self.ll_ctrl(LL_START_ENC_RSP, &[]);
                self.state.link.tx_paused = false;
                self.state.link.rproc = Procedure::None;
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
        if self.state.link.state != State::Connected {
            return;
        }
        self.state.link.established = true;
        if self.state.link.enc_rx && !payload.is_empty() {
            // The radio owns the input buffer. Only the receive path borrows
            // this scratch space, and it consumes the plaintext synchronously.
            let plaintext = &mut rxbuf[..payload.len().saturating_sub(4)];
            let session = &mut self.state.link.session;
            if !session
                .as_mut()
                .is_some_and(|s| s.decrypt(header, payload, plaintext))
            {
                self.ll_close(BLE_ERR_MIC_FAILURE);
                return;
            }
            payload = plaintext;
        }
        if payload.len() > 251 {
            return;
        }
        match header & 3 {
            3 => self.ll_rx_ctrl(payload),
            id @ (1 | 2)
                if !payload.is_empty() && self.state.link.lproc != Procedure::Terminate =>
            {
                self.ble_host_rx(payload, id == 2)
            }
            _ => {}
        }
    }

    fn ll_start_procs(&mut self, now: u32) {
        let mut d: [u8; 8] = [0; 8];
        if self.state.link.lproc != Procedure::None || !self.state.link.established {
            return;
        }
        if self.state.link.central {
            self.llc_start_procs(now);
            return;
        }
        let elapsed = self.state.link.last_evt.wrapping_add(1) >= 6;
        let length_supported = self.state.link.features.supports(1 << 5) == Some(true);
        if !self.state.link.len_done
            && (if self.state.link.features.pending() {
                elapsed
            } else {
                length_supported
            })
        {
            ll_our_lengths(&mut d);
            if self.ll_ctrl(LL_LENGTH_REQ, &d) {
                self.state.link.begin_procedure(Procedure::Length, now);
            }
        } else if self.state.link.features.pending() && elapsed {
            d[0] = self.our_features();
            if self.ll_ctrl(LL_PERIPHERAL_FEATURE_REQ, &d) {
                self.state.link.begin_procedure(Procedure::Features, now);
            }
        }
    }

    pub(super) fn ble_ll_hw_event_end(&mut self, counter: u16, rx_ok: bool) {
        let now = self.radio.time_us();
        if self.state.link.state != State::Connected {
            return;
        }
        if let Some(reason) = self.state.link.finish_event(counter, rx_ok, now) {
            self.ll_close(reason);
            return;
        }
        self.ll_start_procs(now);
        if self.state.link.lproc != Procedure::Terminate {
            self.ble_host_event();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn establishment_and_supervision_use_different_clock_units() {
        let mut link = EMPTY;
        link.win_size = 2;
        link.win_offset = 1;
        link.interval = 10;
        link.timeout = 100;
        link.t_start = u32::MAX - 10;

        // (1 + 1 + 2 + 6 x 10) x 1250 us crosses the microsecond wrap.
        let deadline = link.t_start.wrapping_add(80_000);
        assert_eq!(link.finish_event(5, false, deadline), None);
        assert_eq!(
            link.finish_event(6, false, deadline + 1),
            Some(BLE_ERR_CONN_FAILED)
        );

        assert_eq!(link.finish_event(6, true, deadline + 1), None);
        assert_eq!(link.finish_event(86, false, deadline + 1_000_001), None);
        assert_eq!(
            link.finish_event(87, false, deadline + 1_000_002),
            Some(BLE_ERR_CONN_TIMEOUT)
        );
    }

    #[test]
    fn control_interrupts_a_fragmented_frame_without_losing_the_continuation() {
        let mut peer = super::super::simulation::Peer::new();
        let link = &mut peer.state.link;
        link.state = State::Connected;
        link.max_tx = 27;
        assert!(link.send(4, &[0x55; 25]));
        let first = peer.tx();
        assert_eq!(&first[..6], &[0x12, 27, 25, 0, 4, 0]);
        assert!(peer.stack().ll_ctrl(LL_PING_RSP, &[]));
        assert_eq!(peer.tx(), [0x13, 1, LL_PING_RSP]);
        assert_eq!(peer.tx(), [1, 2, 0x55, 0x55]);
        assert!(!peer.stack().tx_pending());
    }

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
    fn transmit_room_is_per_link_and_reserves_an_l2cap_header() {
        let mut first = EMPTY;
        let mut second = EMPTY;
        assert_eq!(first.tx_room(), 0);
        assert!(!first.send(4, &[]));
        first.state = State::Connected;
        second.state = State::Connected;
        assert!(first.send(4, &[0; 1015]));
        assert_eq!(first.tx_room(), 1);
        assert!(first.send(4, &[0]));
        assert_eq!(first.tx_room(), 0);
        assert_eq!(second.tx_room(), 1020);
        second.begin_procedure(Procedure::Terminate, 0);
        assert!(!second.send(4, &[1]));
        assert_eq!(second.tx_room(), 0);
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

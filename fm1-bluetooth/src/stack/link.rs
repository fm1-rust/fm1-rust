// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Link layer state, control procedures, and the transmit and receive paths.

mod control;
mod tx;

use super::connection::{self, Initiation};
use super::controller::{Bound, Disconnect, Event, Host};
use super::crypto::{BleSession, Packet, PacketError};
use super::prim::valid_channel_map;
use crate::{Connection, ConnectionUpdate};
pub(super) use control::Control;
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

const LL_MIN_USED_CHANNELS_IND: u8 = 25;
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
    pub(super) addr_rand: u8,
    pub(super) addr: [u8; 6],
    pub(super) adv: [u8; 39],
    pub(super) adv_len: u8,
    pub(super) sr: [u8; 39],
    pub(super) sr_len: u8,
    interval: u16,
    latency: u16,
    sca: u8,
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
    addr_rand: 0,
    addr: [0; 6],
    adv: [0; 39],
    adv_len: 0,
    sr: [0; 39],
    sr_len: 0,
    interval: 0,
    latency: 0,
    sca: 0,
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
fn advertising_pdu(pdu: &mut [u8; 39], header: u8, addr: &[u8; 6], data: &[u8]) -> u8 {
    // Legacy advertising has a 37-byte payload, including the address.
    let n = data.len().min(31);
    pdu[0] = header;
    let payload = u8::try_from(n).expect("advertising data is at most 31 bytes");
    pdu[1] = 6 + payload;
    pdu[2..8].copy_from_slice(addr);
    pdu[8..][..n].copy_from_slice(&data[..n]);
    8 + payload
}

// On LE 1M, each octet takes 8 us. Preamble, access address, header,
// MIC, and CRC add 1 + 4 + 2 + 4 + 3 = 14 octets to an encrypted packet.
// The original stack floors both peer limits at the default 27 octets.
fn length_limit(octets: u16, time_us: u16) -> u8 {
    let by_time = (time_us / 8).saturating_sub(14);
    u8::try_from(octets.min(by_time).clamp(27, 251)).expect("octet limit fits in a byte")
}

pub(super) fn local_lengths(d: &mut [u8; 8]) {
    let [lo, hi] = ((251_u16 + 14) * 8).to_le_bytes();
    *d = [251, 0, lo, hi, 251, 0, lo, hi];
}

impl LinkState {
    // close() has already switched the link off when the host sees the
    // disconnect. The latched flag survives until the next begin_connection.
    // A peer can terminate with the same reason, but receiving that packet
    // establishes the link first.
    #[cfg(feature = "hci-pairing")]
    pub(super) fn establishment_timed_out(&self, reason: u8) -> bool {
        reason == BLE_ERR_CONN_FAILED && !self.established
    }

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
            self.latency = update.latency;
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

impl super::Controller {
    #[cfg(feature = "hci")]
    pub(crate) fn established(&self) -> bool {
        self.connected() && self.link.established
    }

    #[cfg(feature = "hci")]
    pub(crate) fn timeout(&self) -> u16 {
        if self.connected() {
            self.link.timeout
        } else {
            0
        }
    }

    #[cfg(feature = "hci")]
    pub(crate) fn latency(&self) -> u16 {
        self.link.latency
    }

    #[cfg(feature = "hci")]
    pub(crate) fn clock_accuracy(&self) -> u8 {
        self.link.sca
    }

    #[cfg(feature = "hci")]
    pub(crate) fn peer_address(&self) -> ([u8; 6], bool) {
        (self.link.peer, self.link.peer_rand != 0)
    }

    #[cfg(feature = "hci")]
    pub(crate) fn send_acl(&mut self, start: bool, payload: &[u8]) -> bool {
        self.link.can_send() && self.link.data.push_acl(start, payload)
    }

    pub(crate) fn interval(&self) -> u16 {
        if self.connected() {
            self.link.interval
        } else {
            0
        }
    }

    pub(crate) fn tx_pending(&self) -> bool {
        self.connected() && self.link.pending()
    }

    pub(crate) fn connected(&self) -> bool {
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

impl<R: crate::Radio, H: Host<R>> Bound<'_, R, H> {
    pub(crate) fn initialize(&mut self, addr: &[u8; 6], addr_random: u8) {
        self.state.link = EMPTY;
        self.state.link.addr = *addr;
        self.state.link.addr_rand = u8::from(addr_random != 0);
    }

    pub(super) fn advertise(&mut self) {
        self.advertise_with(160); // 100 ms in 625 us units
    }

    pub(crate) fn advertise_with(&mut self, interval: u16) {
        // One bit per primary channel. Always use channels 37, 38, and 39.
        self.state.link.state = State::Advertising;
        let link = &self.state.link;
        self.radio.adv_start(
            &link.adv[..usize::from(link.adv_len)],
            &link.sr[..usize::from(link.sr_len)],
            interval,
            7,
        );
    }

    pub(crate) fn set_advertising_data(&mut self, ad: &[u8], sr: &[u8]) {
        let address = self.state.link.addr;
        let tx_add = self.state.link.addr_rand << 6;
        self.state.link.adv_len = advertising_pdu(&mut self.state.link.adv, tx_add, &address, ad);
        self.state.link.sr_len = advertising_pdu(&mut self.state.link.sr, 4 | tx_add, &address, sr);
    }

    pub(crate) fn aes_fault(&mut self) {
        self.end_link(Disconnect::AesFault);
    }

    pub(super) fn close(&mut self, reason: u8) {
        self.end_link(Disconnect::Reason(reason));
    }

    fn end_link(&mut self, reason: Disconnect) {
        self.radio.time_us();
        self.radio.conn_stop();
        self.state.link.session = None;
        self.state.link.state = State::Off;
        self.notify(Event::Disconnected(reason));
    }

    pub(crate) fn stop(&mut self) {
        match self.state.link.state {
            State::Advertising => self.radio.adv_stop(),
            State::Scanning => self.radio.scan_stop(),
            State::Initiating => return self.cancel_initiation(),
            State::Connected => {
                self.disconnect(BLE_ERR_REMOTE_USER);
                return self.close(BLE_ERR_LOCAL_HOST);
            }
            State::Off => return,
        }
        self.state.link.state = State::Off;
    }

    pub(super) fn begin_connection(
        &mut self,
        c: &Connection,
        peer: &[u8; 6],
        peer_rand: u8,
        central: bool,
    ) {
        let link = &mut self.state.link;
        // Keep the local identity and advertising configuration.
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
        link.latency = c.latency;
        link.sca = c.sca;
        link.timeout = c.timeout;
        link.win_size = c.win_size;
        link.win_offset = c.win_offset;
        link.last_evt = 0xffff;
        link.max_tx = 27;
        link.state = State::Connected;
        link.t_rx = self.radio.time_us();
        link.t_start = link.t_rx;
    }

    pub(crate) fn connection_request(&mut self, pdu: &[u8]) -> bool {
        if self.state.link.state != State::Advertising {
            return false;
        }
        let Some(Initiation {
            mut connection,
            peer,
            peer_type,
        }) = Initiation::decode(pdu, &self.state.link.addr, self.state.link.addr_rand)
        else {
            return false;
        };
        self.begin_connection(&connection, &peer, peer_type, false);
        connection.latency = 0;
        self.radio.conn_start(&connection);
        self.notify(Event::Connected);
        true
    }

    pub(super) fn queue_control(&mut self, op: u8, data: &[u8]) -> bool {
        self.state.link.control.push(op, data)
    }

    pub(super) fn unknown(&mut self, op: u8) {
        self.queue_control(LL_UNKNOWN_RSP, &[op]);
    }

    pub(super) fn reject(&mut self, op: u8, err: u8) {
        if self.state.link.features.supports(1 << 2) == Some(true) {
            self.queue_control(LL_REJECT_EXT_IND, &[op, err]);
        } else {
            self.queue_control(LL_REJECT_IND, &[err]);
        }
    }

    pub(crate) fn transmit<'a>(&mut self, pdu: &'a mut [u8; 257]) -> Option<&'a [u8]> {
        let link = &mut self.state.link;
        if link.state != State::Connected {
            return None;
        }
        let [header, length, payload @ ..] = pdu;
        let preview = |payload: &mut [u8]| {
            if let Some(control) = link.control.peek() {
                payload[..control.len()].copy_from_slice(control);
                Some((3, control.len()))
            } else if link.tx_paused {
                None
            } else {
                link.data.preview(&mut payload[..usize::from(link.max_tx)])
            }
        };
        let (llid, n) = preview(payload)?;

        // MD is excluded from CCM's authenticated header. Compute it
        // after committing the queued fragment so a fault loses no data.
        let length_with_mic = if link.enc_tx {
            let size = n.saturating_add(4);
            let session = link.session.as_mut()?;
            match session.protect(self.radio, llid, Packet::Seal(payload.get_mut(..size)?)) {
                Ok(()) => {}
                Err(PacketError::Rejected) => return None,
                Err(PacketError::Hardware) => {
                    // Stop before the BSP requests a second descriptor.
                    self.aes_fault();
                    return None;
                }
            }
            size
        } else {
            n
        };
        if llid == 3 {
            if link.control.pop()?[0] == LL_TERMINATE_IND {
                link.local_termination = Some(link.handed.wrapping_add(1));
            }
        } else {
            link.data.commit(n);
        }
        *header = llid | (u8::from(link.pending()) << 4);
        *length = u8::try_from(length_with_mic).expect("at most 251 data bytes and a 4-byte MIC");
        link.handed = link.handed.wrapping_add(1);
        #[cfg(feature = "hci")]
        if llid != 3 {
            link.data.handed(link.handed);
        }
        let total = 2 + usize::from(*length);
        Some(&pdu[..total])
    }

    pub(crate) fn tx_acked(&mut self) {
        if self.state.link.state != State::Connected
            || self.state.link.acked == self.state.link.handed
        {
            return;
        }
        self.state.link.acked = self.state.link.acked.wrapping_add(1);
        #[cfg(feature = "hci")]
        if self.state.link.data.acknowledged(self.state.link.acked) {
            self.notify(Event::AclCompleted);
            return;
        }
        if self.state.link.local_termination == Some(self.state.link.acked) {
            self.close(BLE_ERR_LOCAL_HOST);
        }
    }

    pub(crate) fn disconnect(&mut self, reason: u8) {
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
        self.queue_control(LL_TERMINATE_IND, &[reason]);
    }

    pub(super) fn our_features(&self) -> u8 {
        // Bits 0 (encryption) and 4 (ping) depend on pairing policy.
        if self.host.encryption_allowed(self.radio) {
            0x3f
        } else {
            0x2e
        }
    }

    pub(super) fn peer_features(&mut self, op: u8, peer: u8) {
        self.state.link.features = FeatureExchange::Received(peer);
        if op != 0 {
            let mut features = [0; 8];
            features[0] = self.our_features() & peer;
            self.queue_control(op, &features);
        }
    }

    pub(super) fn send_version(&mut self) -> bool {
        if self.state.link.ver_sent {
            return false;
        }
        self.state.link.ver_sent = self.queue_control(LL_VERSION_IND, &[9, 0xff, 0xff, 1, 0]);
        self.state.link.ver_sent
    }

    fn valid_instant(&self, instant: u16) -> bool {
        let next_event = self.state.link.last_evt.wrapping_add(1);
        instant.wrapping_sub(next_event) < 32767
    }

    pub(super) fn receive_control(&mut self, packet: &[u8]) {
        let Some((&op, payload)) = packet.split_first() else {
            return;
        };
        let Some(command) = Control::decode(op, payload) else {
            self.unknown(op);
            return;
        };
        if matches!(
            command,
            Control::EncryptionResponse(_)
                | Control::StartEncryptionRequest
                | Control::StartEncryptionResponse
                | Control::PauseEncryptionResponse
        ) && !self.host.encryption_allowed(self.radio)
        {
            self.unknown(op);
            return;
        }
        if self.state.link.central && self.central_control(op, command, packet) {
            return;
        }
        match command {
            Control::Update(data) => {
                let mut update = connection::decode_update(data);
                if !self.valid_instant(update.instant) {
                    self.close(BLE_ERR_INSTANT_PASSED);
                    return;
                }
                if !connection::valid_timing(update.interval, update.latency, update.timeout)
                    || !connection::valid_window(
                        update.win_size,
                        update.win_offset,
                        update.interval,
                    )
                {
                    self.close(BLE_ERR_INVALID_LL_PARAMS);
                    return;
                }
                // Report the negotiated latency to the host, even though
                // the WL82 attends every event.
                self.state.link.update = Some(update);
                update.latency = 0;
                self.radio.conn_update(&update);
                if self.state.link.rproc == Procedure::Update {
                    self.state.link.rproc = Procedure::None;
                }
            }
            Control::ChannelMap { channels, instant } => {
                if !self.valid_instant(instant) {
                    self.close(BLE_ERR_INSTANT_PASSED);
                    return;
                }
                if !valid_channel_map(&channels) {
                    self.close(BLE_ERR_INVALID_LL_PARAMS);
                    return;
                }
                self.state.link.channel_instant = Some(instant);
                self.radio.chmap_update(&channels, instant);
            }
            Control::Terminate(reason) => {
                self.state.link.remote_termination = Some(reason);
            }
            Control::FeatureRequest(peer) => self.peer_features(LL_FEATURE_RSP, peer),
            Control::FeatureResponse(peer) => {
                self.peer_features(0, peer);
                if self.state.link.lproc == Procedure::Features {
                    self.state.link.lproc = Procedure::None;
                }
            }
            Control::Version => {
                if self.state.link.lproc == Procedure::Version {
                    self.state.link.lproc = Procedure::None;
                }
                self.send_version();
            }
            Control::Ping => {
                self.queue_control(LL_PING_RSP, &[]);
            }
            Control::Length { max_tx } => {
                self.state.link.max_tx = max_tx;
                self.state.link.len_done = true;
                if op == LL_LENGTH_REQ {
                    let mut d = [0; 8];
                    local_lengths(&mut d);
                    self.queue_control(LL_LENGTH_RSP, &d);
                } else if self.state.link.lproc == Procedure::Length {
                    self.state.link.lproc = Procedure::None;
                }
            }
            Control::PhyRequest => {
                self.queue_control(LL_PHY_RSP, &[1, 1]);
                self.state.link.rproc = Procedure::Phy;
                self.state.link.rproc_t = self.radio.time_us();
            }
            Control::PhyUpdate(phys) => {
                if self.state.link.rproc == Procedure::Phy {
                    self.state.link.rproc = Procedure::None;
                }
                if phys & !1 != 0 {
                    self.close(BLE_ERR_UNSUPP_REMOTE);
                }
            }
            Control::Parameters(data) => {
                let Some(params) = connection::Parameters::decode(data) else {
                    self.reject(op, BLE_ERR_INVALID_LL_PARAMS);
                    return;
                };
                if self.state.link.central {
                    self.request_update(params.min, params.max, params.timeout);
                } else {
                    self.queue_control(LL_CONNECTION_PARAM_RSP, data);
                    self.state.link.rproc = Procedure::Update;
                    self.state.link.rproc_t = self.radio.time_us();
                }
            }
            Control::Unknown(_) | Control::Reject(_) | Control::ExtendedReject { .. } => {
                // Only the legacy reject omits the opcode. A delayed
                // reply for another request cannot end this procedure.
                let rejected = match command {
                    Control::Unknown(op) | Control::ExtendedReject { rejected: op, .. } => Some(op),
                    _ => None,
                };
                let link = &mut self.state.link;
                if link.lproc == Procedure::Length && matches!(rejected, None | Some(LL_LENGTH_REQ))
                {
                    // Keep the current payload limit. Retrying this optional
                    // exchange every event would starve bonded encryption.
                    link.len_done = true;
                    link.lproc = Procedure::None;
                } else if matches!(rejected, Some(LL_FEATURE_REQ | LL_PERIPHERAL_FEATURE_REQ))
                    || (rejected.is_none() && link.lproc == Procedure::Features)
                {
                    if link.features.pending() {
                        link.features = FeatureExchange::Unavailable;
                    }
                    if link.lproc == Procedure::Features {
                        link.lproc = Procedure::None;
                    }
                }
            }
            Control::EncryptionRequest {
                rand,
                ediv,
                contribution,
            } => {
                if !self.host.encryption_allowed(self.radio) {
                    self.reject(op, BLE_ERR_UNSUPP_REMOTE);
                    return;
                }
                self.state.link.tx_paused = true;
                let mut response = [0; 12];
                self.radio.rand(&mut response);
                self.queue_control(LL_ENC_RSP, &response);
                let Some(ltk) = self.host.key(rand, ediv) else {
                    self.state.link.tx_paused = false;
                    self.reject(op, BLE_ERR_PIN_KEY_MISSING);
                    return;
                };
                self.state.link.session =
                    BleSession::from_exchange(self.radio, ltk, contribution, &response, false);
                if self.state.link.session.is_none() {
                    return self.aes_fault();
                }
                self.queue_control(LL_START_ENC_REQ, &[]);
                self.state.link.enc_rx = true;
                self.state.link.rproc = Procedure::Encryption;
                self.state.link.rproc_t = self.radio.time_us();
            }
            Control::StartEncryptionResponse => {
                if self.state.link.rproc != Procedure::Encryption || !self.state.link.enc_rx {
                    return;
                }
                self.state.link.enc_tx = true;
                self.queue_control(LL_START_ENC_RSP, &[]);
                self.state.link.tx_paused = false;
                self.state.link.rproc = Procedure::None;
                self.notify(Event::Encryption(Ok(())));
            }
            _ => self.unknown(op),
        }
    }

    pub(crate) fn receive(&mut self, pdu: &[u8], rxbuf: &mut [u8; 251]) {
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
            let Some(session) = self.state.link.session.as_mut() else {
                self.close(BLE_ERR_LOCAL_HOST);
                return;
            };
            if let Err(error) =
                session.protect(self.radio, header, Packet::Open(payload, plaintext))
            {
                // Local faults say nothing about the peer's saved bond.
                match error {
                    PacketError::Rejected => self.close(BLE_ERR_MIC_FAILURE),
                    PacketError::Hardware => self.aes_fault(),
                }
                return;
            }
            payload = plaintext;
        }
        if payload.len() > 251 {
            return;
        }
        match header & 3 {
            3 => self.receive_control(payload),
            id @ (1 | 2)
                if !payload.is_empty() && self.state.link.lproc != Procedure::Terminate =>
            {
                self.notify(Event::Data {
                    start: id == 2,
                    payload,
                })
            }
            _ => {}
        }
    }

    fn start_procedures(&mut self, now: u32) {
        let mut d: [u8; 8] = [0; 8];
        if self.state.link.lproc != Procedure::None || !self.state.link.established {
            return;
        }
        if self.state.link.central {
            self.start_central_procedures(now);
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
            local_lengths(&mut d);
            if self.queue_control(LL_LENGTH_REQ, &d) {
                self.state.link.begin_procedure(Procedure::Length, now);
            }
        } else if self.state.link.features.pending() && elapsed {
            d[0] = self.our_features();
            if self.queue_control(LL_PERIPHERAL_FEATURE_REQ, &d) {
                self.state.link.begin_procedure(Procedure::Features, now);
            }
        }
    }

    pub(crate) fn event_end(&mut self, counter: u16, rx_ok: bool) {
        let now = self.radio.time_us();
        if self.state.link.state != State::Connected {
            return;
        }
        if let Some(reason) = self.state.link.finish_event(counter, rx_ok, now) {
            self.close(reason);
            return;
        }
        self.start_procedures(now);
        if self.state.link.lproc != Procedure::Terminate {
            self.notify(Event::ConnectionEventEnd);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resume_after_length_rejection(rejection: &[u8]) {
        use crate::stack::{central, simulation::Peer};

        let mut peer = Peer::new();
        peer.set_pairing(crate::Pairing::Proactive);
        peer.state.host.remembered = central::Peer {
            addr: Peer::REMOTE,
            random: true,
            bonded: true,
            ..central::INITIAL.peer
        };
        peer.stack().start(&Peer::ADDR, crate::Role::Central);
        assert!(peer.stack().connect(Peer::TARGET));
        peer.stack().central_connected();
        peer.rx(&[3, 6, LL_VERSION_IND, 9, 0, 0, 0, 0]);
        peer.rx(&[3, 9, LL_FEATURE_RSP, 0x25, 0, 0, 0, 0, 0, 0, 0]);
        peer.stack().event_end(0, true);
        assert_eq!(peer.tx()[2], LL_VERSION_IND);

        assert_eq!(peer.tx()[2], LL_LENGTH_REQ);
        // A late rejection of feature exchange must leave length exchange alone.
        peer.rx(&[3, 3, LL_REJECT_EXT_IND, LL_FEATURE_REQ, 0x1a]);
        assert!(peer.state.controller.link.lproc == Procedure::Length);
        peer.rx(rejection);
        peer.central_event(11_250);
        peer.stack().event_end(1, true);
        assert_eq!(peer.tx()[2], LL_ENC_REQ);
        assert_eq!(peer.state.failure(), None);
    }

    #[test]
    fn permanent_length_rejection_cannot_starve_bond_resume() {
        resume_after_length_rejection(&[3, 3, LL_REJECT_EXT_IND, LL_LENGTH_REQ, 0x1a]);
        resume_after_length_rejection(&[3, 2, LL_REJECT_IND, 0x1a]);
        resume_after_length_rejection(&[3, 2, LL_UNKNOWN_RSP, LL_LENGTH_REQ]);
    }

    #[test]
    fn impossible_connection_window_never_reaches_the_radio() {
        use crate::stack::simulation::Peer;

        let mut peer = Peer::new();
        let link = &mut peer.state.controller.link;
        link.state = State::Connected;
        link.last_evt = 0;
        // Valid interval, latency, timeout and instant. The window is
        // 255 units wide and starts 65,535 units into a 9-unit interval.
        peer.rx(&[
            3,
            12,
            LL_CONNECTION_UPDATE_IND,
            255,
            255,
            255,
            9,
            0,
            0,
            0,
            200,
            0,
            10,
            0,
        ]);
        assert!(peer.state.controller.link.update.is_none());
    }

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

    #[cfg(feature = "fm1")]
    #[test]
    fn timeout_closes_before_either_descriptor_can_be_filled() {
        use crate::stack::{link::State, simulation::Peer};

        // A 27-byte PDU takes seven AES blocks. Stall setup, then each
        // block in turn, including the final one after output has changed.
        for stall in 0..=7 {
            let mut peer = Peer::new();
            peer.install_aes(crate::stack::crypto::model::stalled_engine(stall));
            let link = &mut peer.state.controller.link;
            link.state = State::Connected;
            link.max_tx = 27;
            link.enc_tx = true;
            link.session = Some(BleSession::new(&[1; 16], [2; 8], true));
            assert!(link.send(4, &[7; 30]));

            let mut scratch = [0; 257];
            assert!(peer.stack().transmit(&mut scratch).is_none());
            assert_eq!(peer.state.controller.link.state, State::Off);
            assert!(peer.stack().transmit(&mut scratch).is_none());
            assert_eq!(peer.state.controller.link.handed, 0);
        }
    }

    #[cfg(feature = "fm1")]
    #[test]
    fn timeout_on_continuation_closes_without_sending() {
        use fm1::bluetooth::{PacketAes, aes::Aes128};
        let mut peer = super::super::simulation::Peer::new();
        let link = &mut peer.state.controller.link;
        link.state = State::Connected;
        link.max_tx = 27;
        link.enc_tx = true;
        link.session = Some(BleSession::new(&[1; 16], [2; 8], true));
        assert!(link.send(4, &[7; 30]));
        let mut rx = BleSession::new(&[1; 16], [2; 8], false);
        let first = peer.tx();
        assert_eq!(first[0], 0x12);
        assert!(rx.decrypt(first[0], &first[2..], &mut [0; 27]));

        peer.install_aes(PacketAes::new(Aes128::simulated(
            |_| 0,
            |_, _| {},
            || 0,
            core::num::NonZeroU32::MIN,
        )));
        assert!(peer.tx().is_empty());
        assert_eq!(peer.state.controller.link.state, State::Off);
        assert_eq!(peer.state.controller.link.handed, 1);
    }

    #[test]
    fn failed_seal_preserves_control_and_data() {
        let mut peer = super::super::simulation::Peer::new();
        let link = &mut peer.state.controller.link;
        link.state = State::Connected;
        link.max_tx = 27;
        assert!(link.send(4, &[7]));
        assert!(link.control.push(LL_TERMINATE_IND, &[19]));
        link.enc_tx = true;
        let mut scratch = [0; 257];
        assert_eq!(peer.stack().transmit(&mut scratch), None);
        let link = &mut peer.state.controller.link;
        assert_eq!(link.local_termination, None);
        assert_eq!(link.control.pop(), Some([LL_TERMINATE_IND, 19].as_slice()));
        assert_eq!(peer.stack().transmit(&mut scratch), None);
        let link = &mut peer.state.controller.link;
        assert_eq!(link.handed, 0);
        link.session = Some(BleSession::new(&[1; 16], [2; 8], true));
        let packet = peer.stack().transmit(&mut scratch).expect("retained frame");
        let mut rx = BleSession::new(&[1; 16], [2; 8], false);
        let mut plain = [0; 5];
        assert!(rx.decrypt(packet[0], &packet[2..], &mut plain));
        assert_eq!(plain, [1, 0, 4, 0, 7]);
    }

    #[test]
    fn paused_transmit_keeps_data_queued_and_returns_only_the_written_bytes() {
        let mut peer = super::super::simulation::Peer::new();
        let mut scratch = [0xff; 257];
        assert_eq!(peer.stack().transmit(&mut scratch), None);
        let link = &mut peer.state.controller.link;
        link.state = State::Connected;
        link.max_tx = 27;
        assert!(link.send(4, &[7]));
        link.tx_paused = true;
        assert_eq!(peer.stack().transmit(&mut scratch), None);

        peer.state.controller.link.tx_paused = false;
        let packet = peer.stack().transmit(&mut scratch).expect("queued frame");
        peer.stack().tx_acked();
        assert_eq!(packet, &[2, 5, 1, 0, 4, 0, 7]);
        assert_eq!(peer.stack().transmit(&mut scratch), None);
    }

    #[test]
    fn control_interrupts_a_fragmented_frame_without_losing_the_continuation() {
        let mut peer = super::super::simulation::Peer::new();
        let link = &mut peer.state.controller.link;
        link.state = State::Connected;
        link.max_tx = 27;
        assert!(link.send(4, &[0x55; 25]));
        let first = peer.tx();
        assert_eq!(&first[..6], &[0x12, 27, 25, 0, 4, 0]);
        assert!(peer.stack().driver().queue_control(LL_PING_RSP, &[]));
        assert_eq!(peer.tx(), [0x13, 1, LL_PING_RSP]);
        assert_eq!(peer.tx(), [1, 2, 0x55, 0x55]);
        assert!(!peer.stack().tx_pending());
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

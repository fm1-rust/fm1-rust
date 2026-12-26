// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Connection initiation and link procedures specific to the central role.

use super::connection::{Initiation, encode_update, valid_timing};
use super::controller::{Bound, Event, Host};
use super::crypto::BleSession;
use super::link::{
    BLE_ERR_UNSPECIFIED, BLE_ERR_UNSUPP_REMOTE, Control, LL_CONNECTION_UPDATE_IND, LL_ENC_REQ,
    LL_FEATURE_REQ, LL_FEATURE_RSP, LL_LENGTH_REQ, LL_PAUSE_ENC_REQ, LL_PAUSE_ENC_RSP,
    LL_PHY_UPDATE_IND, LL_START_ENC_RSP, Procedure, State, local_lengths,
};
use super::prim::ble_aa_valid;
use super::scan;
use crate::{Connection, ConnectionUpdate};

#[derive(Clone, Copy)]
struct PendingUpdate {
    interval: u16,
    timeout: u16,
}

pub(super) struct InitiatorState {
    attempt: Option<Initiation>,
    pending_update: Option<PendingUpdate>,
    start_encryption: bool,
    ltk: [u8; 16],
    rand: [u8; 8],
    contribution: [u8; 12],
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
    contribution: [0; 12],
    ediv: 0,
    pausing: false,
    held: [0; 27],
    held_len: 0,
};

// A connection interval of 9 units of 1.25 ms gives 11.25 ms.
const INTERVAL: u16 = 9;

impl<R: crate::Radio, H: Host<R>> Bound<'_, R, H> {
    fn random_word(&mut self) -> u32 {
        let mut b = [0; 4];
        self.radio.rand(&mut b);
        u32::from_le_bytes(b)
    }

    fn connection_parameters(&mut self, interval: u16, timeout: u16) -> Connection {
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
        let half = interval / 2;
        let crc_init = self.random_word() & 0x00ff_ffff;
        let r = self.random_word();
        #[expect(
            clippy::arithmetic_side_effects,
            clippy::cast_possible_truncation,
            reason = "the validated interval is 6..=3200, so interval - half is nonzero, the offset is below interval and the hop is 5..=16"
        )]
        let (win_offset, hop) = (
            half + (r % u32::from(interval - half)) as u16,
            5 + ((r >> 8) % 12) as u8,
        );
        Connection {
            aa,
            crc_init,
            win_size: 2,
            win_offset,
            interval,
            latency: 0,
            timeout,
            chm: [0xff, 0xff, 0xff, 0xff, 0x1f],
            hop,
            sca: 0,
        }
    }

    pub(super) fn initiate(&mut self, peer: &[u8; 6], random: bool) -> bool {
        self.initiate_with(peer, random, scan::INTERVAL, scan::WINDOW, INTERVAL, 200)
    }

    // The scan interval and window use 625 us units. The connection
    // interval uses 1.25 ms units and the supervision timeout uses 10 ms.
    pub(crate) fn initiate_with(
        &mut self,
        peer: &[u8; 6],
        random: bool,
        scan_interval: u16,
        scan_window: u16,
        interval: u16,
        timeout: u16,
    ) -> bool {
        if !valid_timing(interval, 0, timeout) {
            return false;
        }
        // The MIDI host initiates from a scan. A host that has already
        // stopped scanning can initiate directly from idle.
        match self.state.link.state {
            State::Off => {}
            State::Scanning => self.radio.scan_stop(),
            _ => return false,
        }
        let connection = self.connection_parameters(interval, timeout);
        let attempt = Initiation {
            connection,
            peer: *peer,
            peer_type: u8::from(random),
        };
        let request = attempt.encode(&self.state.link.addr, self.state.link.addr_rand);
        // The radio retains the encoded PDU. Keep the parameters until
        // it confirms the connection or the application cancels it.
        self.state.initiator.attempt = Some(attempt);
        self.state.link.state = State::Initiating;
        self.radio
            .init_start(scan_interval, scan_window, &request, &connection);
        true
    }

    pub(crate) fn cancel_initiation(&mut self) {
        if !self.state.initiating() {
            return;
        }
        self.radio.init_stop();
        self.state.initiator.attempt = None;
        self.state.link.state = State::Off;
    }

    pub(crate) fn central_connected(&mut self) {
        if !self.state.initiating() {
            return;
        }
        let Some(attempt) = self.state.initiator.attempt.take() else {
            return;
        };
        self.begin_connection(&attempt.connection, &attempt.peer, attempt.peer_type, true);
        self.state.initiator.pending_update = None;
        self.state.initiator.held_len = 0;
        self.state.initiator.pausing = false;
        self.state.initiator.start_encryption = false;
        self.notify(Event::Connected);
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
        if !self.queue_control(LL_CONNECTION_UPDATE_IND, &encode_update(&update)) {
            return false;
        }
        self.state.link.update = Some(update);
        self.state.link.begin_procedure(Procedure::Update, now);
        self.radio.conn_update(&update);
        true
    }

    pub(super) fn request_update(&mut self, min: u16, max: u16, timeout: u16) {
        if !self.state.central() || min < 6 || min > max {
            return;
        }
        let interval = INTERVAL.clamp(min, max);
        if !valid_timing(interval, 0, timeout) {
            return;
        }
        let request = PendingUpdate { interval, timeout };
        let now = self.radio.time_us();
        if !self.schedule_update(request, now) {
            self.state.initiator.pending_update = Some(request);
        }
    }
}

impl super::Controller {
    pub(super) fn start_encryption(&mut self, ltk: &[u8; 16], rand: &[u8; 8], ediv: u16) {
        if !self.central() {
            return;
        }
        self.initiator.ltk = *ltk;
        self.initiator.rand = *rand;
        self.initiator.ediv = ediv;
        self.initiator.start_encryption = true;
    }
}

impl<R: crate::Radio, H: Host<R>> Bound<'_, R, H> {
    fn request_encryption(&mut self, now: u32) -> bool {
        // Send the key identifier and the central's halves of the session
        // key diversifier and initialization vector. Save both halves until
        // the peer sends its own contributions in LL_ENC_RSP.
        let mut d = [0; 22];
        d[..8].copy_from_slice(&self.state.initiator.rand);
        d[8..10].copy_from_slice(&self.state.initiator.ediv.to_le_bytes());
        let contribution = &mut self.state.initiator.contribution;
        let (skd, iv) = contribution.split_at_mut(8);
        self.radio.rand(skd);
        self.radio.rand(iv);
        d[10..].copy_from_slice(contribution);

        if !self.queue_control(LL_ENC_REQ, &d) {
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
        if !self.queue_control(LL_PAUSE_ENC_REQ, &[]) {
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
        if !self.queue_control(LL_PAUSE_ENC_RSP, &[]) {
            self.encryption_failed(BLE_ERR_UNSPECIFIED);
            return;
        }
        let now = self.radio.time_us();
        if !self.request_encryption(now) {
            self.encryption_failed(BLE_ERR_UNSPECIFIED);
        }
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
        self.notify(Event::Encryption(Err(err)));
    }

    pub(super) fn start_central_procedures(&mut self, now: u32) {
        if self.state.initiator.held_len != 0 {
            // Dispatch can queue a new control PDU. Copy the old one so
            // the callback never shares a borrow of the pending buffer.
            let n = usize::from(self.state.initiator.held_len);
            let held = self.state.initiator.held;
            self.state.initiator.held_len = 0;
            self.receive_control(&held[..n]);
        }

        // Serialize control procedures. Negotiate version, features, and
        // packet size before starting encryption or changing the interval.
        // A full control queue leaves the same procedure due next event.
        if !self.state.link.ver_sent {
            if self.send_version() {
                self.state.link.begin_procedure(Procedure::Version, now);
            }
        } else if self.state.link.features.pending() {
            let mut features = [0; 8];
            features[0] = self.our_features();
            if self.queue_control(LL_FEATURE_REQ, &features) {
                self.state.link.begin_procedure(Procedure::Features, now);
            }
        } else if !self.state.link.len_done
            && self.state.link.features.supports(1 << 5) == Some(true)
        {
            let mut lengths = [0; 8];
            local_lengths(&mut lengths);
            if self.queue_control(LL_LENGTH_REQ, &lengths) {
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

    // Handle the central's procedures. Keep the original bytes only when
    // deferring a control packet until the encryption exchange completes.
    pub(super) fn central_control(&mut self, op: u8, command: Control<'_>, packet: &[u8]) -> bool {
        let encrypting = self.state.link.lproc == Procedure::Encryption;
        if encrypting
            && !matches!(
                command,
                Control::EncryptionResponse(_)
                    | Control::StartEncryptionRequest
                    | Control::StartEncryptionResponse
                    | Control::PauseEncryptionResponse
                    | Control::Reject(_)
                    | Control::ExtendedReject { .. }
                    | Control::Unknown(_)
                    | Control::Terminate(_)
            )
            && let Ok(len @ ..=27) = u8::try_from(packet.len())
        {
            // During encryption keep only the latest unrelated control PDU.
            self.state.initiator.held[..packet.len()].copy_from_slice(packet);
            self.state.initiator.held_len = len;
            return true;
        }

        match command {
            Control::Update(_)
            | Control::ChannelMap { .. }
            | Control::EncryptionRequest { .. }
            | Control::PhyUpdate(_)
            | Control::FeatureRequest(_) => self.unknown(op),
            Control::PeripheralFeatureRequest(peer) => self.peer_features(LL_FEATURE_RSP, peer),
            Control::PhyRequest => {
                self.queue_control(LL_PHY_UPDATE_IND, &[0; 4]);
            }
            Control::ParameterResponse => {}
            Control::EncryptionResponse(response) if encrypting => {
                let init = &self.state.initiator;
                self.state.link.session = BleSession::from_exchange(
                    self.radio,
                    init.ltk,
                    &init.contribution,
                    response,
                    true,
                );
                if self.state.link.session.is_none() {
                    self.close(super::link::BLE_ERR_LOCAL_HOST);
                    return true;
                }
            }
            Control::PauseEncryptionResponse if encrypting && self.state.initiator.pausing => {
                self.encryption_paused();
            }
            Control::StartEncryptionRequest if encrypting => {
                self.state.link.enc_tx = true;
                self.state.link.enc_rx = true;
                self.queue_control(LL_START_ENC_RSP, &[]);
            }
            Control::StartEncryptionResponse if encrypting && self.state.link.enc_rx => {
                self.state.link.lproc = Procedure::None;
                self.state.link.tx_paused = false;
                self.notify(Event::Encryption(Ok(())));
            }
            // Ignore stale replies after the corresponding procedure ends.
            Control::EncryptionResponse(_)
            | Control::PauseEncryptionResponse
            | Control::StartEncryptionRequest
            | Control::StartEncryptionResponse => {}
            Control::Reject(reason)
            | Control::ExtendedReject {
                rejected: LL_ENC_REQ | LL_PAUSE_ENC_REQ,
                reason,
            } if encrypting => self.encryption_failed(reason),
            Control::Unknown(LL_ENC_REQ | LL_PAUSE_ENC_REQ) if encrypting => {
                self.encryption_failed(BLE_ERR_UNSUPP_REMOTE);
            }
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CentralFailure;
    use crate::stack::link::{BLE_ERR_MIC_FAILURE, LL_CONNECTION_PARAM_REQ};
    use crate::stack::simulation::{Event, Peer};

    #[test]
    fn encryption_defers_only_the_latest_well_formed_unrelated_control_packet() {
        let mut peer = Peer::new();
        peer.set_pairing(crate::Pairing::OnRequest);
        let link = &mut peer.state.controller.link;
        link.state = State::Connected;
        link.central = true;
        link.ver_sent = true;
        link.len_done = true;
        link.lproc = Procedure::Encryption;

        // An unrelated request must stay on hold. A malformed one still
        // gets an immediate LL_UNKNOWN_RSP without replacing the held PDU.
        peer.rx(&[3, 1, 0x12]); // LL_PING_REQ
        peer.rx(&[3, 9, LL_FEATURE_RSP, 0x21, 0, 0, 0, 0, 0, 0, 0]);
        assert!(peer.state.controller.link.features.pending());
        assert!(peer.tx().is_empty());
        peer.rx(&[3, 2, LL_FEATURE_RSP, 0]);
        assert_eq!(peer.tx(), [3, 2, 0x07, LL_FEATURE_RSP]);

        peer.state.controller.link.lproc = Procedure::None;
        peer.stack().driver().start_central_procedures(0);
        assert_eq!(
            peer.state.controller.link.features.supports(0x20),
            Some(true)
        );
        assert!(peer.tx().is_empty());
    }

    #[test]
    fn stopping_a_midi_connection_keeps_the_radio_idle() {
        let mut peer = Peer::new();
        let mut session = peer.stack();
        session.start(&Peer::ADDR, crate::Role::Central);
        assert!(session.connect(Peer::TARGET));
        session.central_connected();
        session.stop();
        assert_eq!(session.controller.link.state, State::Off);
        assert!(!session.connect(Peer::TARGET));
    }

    #[test]
    fn cancelled_initiation_ignores_a_late_connection_event() {
        let mut peer = Peer::new();
        peer.stack().start(&Peer::ADDR, crate::Role::Central);
        let scan = crate::Scan {
            interval: 64,
            window: 60,
            active: true,
            address: Peer::ADDR,
            random: true,
        };
        assert_eq!(peer.scan(), Some(scan));
        assert!(peer.stack().connect(Peer::TARGET));
        assert_eq!(peer.scan(), None);
        assert!(peer.connection_request().is_some());
        assert!(!peer.stack().connect(Peer::TARGET));
        peer.stack().cancel();
        assert_eq!(peer.scan(), Some(scan));
        assert_eq!(peer.connection_request(), None);
        peer.stack().central_connected();

        assert_eq!(
            peer.events(),
            [
                Event::Link(crate::LinkEvent::Connecting),
                Event::Link(crate::LinkEvent::Idle)
            ]
        );
        assert!(peer.state.controller.scanning());
        assert!(peer.stack().connect(Peer::TARGET));
    }

    #[test]
    fn deferred_interval_update_takes_effect_across_event_counter_wrap() {
        let mut peer = Peer::new();
        peer.stack().start(&Peer::ADDR, crate::Role::Central);
        assert!(peer.stack().connect(Peer::TARGET));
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
        assert_eq!(peer.state.controller.interval(), INTERVAL);
        peer.stack().event_end(9, true);
        assert_eq!(peer.state.controller.interval(), 12);
    }

    #[test]
    fn two_peers_pair_and_exchange_encrypted_midi() {
        let mut peripheral = Peer::new();
        peripheral.set_pairing(crate::Pairing::OnRequest);
        peripheral
            .stack()
            .start(&Peer::REMOTE, crate::Role::Peripheral);

        // Deliver the central's CONNECT_IND to the advertiser so that
        // both sides use the same addresses when checking SMP confirms.
        let mut central = Peer::new();
        #[cfg(feature = "fm1")]
        central.install_aes(crate::stack::crypto::model::working_engine());
        central.set_pairing(crate::Pairing::Proactive);
        central.stack().start(&Peer::ADDR, crate::Role::Central);
        assert!(central.stack().connect(Peer::TARGET));
        assert_eq!(
            central.events(),
            [Event::Link(crate::LinkEvent::Connecting)]
        );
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
        let ready = [
            Event::Link(crate::LinkEvent::Connected),
            Event::Link(crate::LinkEvent::Ready),
        ];
        assert_eq!(central.events(), ready);
        assert_eq!(peripheral.events(), ready);
        assert!(central.state.encryption().active);
        assert!(peripheral.state.encryption().active);
        let bond = central.state.host.remembered;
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
        assert_eq!(peripheral.events(), [Event::midi(note_on, 123)]);
        assert_eq!(central.events(), [Event::midi(note_off, 456)]);

        // A damaged MIC must close the link before any MIDI is delivered.
        peripheral.send(note_on, 457);
        peripheral.stack().ble_att_event();
        let mut damaged = peripheral.tx();
        *damaged.last_mut().expect("encrypted notification") ^= 1;
        central.rx(&damaged);
        assert_eq!(central.events(), [Event::Link(crate::LinkEvent::Idle)]);
        assert_eq!(
            central.state.failure(),
            Some((CentralFailure::Lost, BLE_ERR_MIC_FAILURE))
        );
    }
}

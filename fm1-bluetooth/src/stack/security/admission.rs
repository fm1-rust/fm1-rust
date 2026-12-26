// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Establish an encrypted LE link before handing its ACL channel to an
//! external host. A peer may initiate MTU and parameter negotiation before
//! pairing. Answer only these setup requests and keep plaintext out of HCI.

use super::{
    AUTH_BONDING, AUTH_MITM, Action, Command, ENC_KEY, INITIAL, IO_NO_INPUT_OUTPUT, L2CAP_CID_SMP,
    PairingState, Phase, Role, SMP_PAIR_REQ, decode,
};
use crate::stack::{
    PairingStage,
    controller::{Controller, Disconnect, Event},
    host::{L2CAP_CID_ATT, L2CAP_CID_SIG, Reassembly},
    link::{BLE_ERR_MIC_FAILURE, BLE_ERR_PIN_KEY_MISSING, LinkState},
};

/// Setup outcome and the first ACL exchange on this connection.
/// Only protocol choices and error codes are retained, never key material.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct SetupReport {
    /// Procedure in progress at the first failure.
    pub stage: Option<PairingStage>,
    /// Local or remote error before disconnection.
    pub error: Option<SetupError>,
    /// Peer Security Request flags, when present.
    pub security_request: Option<u8>,
    /// The six negotiation fields following the Pairing Response opcode.
    pub response: Option<[u8; 6]>,
    /// Status in LE Connection Complete.
    pub status: u8,
    /// First ATT opcode seen before handoff, including plaintext.
    pub early_att: Option<u8>,
    /// First LE signalling code seen before handoff.
    pub early_signal: Option<u8>,
    /// An encrypted peer MTU request was retained for the host.
    pub deferred_mtu: bool,
    /// Peer receive MTU for which a local response was queued before encryption.
    pub answered_mtu: Option<u16>,
    /// Queued a rejection of a connection parameter update during setup.
    pub rejected_update: bool,
    /// First ATT opcode submitted by the host.
    pub tx_att: Option<u8>,
    /// The link acknowledged the fragment containing that opcode.
    pub acknowledged: bool,
    /// First ATT opcode delivered to the host.
    pub rx_att: Option<u8>,
    /// First signalling code delivered to the host.
    pub rx_signal: Option<u8>,
    /// First SMP opcode delivered to the host after pairing.
    pub rx_smp: Option<u8>,
}

/// Why the controller ended setup. Peer SMP and LL codes have distinct namespaces.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SetupError {
    /// The local link deadline elapsed without a first valid packet.
    EstablishmentTimeout,
    /// No feature response or incomplete pairing before the deadline.
    Timeout,
    /// The peer did not offer encryption.
    Unsupported,
    /// The local queue could not accept a setup packet.
    Queue,
    /// The peer requested a pairing method or key size outside the local policy.
    Policy,
    /// The peer sent SMP Pairing Failed.
    Peer(u8),
    /// SMP decoding or confirmation failed locally.
    Local(u8),
    /// An SMP opcode arrived outside the pairing exchange.
    Unexpected(u8),
    /// The local AES engine failed during pairing or encrypted traffic.
    Hardware,
    /// Link-layer encryption failed.
    Encryption(u8),
    /// The encryption state was inconsistent at handoff.
    State,
}

// The monitor has no passkey entry. Request a 128-bit Just Works link and
// only the peer's encryption key. No identity, signing, or local keys.
const REQUEST: [u8; 7] = [
    SMP_PAIR_REQ,
    IO_NO_INPUT_OUTPUT,
    0,
    AUTH_BONDING,
    16,
    0,
    ENC_KEY,
];

// Local deadlines for a single direct connection. The radio clock wraps
// every 2^32 microseconds. Both waits start when CONNECT_IND is sent.
const FEATURE_WAIT_US: u32 = 2_000_000;
const SETUP_US: u32 = 8_000_000;

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
enum Stage {
    Open,
    Idle,
    Features,
    Resume,
    Pairing,
    Draining,
    Ready,
    Failed,
}

struct Bond {
    local: [u8; 6],
    peer: [u8; 6],
    random: u8,
    ltk: [u8; 16],
    rand: [u8; 8],
    ediv: u16,
}

impl Bond {
    fn matches(&self, link: &LinkState) -> bool {
        self.local == link.addr && self.peer == link.peer && self.random == link.peer_rand
    }
}

pub(crate) struct Admission {
    pub(crate) report: SetupReport,
    stage: Stage,
    started: u32,
    pairing: PairingState,
    // Largest legacy SMP command plus the L2CAP Basic header.
    rx: Reassembly<21>,
    rx_mtu: Option<u16>,
    pub(crate) mtu_request: Option<[u8; 7]>,
    bond: Option<Bond>,
}

impl Admission {
    pub(crate) const fn new() -> Self {
        Self {
            report: SetupReport {
                stage: None,
                security_request: None,
                response: None,
                error: None,
                status: 0,
                early_att: None,
                early_signal: None,
                deferred_mtu: false,
                answered_mtu: None,
                rejected_update: false,
                tx_att: None,
                acknowledged: false,
                rx_att: None,
                rx_signal: None,
                rx_smp: None,
            },
            stage: Stage::Open,
            started: 0,
            pairing: INITIAL,
            rx: Reassembly::new(),
            rx_mtu: None,
            mtu_request: None,
            bond: None,
        }
    }

    pub(crate) fn require_encryption(&mut self, rx_mtu: Option<u16>) {
        self.stage = Stage::Idle;
        self.rx_mtu = rx_mtu;
    }

    pub(crate) fn enabled(&self) -> bool {
        self.stage != Stage::Open
    }

    pub(crate) fn ready(&self) -> bool {
        matches!(self.stage, Stage::Open | Stage::Ready)
    }

    pub(crate) fn reset(&mut self) {
        if self.enabled() {
            let rx_mtu = self.rx_mtu;
            *self = Self::new();
            self.require_encryption(rx_mtu);
        }
    }

    fn pair(&mut self, link: &mut LinkState) -> Result<(), SetupError> {
        self.stage = Stage::Pairing;
        self.pairing.initiate(REQUEST, false);
        link.send(L2CAP_CID_SMP, &REQUEST)
            .then_some(())
            .ok_or(SetupError::Queue)
    }

    fn tick(&mut self, controller: &mut Controller, now: u32) -> Result<(), SetupError> {
        let elapsed = now.wrapping_sub(self.started);
        if elapsed >= SETUP_US {
            return Err(SetupError::Timeout);
        }
        if self.stage == Stage::Features {
            match controller.encryption_support() {
                None if elapsed < FEATURE_WAIT_US => return Ok(()),
                Some(true) => {}
                None => return Err(SetupError::Timeout),
                Some(false) => return Err(SetupError::Unsupported),
            }
            if let Some(bond) = self.bond.as_ref().filter(|b| b.matches(&controller.link)) {
                self.stage = Stage::Resume;
                controller.start_encryption(&bond.ltk, &bond.rand, bond.ediv);
            } else {
                self.pair(&mut controller.link)?;
            }
        }
        // Local SMP frames and host ACL packets share one transmit ring.
        // Only hand it over between frames, after LL_START_ENC_RSP and
        // all negotiated key material have arrived.
        if self.stage == Stage::Draining && controller.link.tx_empty() {
            if !controller.encrypted() || !controller.link.enc_rx {
                return Err(SetupError::State);
            }
            self.stage = Stage::Ready;
            self.pairing = INITIAL;
        }
        Ok(())
    }

    fn setup_request(&mut self, controller: &mut Controller, len: usize) -> Result<(), SetupError> {
        // Reassembly is cleared on encryption. A request received entirely
        // under the session key can go to the host after key distribution.
        let encrypted = (self.stage == Stage::Draining
            || self.pairing.phase == Phase::Keys(Role::Initiator))
            && controller.link.enc_rx
            && controller.encrypted();
        match self.rx.buf[..len] {
            [_, _, 4, 0, op, ..] => {
                self.report.early_att.get_or_insert(op);
                let [3, 0, 4, 0, 2, lo, hi] = self.rx.buf[..len] else {
                    return Ok(());
                };
                let peer_mtu = u16::from_le_bytes([lo, hi]);
                if peer_mtu < 23 {
                    return Ok(());
                }
                if encrypted {
                    self.mtu_request.get_or_insert([3, 0, 4, 0, 2, lo, hi]);
                    self.report.deferred_mtu = true;
                } else if let Some(local_mtu) = self.rx_mtu {
                    // Core Vol 3, Part F, 3.4.2.2 permits an exchange in
                    // each direction. Advertise our host's receive limit
                    // here and let it learn the peer's limit independently
                    // after encryption. Never replay the plaintext request.
                    let [lo, hi] = local_mtu.to_le_bytes();
                    if !controller.link.send(L2CAP_CID_ATT, &[3, lo, hi]) {
                        return Err(SetupError::Queue);
                    }
                    self.report.answered_mtu = Some(peer_mtu);
                }
            }
            [_, _, 5, 0, code, ..] => {
                self.report.early_signal.get_or_insert(code);
                // Reject an interval change until the host is ready. Echo
                // the request identifier, including before pairing. The
                // link queue respects the data pause during encryption.
                if let [12, 0, 5, 0, 0x12, id, 8, 0, ..] = self.rx.buf[..len]
                    && id != 0
                {
                    if !controller.link.send(L2CAP_CID_SIG, &[0x13, id, 2, 0, 1, 0]) {
                        return Err(SetupError::Queue);
                    }
                    self.report.rejected_update = true;
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn receive(
        &mut self,
        controller: &mut Controller,
        radio: &mut impl crate::Radio,
        start: bool,
        payload: &[u8],
    ) -> Result<(), SetupError> {
        let Some(len) = self.rx.push(payload, start) else {
            return Ok(());
        };
        let [_, _, 6, 0, packet @ ..] = &self.rx.buf[..len] else {
            return self.setup_request(controller, len);
        };
        let command = decode(packet, true).map_err(SetupError::Local)?;
        match command {
            // We initiate proactively. A peer request cannot weaken policy
            // or start a second simultaneous exchange.
            Command::SecurityRequest(auth) => {
                self.report.security_request = Some(auth);
                return if auth & AUTH_MITM == 0 {
                    Ok(())
                } else {
                    Err(SetupError::Policy)
                };
            }
            Command::Failed(code) => return Err(SetupError::Peer(code)),
            _ if self.stage != Stage::Pairing => return Err(SetupError::Unexpected(packet[0])),
            Command::Response(response) => {
                let [_, fields @ ..] = *response;
                self.report.response = Some(fields);
                let [_, oob, auth, size, _, _] = fields;
                if oob != 0 || auth & AUTH_MITM != 0 || size != 16 {
                    return Err(SetupError::Policy);
                }
            }
            _ => {}
        }
        match self
            .pairing
            .advance(command, controller, radio)
            .map_err(SetupError::Local)?
        {
            Action::HardwareFailure => return Err(SetupError::Hardware),
            Action::Send(packet) => {
                if !controller.link.send(L2CAP_CID_SMP, &packet) {
                    return Err(SetupError::Queue);
                }
            }
            Action::Encrypt(stk) => controller.start_encryption(&stk, &[0; 8], 0),
            Action::KeysReady => {
                let keys = &self.pairing.keys;
                if self.pairing.bond && keys.has_ltk {
                    let link = &controller.link;
                    self.bond = Some(Bond {
                        local: link.addr,
                        peer: link.peer,
                        random: link.peer_rand,
                        ltk: keys.ltk,
                        rand: keys.rand,
                        ediv: keys.ediv,
                    });
                }
                self.stage = Stage::Draining;
            }
            Action::Wait => {}
        }
        Ok(())
    }

    fn encryption(
        &mut self,
        controller: &mut Controller,
        result: Result<(), u8>,
    ) -> Result<(), SetupError> {
        // A fragment received before encryption cannot contribute to a
        // key-distribution packet received under the new session key.
        self.rx = Reassembly::new();
        match (self.stage, result) {
            (Stage::Resume, Err(BLE_ERR_PIN_KEY_MISSING)) => {
                self.bond = None;
                self.pair(&mut controller.link)
            }
            (Stage::Resume, Ok(())) => {
                self.stage = Stage::Draining;
                Ok(())
            }
            (Stage::Pairing, Ok(()))
                if self.pairing.phase == Phase::Encryption(Role::Initiator) =>
            {
                if self.pairing.bond && self.pairing.theirs != 0 {
                    self.pairing.phase = Phase::Keys(Role::Initiator);
                } else {
                    self.stage = Stage::Draining;
                }
                Ok(())
            }
            (_, Err(code)) => Err(SetupError::Encryption(code)),
            _ => Err(SetupError::State),
        }
    }

    // Return an error exactly once to request LL termination. Until its
    // acknowledgement, no late packet may make this connection visible.
    pub(crate) fn event(
        &mut self,
        controller: &mut Controller,
        radio: &mut impl crate::Radio,
        event: &Event<'_>,
    ) -> Result<(), SetupError> {
        if !self.enabled() {
            return Ok(());
        }
        // A local failure is followed by our own termination. Keep the
        // original phase and error rather than reporting that final ACK.
        if self.report.error.is_none() && self.stage != Stage::Ready {
            self.report.stage = match self.stage {
                Stage::Features => Some(PairingStage::Features),
                Stage::Resume => Some(PairingStage::Resume),
                Stage::Draining => Some(PairingStage::Keys),
                _ => self.pairing.stage(),
            };
        }
        let result = match *event {
            Event::Connected => {
                self.mtu_request = None;
                self.started = radio.time_us();
                self.stage = Stage::Features;
                Ok(())
            }
            Event::Disconnected(cause) => {
                let reason = cause.code();
                if cause == Disconnect::AesFault {
                    self.report.error = Some(SetupError::Hardware);
                }
                self.mtu_request = None;
                // Classify the original LL reason here. HCI also uses 0x3e
                // for a peer termination with a zero reason before handoff.
                if self.stage == Stage::Features && controller.link.establishment_timed_out(reason)
                {
                    self.report.stage = None;
                    self.report.error = Some(SetupError::EstablishmentTimeout);
                }
                if self.stage == Stage::Resume
                    && matches!(reason, BLE_ERR_MIC_FAILURE | BLE_ERR_PIN_KEY_MISSING)
                {
                    self.bond = None;
                }
                self.stage = Stage::Idle;
                self.rx = Reassembly::new();
                self.pairing = INITIAL;
                Ok(())
            }
            _ if matches!(self.stage, Stage::Failed | Stage::Idle) => Ok(()),
            Event::Encryption(result) => self.encryption(controller, result),
            _ if self.stage == Stage::Ready => Ok(()),
            Event::Data { start, payload } => self.receive(controller, radio, start, payload),
            Event::ConnectionEventEnd => self.tick(controller, radio.time_us()),
            Event::AclCompleted => Ok(()),
        };
        if let Err(error) = result {
            self.mtu_request = None;
            self.report.error = Some(error);
            self.stage = Stage::Failed;
        }
        result
    }
}

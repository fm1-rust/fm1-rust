// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Security Manager Protocol (SMP) initiator and responder state machines.
//!
//! LE Legacy Pairing starts with a request and response. Both parties commit
//! to a random value before disclosing it, then use the two random values to
//! derive the short-term key (STK). Only after encryption starts may either
//! side distribute keys for later connections (Core, Vol 3, Part H, 2.3).

#[cfg(feature = "hci-pairing")]
pub(crate) mod admission;

use super::PairingStage;
use super::crypto::{ble_aes128, ble_smp_c1, ble_smp_passkey_tk, ble_smp_s1};
use super::host::L2CAP_CID_SMP;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Initiator,
    Responder,
}

use Role::{Initiator, Responder};

/// The next step we expect from the peer or link layer. Only the initiator
/// waits for a Pairing Response. Both roles follow the same phases after it,
/// but send their own confirm, random, and keys in different orders.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Idle,
    Response,
    Confirm(Role),
    Random(Role),
    Encryption(Role),
    Keys(Role),
}

pub(super) struct PairingState {
    passkey: Option<u32>,
    phase: Phase,
    key_size: u8,
    bond: bool,
    ours: u8,
    theirs: u8,
    preq: [u8; 7],
    pres: [u8; 7],
    peer_confirm: [u8; 16],
    local_random: [u8; 16],
    stk: [u8; 16],
    tk: [u8; 16],
    require_mitm: bool,
    last_sent_us: u32,
    received_ltk: bool,
    keys: Keys,
}

#[derive(Copy, Clone)]
pub(super) struct Keys {
    pub(super) has_ltk: bool,
    pub(super) authenticated: bool,
    has_identity: bool,
    pub(super) ltk: [u8; 16],
    pub(super) rand: [u8; 8],
    pub(super) ediv: u16,
}

// SMP command codes, Core, Vol 3, Part H, section 3.
const SMP_PAIR_REQ: u8 = 1;
const SMP_PAIR_RSP: u8 = 2;
const SMP_CONFIRM: u8 = 3;
const SMP_RANDOM: u8 = 4;
const SMP_FAILED: u8 = 5;
const SMP_ENC_INFO: u8 = 6;
const SMP_MASTER_ID: u8 = 7;
const SMP_ID_INFO: u8 = 8;
const SMP_ID_ADDR: u8 = 9;
const SMP_SIGN_INFO: u8 = 10;
const SMP_SEC_REQ: u8 = 11;

pub(super) const SMP_E_AUTH_REQ: u8 = 3;
const SMP_E_CONFIRM: u8 = 4;
const SMP_E_NOT_SUPP: u8 = 5;
const SMP_E_KEY_SIZE: u8 = 6;
const SMP_E_CMD: u8 = 7;
pub(super) const SMP_E_UNSPEC: u8 = 8;
const SMP_E_INVALID: u8 = 10;

const IO_DISPLAY_ONLY: u8 = 0;
const IO_KEYBOARD_ONLY: u8 = 2;
const IO_NO_INPUT_OUTPUT: u8 = 3;
const IO_KEYBOARD_DISPLAY: u8 = 4;

// The two low bits of AuthReq encode the bonding flags. Bit 2 asks
// the peer to use a pairing method with MITM protection.
const BONDING_FLAGS: u8 = 0x03;
const AUTH_BONDING: u8 = 0x01;
pub(super) const AUTH_MITM: u8 = 0x04;

// Core, Vol 3, Part H, section 3. Legacy pairing can distribute three
// kinds of keys. This stack can send encryption and identity keys.
const ENC_KEY: u8 = 1;
const ID_KEY: u8 = 2;
const SIGN_KEY: u8 = 4;
const LOCAL_KEYS: u8 = ENC_KEY | ID_KEY;
const PEER_KEYS: u8 = LOCAL_KEYS | SIGN_KEY;

pub(super) const INITIAL: PairingState = PairingState {
    passkey: None,
    phase: Phase::Idle,
    key_size: 0,
    bond: false,
    ours: 0,
    theirs: 0,
    preq: [0; 7],
    pres: [0; 7],
    peer_confirm: [0; 16],
    local_random: [0; 16],
    stk: [0; 16],
    tk: [0; 16],
    require_mitm: false,
    last_sent_us: 0,
    received_ltk: false,
    keys: Keys {
        has_ltk: false,
        authenticated: false,
        has_identity: false,
        ltk: [0; 16],
        rand: [0; 8],
        ediv: 0,
    },
};

/// SMP command formats from Bluetooth Core, Vol 3, Part H, section 3.
/// Check the total length once and carry it in the payload's type.
/// Pairing requests and responses keep their opcode for c1.
#[cfg_attr(test, derive(Debug, PartialEq))]
enum Command<'a> {
    Request(&'a [u8; 7]),
    Response(&'a [u8; 7]),
    Confirm(&'a [u8; 16]),
    Random(&'a [u8; 16]),
    Failed(u8),
    EncryptionInfo(&'a [u8; 16]),
    MasterId(u16, &'a [u8; 8]),
    IdentityInfo,
    IdentityAddress(u8, &'a [u8; 6]),
    SigningInfo,
    SecurityRequest(u8),
}

fn decode(packet: &[u8], central: bool) -> Result<Command<'_>, u8> {
    let (&op, data) = packet.split_first().ok_or(SMP_E_INVALID)?;
    let invalid = |_| SMP_E_INVALID;
    Ok(match op {
        SMP_PAIR_REQ if !central => Command::Request(packet.try_into().map_err(invalid)?),
        SMP_PAIR_RSP if central => Command::Response(packet.try_into().map_err(invalid)?),
        SMP_CONFIRM => Command::Confirm(data.try_into().map_err(invalid)?),
        SMP_RANDOM => Command::Random(data.try_into().map_err(invalid)?),
        SMP_FAILED => {
            let [reason] = data else {
                return Err(SMP_E_INVALID);
            };
            Command::Failed(*reason)
        }
        SMP_ENC_INFO => Command::EncryptionInfo(data.try_into().map_err(invalid)?),
        SMP_MASTER_ID => {
            let [lo, hi, rand @ ..] = data else {
                return Err(SMP_E_INVALID);
            };
            Command::MasterId(
                u16::from_le_bytes([*lo, *hi]),
                rand.try_into().map_err(invalid)?,
            )
        }
        SMP_ID_INFO if data.len() == 16 => Command::IdentityInfo,
        SMP_ID_ADDR => {
            let [kind, addr @ ..] = data else {
                return Err(SMP_E_INVALID);
            };
            Command::IdentityAddress(kind & 1, addr.try_into().map_err(invalid)?)
        }
        SMP_SIGN_INFO if data.len() == 16 => Command::SigningInfo,
        SMP_ID_INFO | SMP_SIGN_INFO => return Err(SMP_E_INVALID),
        SMP_SEC_REQ if central => {
            let [auth] = data else {
                return Err(SMP_E_INVALID);
            };
            Command::SecurityRequest(*auth)
        }
        _ => return Err(SMP_E_CMD),
    })
}

// Negotiation accepts key lengths from 7 through 16. Keep only the
// low octets of the little-endian encryption key.
fn smp_cut(mut key: [u8; 16], key_size: u8) -> [u8; 16] {
    key[usize::from(key_size)..].fill(0);
    key
}

fn smp_own_irk(radio: &mut impl crate::Radio, own: &[u8; 6]) -> Option<[u8; 16]> {
    // Preserve the address-based IRK derivation from the original stack.
    let mut input = [0; 16];
    input[..6].copy_from_slice(own);
    ble_aes128(radio, b"Optimist IRK v1\0", &input)
}

fn command16(op: u8, value: &[u8; 16]) -> [u8; 17] {
    let mut packet = [0; 17];
    packet[0] = op;
    packet[1..].copy_from_slice(value);
    packet
}

// The built-in central and the HCI adapter share the same confirm/random
// exchange. The caller owns the transport, timeout, and bonding policy.
enum Action {
    HardwareFailure,
    Send([u8; 17]),
    Encrypt([u8; 16]),
    KeysReady,
    Wait,
}

impl PairingState {
    fn stage(&self) -> Option<PairingStage> {
        match self.phase {
            Phase::Response => Some(PairingStage::Response),
            Phase::Confirm(Initiator) => Some(PairingStage::Confirm),
            Phase::Random(Initiator) => Some(PairingStage::Random),
            Phase::Encryption(Initiator) => Some(PairingStage::Encryption),
            Phase::Keys(Initiator) => Some(PairingStage::Keys),
            _ => None,
        }
    }

    fn confirm(
        &self,
        radio: &mut impl crate::Radio,
        link: &super::link::LinkState,
        random: &[u8; 16],
    ) -> Option<[u8; 16]> {
        // c1 orders the addresses by role, independent of which side is
        // checking the commitment. The responder uses Just Works (TK = 0).
        let local = (link.addr_rand, &link.addr);
        let remote = (link.peer_rand, &link.peer);
        let (key, initiator, responder) = if self.stage().is_some() {
            (&self.tk, local, remote)
        } else {
            (&[0; 16], remote, local)
        };
        ble_smp_c1(
            radio, key, random, &self.preq, &self.pres, initiator, responder,
        )
    }

    fn initiate(&mut self, request: [u8; 7], require_mitm: bool) {
        *self = Self {
            phase: Phase::Response,
            preq: request,
            require_mitm,
            ..INITIAL
        };
    }

    fn advance(
        &mut self,
        command: Command<'_>,
        controller: &super::Controller,
        radio: &mut impl crate::Radio,
    ) -> Result<Action, u8> {
        let link = &controller.link;
        match (self.phase, command) {
            (Phase::Response, Command::Response(response)) => {
                let [_, io, _, auth, key_size, ours, theirs] = *response;
                if !(7..=16).contains(&key_size) {
                    return Err(SMP_E_KEY_SIZE);
                }
                let passkey = self.preq[1] == IO_DISPLAY_ONLY
                    && matches!(io, IO_KEYBOARD_ONLY | IO_KEYBOARD_DISPLAY);
                if self.require_mitm && !passkey {
                    return Err(SMP_E_AUTH_REQ);
                }
                // c1 covers the complete on-air response. Intersect the
                // proposed key masks separately without changing its bytes.
                self.pres = *response;
                self.key_size = key_size;
                self.bond = auth & BONDING_FLAGS == AUTH_BONDING;
                self.ours = ours & self.preq[5];
                self.theirs = theirs & self.preq[6];
                if passkey {
                    let mut bytes = [0; 4];
                    radio.rand(&mut bytes);
                    let code = u32::from_le_bytes(bytes) % 1_000_000;
                    self.passkey = Some(code);
                    self.tk = ble_smp_passkey_tk(code);
                    self.keys.authenticated = true;
                }

                radio.rand(&mut self.local_random);
                let Some(confirm) = self.confirm(radio, link, &self.local_random) else {
                    return Ok(Action::HardwareFailure);
                };
                self.phase = Phase::Confirm(Initiator);
                Ok(Action::Send(command16(SMP_CONFIRM, &confirm)))
            }
            (Phase::Confirm(Initiator), Command::Confirm(confirm)) => {
                self.peer_confirm = *confirm;
                self.phase = Phase::Random(Initiator);
                Ok(Action::Send(command16(SMP_RANDOM, &self.local_random)))
            }
            (Phase::Random(Initiator), Command::Random(random)) => {
                let Some(confirm) = self.confirm(radio, link, random) else {
                    return Ok(Action::HardwareFailure);
                };
                if confirm != self.peer_confirm {
                    return Err(SMP_E_CONFIRM);
                }
                // Only derive the STK after checking the peer's commitment.
                // s1 takes the responder's random value first.
                self.passkey = None;
                let Some(stk) = ble_smp_s1(radio, &self.tk, random, &self.local_random) else {
                    return Ok(Action::HardwareFailure);
                };
                self.phase = Phase::Encryption(Initiator);
                Ok(Action::Encrypt(smp_cut(stk, self.key_size)))
            }
            (Phase::Idle, _) => Ok(Action::Wait),
            (_, Command::Response(_) | Command::Confirm(_) | Command::Random(_)) => {
                Err(SMP_E_UNSPEC)
            }
            (Phase::Keys(Initiator), key) if controller.encrypted() => {
                self.receive_key(key)?;
                Ok(if self.theirs == 0 {
                    Action::KeysReady
                } else {
                    Action::Wait
                })
            }
            _ => Ok(Action::Wait),
        }
    }

    fn receive_key(&mut self, key: Command<'_>) -> Result<(), u8> {
        match key {
            // A bond needs both Encryption Information and its following
            // Master Identification. Never save a key identifier alone.
            Command::EncryptionInfo(ltk) if self.theirs & ENC_KEY != 0 => {
                self.keys.ltk = *ltk;
                self.received_ltk = true;
            }
            Command::MasterId(ediv, rand) if self.theirs & ENC_KEY != 0 => {
                if !self.received_ltk {
                    return Err(SMP_E_INVALID);
                }
                self.keys.ediv = ediv;
                self.keys.rand = *rand;
                self.keys.has_ltk = true;
                self.theirs &= !ENC_KEY;
            }
            // Reconnect by address. Wait for the second identity packet
            // without storing an IRK we do not use for address resolution.
            Command::IdentityAddress(_kind, _addr) => {
                self.keys.has_identity = true;
                self.theirs &= !ID_KEY;
            }
            Command::SigningInfo => self.theirs &= !SIGN_KEY,
            _ => {}
        }
        Ok(())
    }
}

impl super::MidiHost {
    pub(super) fn pairing_stage(&self) -> Option<PairingStage> {
        self.security.stage()
    }

    pub(super) fn short_term_key(&self, rand: &[u8; 8], ediv: u16) -> Option<[u8; 16]> {
        // Only the initial encryption procedure uses the STK. A connection
        // resuming an existing bond identifies its stored key by EDIV and Rand.
        (self.security.phase == Phase::Encryption(Responder) && ediv == 0 && *rand == [0; 8])
            .then_some(self.security.stk)
    }
}

impl super::Stack {
    /// Return a passkey only while the user needs to enter its six digits.
    #[must_use]
    pub fn passkey(&self) -> Option<u32> {
        self.host.pairing_stage().and(self.host.security.passkey)
    }
}

impl<R: crate::Radio> super::Session<'_, R> {
    fn smp_send(&mut self, packet: &[u8]) {
        self.controller.link.send(L2CAP_CID_SMP, packet);
    }

    fn smp_fail(&mut self, why: u8) {
        self.smp_send(&[SMP_FAILED, why]);
    }

    pub(super) fn ble_smp_reset(&mut self) {
        self.state.security = INITIAL;
    }

    fn smp_init_send(&mut self, packet: &[u8]) {
        self.smp_send(packet);
        self.state.security.last_sent_us = self.radio.time_us();
    }

    fn smp_init_fail(&mut self, why: u8, send: bool) {
        if send {
            self.smp_fail(why);
        }
        self.state.security.phase = Phase::Idle;
        self.state.security.passkey = None;
        self.ble_central_paired(false, why, self.state.security.keys.authenticated);
    }

    pub(super) fn ble_smp_pair(&mut self, require_mitm: bool) {
        if self.state.pairing_stage().is_some() {
            return;
        }
        // Request bonding and MITM protection. Both ends can distribute
        // encryption and identity keys, with a maximum key size of 16 bytes.
        let request = [
            SMP_PAIR_REQ,
            IO_DISPLAY_ONLY,
            0,
            AUTH_BONDING | AUTH_MITM,
            16,
            LOCAL_KEYS,
            LOCAL_KEYS,
        ];
        self.state.security.initiate(request, require_mitm);
        self.smp_init_send(&request);
    }

    // Send both halves of each negotiated key before clearing our mask.
    // Only the responder saves its own LTK for subsequent reconnections.
    fn smp_our_keys(&mut self) -> bool {
        // Derive the identity before publishing or saving any key.
        let own = self.controller.link.addr;
        let identity = if self.state.security.ours & ID_KEY != 0 {
            let Some(irk) = smp_own_irk(self.radio, &own) else {
                self.driver().close(super::link::BLE_ERR_LOCAL_HOST);
                return false;
            };
            Some(irk)
        } else {
            None
        };
        if self.state.security.ours & ENC_KEY != 0 {
            let mut key = [0; 16];
            self.radio.rand(&mut key);
            let ltk = smp_cut(key, self.state.security.key_size);
            let mut id = [0; 11];
            id[0] = SMP_MASTER_ID;
            self.radio.rand(&mut id[1..]);
            self.smp_send(&command16(SMP_ENC_INFO, &ltk));
            self.smp_send(&id);
            if self.state.security.phase == Phase::Keys(Responder) {
                let [_, lo, hi, rand @ ..] = id;
                let ediv = u16::from_le_bytes([lo, hi]);
                self.ble_host_set_key(&rand, ediv, &ltk);
            }
        }
        if let Some(irk) = identity {
            let mut id = [0; 8];
            id[0] = SMP_ID_ADDR;
            id[1] = self.controller.link.addr_rand;
            id[2..].copy_from_slice(&own);
            self.smp_send(&command16(SMP_ID_INFO, &irk));
            self.smp_send(&id);
        }
        self.state.security.ours = 0;
        true
    }

    fn smp_init_keys_if_done(&mut self) {
        if self.state.security.phase != Phase::Keys(Initiator) || self.state.security.theirs != 0 {
            return;
        }
        if !self.smp_our_keys() {
            return;
        }
        self.state.security.phase = Phase::Idle;
        let keys = self.state.security.keys;
        if self.state.security.bond && (keys.has_ltk || keys.has_identity) {
            self.ble_app_central_keys(&keys);
        }
        self.ble_central_paired(true, 0, keys.authenticated);
    }

    fn smp_init_rx(&mut self, command: Command<'_>) {
        let stage = self.state.pairing_stage();
        match (stage, command) {
            (None, Command::SecurityRequest(auth)) => self.ble_central_sec_req(auth),
            (_, Command::Failed(reason)) => {
                if !self.ble_central_late_fail(reason, stage) && stage.is_some() {
                    self.smp_init_fail(reason, false);
                }
            }
            (_, command) => match self
                .state
                .security
                .advance(command, self.controller, self.radio)
            {
                Ok(Action::HardwareFailure) => self.driver().close(super::link::BLE_ERR_LOCAL_HOST),
                Ok(Action::Send(packet)) => self.smp_init_send(&packet),
                Ok(Action::Encrypt(stk)) => self.controller.start_encryption(&stk, &[0; 8], 0),
                Ok(Action::KeysReady) => self.smp_init_keys_if_done(),
                Ok(Action::Wait) => {}
                Err(reason) => self.smp_init_fail(reason, true),
            },
        }
    }

    pub(super) fn smp_init_rsp_late(&mut self, now: u32) -> bool {
        if self.state.security.phase != Phase::Response
            || now.wrapping_sub(self.state.security.last_sent_us) <= 5_000_000
        {
            return false;
        }
        self.state.security.phase = Phase::Idle;
        true
    }

    pub(super) fn smp_init_timed_out(&mut self, now: u32) -> bool {
        if self.state.pairing_stage().is_none()
            || now.wrapping_sub(self.state.security.last_sent_us) <= 30_000_000
        {
            return false;
        }
        self.state.security.phase = Phase::Idle;
        self.state.security.passkey = None;
        true
    }

    fn smp_pair_req(&mut self, request: &[u8; 7]) {
        self.ble_smp_reset();
        let [_, _, _, auth, key_size, theirs, ours] = *request;
        if !(7..=16).contains(&key_size) {
            self.smp_fail(SMP_E_KEY_SIZE);
            return;
        }

        // The initiator's mask comes first in both packets. As responder,
        // advertise only the requested keys we can accept and supply.
        let pairing = &mut self.state.security;
        pairing.bond = auth & BONDING_FLAGS == AUTH_BONDING;
        pairing.key_size = key_size;
        pairing.preq = *request;
        if pairing.bond {
            pairing.theirs = theirs & PEER_KEYS;
            pairing.ours = ours & LOCAL_KEYS;
        }
        let response = [
            SMP_PAIR_RSP,
            IO_NO_INPUT_OUTPUT,
            0,
            u8::from(pairing.bond),
            16,
            pairing.theirs,
            pairing.ours,
        ];
        pairing.pres = response;
        self.smp_send(&response);
        self.state.security.phase = Phase::Confirm(Responder);
    }

    fn smp_confirm(&mut self, confirm: &[u8; 16]) {
        self.state.security.peer_confirm = *confirm;
        self.radio.rand(&mut self.state.security.local_random);
        let Some(confirm) = self.state.security.confirm(
            self.radio,
            &self.controller.link,
            &self.state.security.local_random,
        ) else {
            return self.driver().close(super::link::BLE_ERR_LOCAL_HOST);
        };
        self.smp_send(&command16(SMP_CONFIRM, &confirm));
        self.state.security.phase = Phase::Random(Responder);
    }

    fn smp_random(&mut self, random: &[u8; 16]) {
        let Some(confirm) = self
            .state
            .security
            .confirm(self.radio, &self.controller.link, random)
        else {
            return self.driver().close(super::link::BLE_ERR_LOCAL_HOST);
        };
        if confirm != self.state.security.peer_confirm {
            self.state.security.phase = Phase::Idle;
            self.smp_fail(SMP_E_CONFIRM);
            return;
        }
        let Some(stk) = ble_smp_s1(
            self.radio,
            &[0; 16],
            &self.state.security.local_random,
            random,
        ) else {
            return self.driver().close(super::link::BLE_ERR_LOCAL_HOST);
        };
        self.smp_send(&command16(SMP_RANDOM, &self.state.security.local_random));
        self.state.security.stk = smp_cut(stk, self.state.security.key_size);
        self.state.security.phase = Phase::Encryption(Responder);
    }

    fn smp_done_if(&mut self) {
        if self.state.security.phase == Phase::Keys(Responder) && self.state.security.theirs == 0 {
            self.state.security.phase = Phase::Idle;
        }
    }

    pub(super) fn ble_host_encrypted(&mut self) {
        match (self.controller.central(), self.state.security.phase) {
            (true, Phase::Encryption(Initiator)) => {
                self.state.security.phase = Phase::Keys(Initiator);
                self.smp_init_keys_if_done();
            }
            (true, _) => self.ble_central_encrypted(),
            (false, Phase::Encryption(Responder)) => {
                self.state.security.phase = Phase::Keys(Responder);
                if !self.smp_our_keys() {
                    return;
                }
                self.smp_done_if();
            }
            (false, _) => (),
        }
    }

    fn smp_their_key(&mut self, command: Command<'_>) {
        if self.state.security.phase != Phase::Keys(Responder) {
            return;
        }
        match command {
            Command::IdentityAddress(_, _) => self.state.security.theirs &= !ID_KEY,
            Command::MasterId(_, _) => self.state.security.theirs &= !ENC_KEY,
            Command::SigningInfo => self.state.security.theirs &= !SIGN_KEY,
            _ => {}
        }
        self.smp_done_if();
    }

    pub(super) fn ble_smp_rx(&mut self, packet: &[u8]) {
        let Some(&op) = packet.first() else { return };
        let central = self.controller.central();
        if self.radio.pairing() == crate::Pairing::Disabled {
            if central && op == SMP_SEC_REQ {
                self.smp_fail(SMP_E_NOT_SUPP);
                self.central_fail(super::CentralFailure::NeedPair, 0);
            } else if !central && op == SMP_PAIR_REQ {
                self.smp_fail(SMP_E_NOT_SUPP);
            }
            return;
        }
        match decode(packet, central) {
            // The responder ignores initiator-only commands. The initiator
            // rejects an unsupported opcode even if it is not pairing.
            Err(SMP_E_CMD) if !central && matches!(op, SMP_SEC_REQ | SMP_PAIR_RSP) => {}
            Err(SMP_E_CMD) => self.smp_fail(SMP_E_CMD),
            Err(reason) if central => {
                if self.state.pairing_stage().is_some() {
                    self.smp_init_fail(reason, true);
                }
            }
            Err(reason) => {
                self.state.security.phase = Phase::Idle;
                self.smp_fail(reason);
            }
            Ok(command) if central => self.smp_init_rx(command),
            Ok(Command::Request(request)) => self.smp_pair_req(request),
            Ok(Command::Confirm(confirm))
                if self.state.security.phase == Phase::Confirm(Responder) =>
            {
                self.smp_confirm(confirm)
            }
            Ok(Command::Random(random))
                if self.state.security.phase == Phase::Random(Responder) =>
            {
                self.smp_random(random)
            }
            Ok(Command::Confirm(_) | Command::Random(_)) => {
                self.state.security.phase = Phase::Idle;
                self.smp_fail(SMP_E_UNSPEC);
            }
            Ok(Command::Failed(_)) => self.state.security.phase = Phase::Idle,
            Ok(command) => self.smp_their_key(command),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stack::simulation::Peer;

    #[test]
    fn responder_uses_the_short_term_key_only_while_starting_encryption() {
        let mut peer = Peer::new();
        peer.set_pairing(crate::Pairing::OnRequest);
        let mut link = peer.stack();
        link.start(&Peer::ADDR, crate::Role::Peripheral);

        // Feed the responder directly at the SMP boundary. This peer uses
        // Just Works and does not request a bond or key distribution.
        let request = [SMP_PAIR_REQ, IO_NO_INPUT_OUTPUT, 0, 0, 16, 0, 0];
        let random = [0x37; 16];
        link.ble_smp_rx(&request);
        let confirm = link
            .state
            .security
            .confirm(link.radio, &link.controller.link, &random)
            .expect("simulated AES");
        link.ble_smp_rx(&command16(SMP_CONFIRM, &confirm));
        assert_eq!(link.state.pairing_stage(), None);
        assert_eq!(link.state.short_term_key(&[0; 8], 0), None);

        // The peer must first reveal the random value it committed to.
        // Only the all-zero Rand and EDIV identify the newly derived STK.
        link.ble_smp_rx(&command16(SMP_RANDOM, &random));
        assert!(link.state.short_term_key(&[0; 8], 0).is_some());
        assert_eq!(link.state.short_term_key(&[0; 8], 1), None);
        assert_eq!(link.state.short_term_key(&[1; 8], 0), None);
        link.ble_host_encrypted();
        assert_eq!(link.state.short_term_key(&[0; 8], 0), None);
    }

    #[test]
    fn initiator_deadlines_survive_clock_wrap_and_expire_once() {
        let mut peer = Peer::new();
        peer.set_pairing(crate::Pairing::OnRequest);
        let mut link = peer.stack();
        link.start(&Peer::ADDR, crate::Role::Central);
        assert!(link.connect(Peer::TARGET));
        link.central_connected();

        // A re-pair can give up waiting for the response after five
        // seconds. Subsequent phases use the full thirty-second timeout.
        let sent = u32::MAX;
        link.ble_smp_pair(false);
        link.state.security.last_sent_us = sent;
        assert!(!link.smp_init_rsp_late(sent.wrapping_add(5_000_000)));
        assert!(link.smp_init_rsp_late(sent.wrapping_add(5_000_001)));
        assert!(!link.smp_init_rsp_late(sent.wrapping_add(5_000_002)));

        link.ble_smp_pair(false);
        link.ble_smp_rx(&[SMP_PAIR_RSP, IO_NO_INPUT_OUTPUT, 0, 0, 16, 0, 0]);
        assert_eq!(link.state.pairing_stage(), Some(PairingStage::Confirm));
        link.state.security.last_sent_us = sent;
        assert!(!link.smp_init_rsp_late(sent.wrapping_add(5_000_001)));
        assert!(!link.smp_init_timed_out(sent.wrapping_add(30_000_000)));
        assert!(link.smp_init_timed_out(sent.wrapping_add(30_000_001)));
        assert!(!link.smp_init_timed_out(sent.wrapping_add(30_000_002)));
    }

    #[test]
    fn passkey_is_local_to_the_pairing_link() {
        let mut peer = Peer::new();
        peer.set_pairing(crate::Pairing::Proactive);
        peer.stack().start(&Peer::ADDR, crate::Role::Central);
        assert!(peer.stack().connect(Peer::TARGET));
        peer.stack().central_connected();

        // A keyboard requesting authenticated pairing needs a passkey
        // displayed by the central while it waits for Pairing Confirm.
        peer.rx(&[2, 6, 2, 0, 6, 0, SMP_SEC_REQ, 5]);
        assert_eq!(peer.state.encryption().stage, Some(PairingStage::Response));
        peer.rx(&[
            2,
            11,
            7,
            0,
            6,
            0,
            SMP_PAIR_RSP,
            IO_KEYBOARD_ONLY,
            0,
            5,
            16,
            3,
            3,
        ]);
        assert_eq!(peer.state.encryption().stage, Some(PairingStage::Confirm));
        let passkey = peer.state.passkey();
        assert!(passkey.is_some_and(|key| key < 1_000_000));

        let mut other = Peer::new();
        assert_eq!(other.state.passkey(), None);
        other.stack().ble_smp_reset();
        assert!(peer.state.passkey() == passkey);

        peer.central_event(30_000_001);
        assert_eq!(peer.state.passkey(), None);
    }

    #[test]
    fn pairing_commands_have_role_specific_lengths() {
        // Each row is indexed by the SMP opcode. Zero means the peer
        // cannot send this command in the corresponding role.
        for (central, lengths) in [
            (false, [0, 7, 0, 17, 17, 2, 17, 11, 17, 8, 17, 0]),
            (true, [0, 0, 7, 17, 17, 2, 17, 11, 17, 8, 17, 2]),
        ] {
            for op in 0..=u8::MAX {
                let n = lengths.get(usize::from(op)).copied().unwrap_or(0);
                let mut packet = [0; 18];
                packet[0] = op;
                for len in 1..=packet.len() {
                    let result = decode(&packet[..len], central);
                    if n == 0 {
                        assert_eq!(result, Err(SMP_E_CMD));
                    } else if len == n {
                        assert!(result.is_ok(), "opcode {op}, length {len}");
                    } else {
                        assert_eq!(result, Err(SMP_E_INVALID));
                    }
                }
            }
        }
    }

    #[test]
    fn a_key_identifier_alone_cannot_create_a_bond() {
        let mut pairing = PairingState {
            theirs: ENC_KEY,
            ..INITIAL
        };
        let id = || Command::MasterId(0x1234, &[7; 8]);
        assert_eq!(pairing.receive_key(id()), Err(SMP_E_INVALID));
        assert!(!pairing.keys.has_ltk);
        assert_eq!(pairing.theirs, ENC_KEY);

        pairing
            .receive_key(Command::EncryptionInfo(&[3; 16]))
            .expect("key");
        assert!(!pairing.keys.has_ltk);
        pairing.receive_key(id()).expect("key identifier");
        assert!(pairing.keys.has_ltk);
        assert_eq!(pairing.keys.ltk, [3; 16]);
        assert_eq!(pairing.theirs, 0);
    }

    #[test]
    fn key_distribution_preserves_little_endian_fields() {
        let id = [SMP_MASTER_ID, 0x34, 0x12, 1, 2, 3, 4, 5, 6, 7, 8];
        assert_eq!(
            decode(&id, true),
            Ok(Command::MasterId(0x1234, &[1, 2, 3, 4, 5, 6, 7, 8]))
        );
        let addr = [SMP_ID_ADDR, 1, 1, 2, 3, 4, 5, 6];
        assert_eq!(
            decode(&addr, false),
            Ok(Command::IdentityAddress(1, &[1, 2, 3, 4, 5, 6]))
        );
        for size in 7..=16 {
            let key = smp_cut([0x5a; 16], size);
            let (low, high) = key.split_at(usize::from(size));
            assert!(low.iter().all(|&byte| byte == 0x5a));
            assert!(high.iter().all(|&byte| byte == 0));
        }
    }
}

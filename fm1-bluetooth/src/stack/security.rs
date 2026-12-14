// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Security Manager Protocol (SMP) initiator and responder state machines.

use super::crypto::{ble_aes128, ble_smp_c1, ble_smp_passkey_tk, ble_smp_s1};
use super::host::L2CAP_CID_SMP;

pub(super) struct PairingState {
    passkey: Option<u32>,
    st: u8,
    key_size: u8,
    bond: u8,
    ours: u8,
    theirs: u8,
    preq: [u8; 7],
    pres: [u8; 7],
    mconf: [u8; 16],
    srand: [u8; 16],
    stk: [u8; 16],
    irk: [u8; 16],
    has_irk: u8,
    init: u8,
    mrand: [u8; 16],
    tk: [u8; 16],
    mitm: u8,
    auth: u8,
    t0: u32,
    keys: ble_keys,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub(super) struct ble_keys {
    pub(super) has: u8,
    pub(super) ltk: [u8; 16],
    pub(super) rand: [u8; 8],
    pub(super) ediv: u16,
    pub(super) irk: [u8; 16],
    pub(super) id: [u8; 6],
    pub(super) id_rand: u8,
}
const S_IDLE: u8 = 0;
const S_KEYS: u8 = 4;
const SMP_SIGN_INFO: u8 = 10;
const SMP_ID_ADDR: u8 = 9;
const SMP_MASTER_ID: u8 = 7;
const SMP_ID_INFO: u8 = 8;
const SMP_FAILED: u8 = 5;
const S_ENC: u8 = 3;
const SMP_RANDOM: u8 = 4;
const SMP_E_CONFIRM: u8 = 4;
const S_RANDOM: u8 = 2;
const SMP_CONFIRM: u8 = 3;
const SMP_E_UNSPEC: u8 = 8;
const S_CONFIRM: u8 = 1;
const SMP_PAIR_RSP: u8 = 2;
const SMP_E_KEY_SIZE: u8 = 6;
const SMP_PAIR_REQ: u8 = 1;
const SMP_E_INVALID: u8 = 10;
const SMP_E_CMD: u8 = 7;
const SMP_SEC_REQ: u8 = 11;
const SMP_ENC_INFO: u8 = 6;
const I_KEYS: u8 = 14;
const I_ENC: u8 = 13;
const I_RANDOM: u8 = 12;
const I_CONFIRM: u8 = 11;
const IO_KEYBOARD_DISPLAY: u8 = 4;
const IO_KEYBOARD_ONLY: u8 = 2;
const SMP_E_AUTH_REQ: u8 = 3;
const I_RSP: u8 = 10;
const IO_DISPLAY_ONLY: u8 = 0;
const SMP_E_NOT_SUPP: u8 = 5;

pub(super) const INITIAL: PairingState = PairingState {
    passkey: None,
    st: 0,
    key_size: 0,
    bond: 0,
    ours: 0,
    theirs: 0,
    preq: [0; 7],
    pres: [0; 7],
    mconf: [0; 16],
    srand: [0; 16],
    stk: [0; 16],
    irk: [0; 16],
    has_irk: 0,
    init: 0,
    mrand: [0; 16],
    tk: [0; 16],
    mitm: 0,
    auth: 0,
    t0: 0,
    keys: ble_keys {
        has: 0,
        ltk: [0; 16],
        rand: [0; 8],
        ediv: 0,
        irk: [0; 16],
        id: [0; 6],
        id_rand: 0,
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
    IdentityInfo(&'a [u8; 16]),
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
        SMP_ID_INFO => Command::IdentityInfo(data.try_into().map_err(invalid)?),
        SMP_ID_ADDR => {
            let [kind, addr @ ..] = data else {
                return Err(SMP_E_INVALID);
            };
            Command::IdentityAddress(kind & 1, addr.try_into().map_err(invalid)?)
        }
        SMP_SIGN_INFO if data.len() == 16 => Command::SigningInfo,
        SMP_SIGN_INFO => return Err(SMP_E_INVALID),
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

fn smp_own_irk(own: &[u8; 6]) -> [u8; 16] {
    // Preserve the address-based IRK derivation from the original stack.
    let mut input = [0; 16];
    input[..6].copy_from_slice(own);
    ble_aes128(b"Optimist IRK v1\0", &input)
}

fn command16(op: u8, value: &[u8; 16]) -> [u8; 17] {
    let mut packet = [0; 17];
    packet[0] = op;
    packet[1..].copy_from_slice(value);
    packet
}

impl super::Stack {
    fn smp_init_busy(&self) -> bool {
        self.security.init != 0 && self.security.st >= I_RSP
    }

    pub(super) fn pairing_stage(&self) -> Option<super::PairingStage> {
        use super::PairingStage;

        match self.security.st {
            I_RSP => Some(PairingStage::Response),
            I_CONFIRM => Some(PairingStage::Confirm),
            I_RANDOM => Some(PairingStage::Random),
            I_ENC => Some(PairingStage::Encryption),
            I_KEYS => Some(PairingStage::Keys),
            _ => None,
        }
    }

    /// Return a passkey only while the user needs to enter its six digits.
    #[must_use]
    pub fn passkey(&self) -> Option<u32> {
        if self.smp_init_busy() {
            self.security.passkey
        } else {
            None
        }
    }
}

impl<R: crate::Radio> super::Session<'_, R> {
    fn smp_send(&mut self, packet: &[u8]) {
        self.ble_ll_send(L2CAP_CID_SMP as u16, packet);
    }

    fn smp_fail(&mut self, why: u8) {
        self.smp_send(&[SMP_FAILED, why]);
    }

    pub(super) fn ble_smp_reset(&mut self) {
        self.state.security = INITIAL;
    }

    pub(super) fn ble_smp_connected(&mut self) {
        self.ble_smp_reset();
    }

    fn smp_c1(&self, random: &[u8; 16]) -> [u8; 16] {
        let mut own = [0; 6];
        let mut peer = [0; 6];
        let types = self.ble_ll_addrs(&mut own, &mut peer);
        let local = (types & 1, &own);
        let remote = ((types >> 1) & 1, &peer);

        // The initiator's address always goes first. The responder only
        // supports Just Works and therefore uses an all-zero temporary key.
        let (key, initiator, responder) = if self.state.security.init != 0 {
            (&self.state.security.tk, local, remote)
        } else {
            (&[0; 16], remote, local)
        };
        ble_smp_c1(
            key,
            random,
            &self.state.security.preq,
            &self.state.security.pres,
            initiator,
            responder,
        )
    }

    fn smp_init_send(&mut self, packet: &[u8]) {
        self.smp_send(packet);
        self.state.security.t0 = self.radio.time_us();
    }

    fn smp_init_fail(&mut self, why: u8, send: bool) {
        if send {
            self.smp_fail(why);
        }
        self.state.security.st = S_IDLE;
        self.state.security.passkey = None;
        self.ble_central_paired(0, why, self.state.security.auth);
    }

    pub(super) fn ble_smp_pair(&mut self, mitm: i32) {
        if self.state.smp_init_busy() {
            return;
        }
        self.ble_smp_reset();
        self.state.security.init = 1;
        self.state.security.mitm = u8::from(mitm != 0);
        // Request bonding and MITM protection. Both ends can distribute
        // encryption and identity keys, with a maximum key size of 16 bytes.
        let request = [SMP_PAIR_REQ, IO_DISPLAY_ONLY, 0, 0x05, 16, 0x03, 0x03];
        self.state.security.preq = request;
        self.smp_init_send(&request);
        self.state.security.st = I_RSP;
    }

    fn smp_init_rsp(&mut self, p: &[u8; 7]) {
        let can_enter_passkey = matches!(p[1], IO_KEYBOARD_ONLY | IO_KEYBOARD_DISPLAY);
        if !(7..=16).contains(&p[4]) {
            self.smp_init_fail(SMP_E_KEY_SIZE, true);
            return;
        }
        if self.state.security.mitm != 0 && !can_enter_passkey {
            self.smp_init_fail(SMP_E_AUTH_REQ, true);
            return;
        }
        self.state.security.pres = *p;
        self.state.security.key_size = p[4];
        self.state.security.bond = u8::from(p[3] & 3 == 1);
        self.state.security.ours = p[5] & self.state.security.preq[5];
        self.state.security.theirs = p[6] & self.state.security.preq[6];
        if can_enter_passkey {
            let mut bytes = [0; 4];
            self.radio.rand(&mut bytes);
            let passkey = u32::from_le_bytes(bytes) % 1_000_000;
            self.state.security.passkey = Some(passkey);
            self.state.security.tk = ble_smp_passkey_tk(passkey);
            self.state.security.auth = 1;
        }
        let mut random = [0; 16];
        self.radio.rand(&mut random);
        self.state.security.mrand = random;
        self.smp_init_send(&command16(SMP_CONFIRM, &self.smp_c1(&random)));
        self.state.security.st = I_CONFIRM;
    }

    fn smp_init_confirm(&mut self, confirm: &[u8; 16]) {
        self.state.security.mconf = *confirm;
        self.smp_init_send(&command16(SMP_RANDOM, &self.state.security.mrand));
        self.state.security.st = I_RANDOM;
    }

    fn smp_init_random(&mut self, random: &[u8; 16]) {
        if self.smp_c1(random) != self.state.security.mconf {
            self.smp_init_fail(SMP_E_CONFIRM, true);
            return;
        }
        self.state.security.passkey = None;
        let stk = ble_smp_s1(&self.state.security.tk, random, &self.state.security.mrand);
        let stk = smp_cut(stk, self.state.security.key_size);
        self.state.security.stk = stk;
        self.state.security.st = I_ENC;
        self.ble_ll_start_enc(&stk, &[0; 8], 0);
    }

    // Send both halves of each negotiated key before clearing our mask.
    // Only the responder saves its own LTK for subsequent reconnections.
    fn smp_our_keys(&mut self, responder: bool) {
        if self.state.security.ours & 1 != 0 {
            let mut key = [0; 16];
            self.radio.rand(&mut key);
            let ltk = smp_cut(key, self.state.security.key_size);
            let mut id = [0; 11];
            id[0] = SMP_MASTER_ID;
            self.radio.rand(&mut id[1..]);
            self.smp_send(&command16(SMP_ENC_INFO, &ltk));
            self.smp_send(&id);
            if responder {
                let [_, lo, hi, rand @ ..] = id;
                let ediv = u16::from_le_bytes([lo, hi]);
                self.ble_host_set_key(&rand, ediv, &ltk);
                self.ble_app_bond(&rand, ediv, &ltk);
            }
        }
        if self.state.security.ours & 2 != 0 {
            let mut own = [0; 6];
            let mut peer = [0; 6];
            let kind = self.ble_ll_addrs(&mut own, &mut peer) & 1;
            let mut id = [0; 8];
            id[0] = SMP_ID_ADDR;
            id[1] = kind;
            id[2..].copy_from_slice(&own);
            self.smp_send(&command16(SMP_ID_INFO, &smp_own_irk(&own)));
            self.smp_send(&id);
        }
        self.state.security.ours = 0;
    }

    fn smp_init_keys_if_done(&mut self) {
        if self.state.security.st != I_KEYS || self.state.security.theirs & 7 != 0 {
            return;
        }
        self.smp_our_keys(false);
        self.state.security.st = S_IDLE;
        if self.state.security.bond != 0 && self.state.security.keys.has != 0 {
            if self.state.security.auth != 0 {
                self.state.security.keys.has |= 4;
            }
            let keys = self.state.security.keys;
            self.ble_app_central_keys(&keys);
        }
        self.ble_central_paired(1, 0, self.state.security.auth);
    }

    fn smp_init_their_key(&mut self, command: Command<'_>) {
        match command {
            Command::EncryptionInfo(ltk) => {
                self.state.security.keys.ltk = *ltk;
                return;
            }
            Command::MasterId(ediv, rand) => {
                self.state.security.keys.ediv = ediv;
                self.state.security.keys.rand = *rand;
                self.state.security.keys.has |= 1;
                self.state.security.theirs &= !1;
            }
            Command::IdentityInfo(irk) => {
                self.state.security.keys.irk = *irk;
                return;
            }
            Command::IdentityAddress(kind, addr) => {
                self.state.security.keys.id = *addr;
                self.state.security.keys.id_rand = kind;
                self.state.security.keys.has |= 2;
                self.state.security.theirs &= !2;
            }
            Command::SigningInfo => self.state.security.theirs &= !4,
            _ => return,
        }
        self.smp_init_keys_if_done();
    }

    fn smp_init_rx(&mut self, command: Command<'_>) {
        let busy = self.state.smp_init_busy();
        match command {
            Command::SecurityRequest(auth) => {
                if !busy {
                    self.ble_central_sec_req(auth);
                }
            }
            Command::Failed(reason) => {
                let phase = if !busy {
                    0
                } else if self.state.security.st == I_RSP {
                    1
                } else {
                    2
                };
                if self.ble_central_late_fail(reason, phase) == 0 && self.state.smp_init_busy() {
                    self.smp_init_fail(reason, false);
                }
            }
            Command::Response(response) if busy && self.state.security.st == I_RSP => {
                self.smp_init_rsp(response)
            }
            Command::Confirm(confirm) if busy && self.state.security.st == I_CONFIRM => {
                self.smp_init_confirm(confirm)
            }
            Command::Random(random) if busy && self.state.security.st == I_RANDOM => {
                self.smp_init_random(random)
            }
            Command::Response(_) | Command::Confirm(_) | Command::Random(_) => {
                if busy {
                    self.smp_init_fail(SMP_E_UNSPEC, true);
                }
            }
            _ if self.state.security.init != 0
                && self.state.security.st == I_KEYS
                && self.state.encrypted() =>
            {
                self.smp_init_their_key(command)
            }
            _ => {}
        }
    }

    pub(super) fn smp_init_rsp_late(&mut self, now: u32) -> i32 {
        if self.state.security.init == 0
            || self.state.security.st != I_RSP
            || now.wrapping_sub(self.state.security.t0) <= 5_000_000
        {
            return 0;
        }
        self.state.security.st = S_IDLE;
        1
    }

    pub(super) fn smp_init_timed_out(&mut self, now: u32) -> i32 {
        if !self.state.smp_init_busy() || now.wrapping_sub(self.state.security.t0) <= 30_000_000 {
            return 0;
        }
        self.state.security.st = S_IDLE;
        self.state.security.passkey = None;
        1
    }

    fn smp_pair_req(&mut self, p: &[u8; 7]) {
        self.ble_smp_reset();
        if !(7..=16).contains(&p[4]) {
            self.smp_fail(SMP_E_KEY_SIZE);
            return;
        }
        self.state.security.bond = u8::from(p[3] & 3 == 1);
        self.state.security.key_size = p[4];
        self.state.security.preq = *p;
        if self.state.security.bond != 0 {
            self.state.security.theirs = p[5] & 7;
            self.state.security.ours = p[6] & 3;
        }
        let response = [
            SMP_PAIR_RSP,
            3,
            0,
            self.state.security.bond,
            16,
            self.state.security.theirs,
            self.state.security.ours,
        ];
        self.state.security.pres = response;
        self.smp_send(&response);
        self.state.security.st = S_CONFIRM;
    }

    fn smp_confirm(&mut self, confirm: &[u8; 16]) {
        self.state.security.mconf = *confirm;
        let mut random = [0; 16];
        self.radio.rand(&mut random);
        self.state.security.srand = random;
        self.smp_send(&command16(SMP_CONFIRM, &self.smp_c1(&random)));
        self.state.security.st = S_RANDOM;
    }

    fn smp_random(&mut self, random: &[u8; 16]) {
        if self.smp_c1(random) != self.state.security.mconf {
            self.state.security.st = S_IDLE;
            self.smp_fail(SMP_E_CONFIRM);
            return;
        }
        self.smp_send(&command16(SMP_RANDOM, &self.state.security.srand));
        let stk = ble_smp_s1(&[0; 16], &self.state.security.srand, random);
        self.state.security.stk = smp_cut(stk, self.state.security.key_size);
        self.state.security.st = S_ENC;
    }

    fn smp_done_if(&mut self) {
        if self.state.security.st == S_KEYS && self.state.security.theirs == 0 {
            self.state.security.st = S_IDLE;
        }
    }

    pub(super) fn ble_host_encrypted(&mut self) {
        if self.ble_ll_central() != 0 {
            if self.state.security.init != 0 && self.state.security.st == I_ENC {
                self.state.security.st = I_KEYS;
                self.smp_init_keys_if_done();
            } else {
                self.ble_central_encrypted();
            }
        } else if self.state.security.st == S_ENC {
            self.state.security.st = S_KEYS;
            self.smp_our_keys(true);
            self.smp_done_if();
        }
    }

    pub(super) fn ble_smp_stk(&self, rand: &[u8; 8], ediv: u16, ltk: &mut [u8; 16]) -> i32 {
        if self.state.security.st != S_ENC || ediv != 0 || *rand != [0; 8] {
            return 0;
        }
        *ltk = self.state.security.stk;
        1
    }

    fn smp_their_key(&mut self, command: Command<'_>) {
        if self.state.security.st != S_KEYS {
            return;
        }
        match command {
            Command::IdentityInfo(irk) => {
                self.state.security.irk = *irk;
                self.state.security.has_irk = 1;
            }
            Command::IdentityAddress(kind, addr) => {
                if self.state.security.has_irk != 0 && self.state.security.theirs & 2 != 0 {
                    let irk = self.state.security.irk;
                    self.ble_app_peer_id(&irk, addr, kind);
                }
                self.state.security.theirs &= !2;
            }
            Command::MasterId(_, _) => self.state.security.theirs &= !1,
            Command::SigningInfo => self.state.security.theirs &= !4,
            _ => {}
        }
        self.smp_done_if();
    }

    pub(super) fn ble_smp_rx(&mut self, packet: &[u8]) {
        let Some(&op) = packet.first() else { return };
        let central = self.ble_ll_central() != 0;
        if self.pairing_allowed() == 0 {
            if central && op == SMP_SEC_REQ {
                self.smp_fail(SMP_E_NOT_SUPP);
                self.fm1_ble_need_pair();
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
                if self.state.smp_init_busy() {
                    self.smp_init_fail(reason, true);
                }
            }
            Err(reason) => {
                self.state.security.st = S_IDLE;
                self.smp_fail(reason);
            }
            Ok(command) if central => self.smp_init_rx(command),
            Ok(Command::Request(request)) => self.smp_pair_req(request),
            Ok(Command::Confirm(confirm)) if self.state.security.st == S_CONFIRM => {
                self.smp_confirm(confirm)
            }
            Ok(Command::Random(random)) if self.state.security.st == S_RANDOM => {
                self.smp_random(random)
            }
            Ok(Command::Confirm(_) | Command::Random(_)) => {
                self.state.security.st = S_IDLE;
                self.smp_fail(SMP_E_UNSPEC);
            }
            Ok(Command::Failed(_)) => self.state.security.st = S_IDLE,
            Ok(command) => self.smp_their_key(command),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stack::{PairingStage, simulation::Peer};

    #[test]
    fn passkey_is_local_to_the_pairing_link() {
        let mut peer = Peer::new();
        peer.enable_pairing();
        peer.stack().start(&Peer::ADDR, true);
        assert!(peer.stack().connect(&Peer::REMOTE, true, true));
        peer.stack().central_connected();

        // A keyboard requesting authenticated pairing needs a passkey
        // displayed by the central while it waits for Pairing Confirm.
        peer.rx(&[2, 6, 2, 0, 6, 0, SMP_SEC_REQ, 5]);
        assert_eq!(peer.state.encryption().2, Some(PairingStage::Response));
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
        assert_eq!(peer.state.encryption().2, Some(PairingStage::Confirm));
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

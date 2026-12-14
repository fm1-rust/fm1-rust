// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Security Manager Protocol (SMP) initiator and responder state machines.

use super::adapter::{ble_app_bond, ble_app_central_keys, ble_app_peer_id};
use super::central::{
    ble_central_encrypted, ble_central_late_fail, ble_central_paired, ble_central_sec_req,
    fm1_ble_need_pair,
};
use super::crypto::{ble_aes128, ble_smp_c1, ble_smp_passkey_tk, ble_smp_s1};
use super::host::{L2CAP_CID_SMP, ble_host_set_key};
use super::initiator::{ble_ll_central, ble_ll_start_enc};
use super::link::{ble_ll_addrs, ble_ll_encrypted, ble_ll_send};
use super::radio::{ble_hw_rand, ble_hw_time_us};
use crate::platform::fm1_ble_pairing_allowed;

#[derive(Copy, Clone)]
#[repr(C)]
struct PairingState {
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

const RESET: PairingState = PairingState {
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

static mut bsmp: PairingState = RESET;
static mut smp_passkey: u32 = u32::MAX;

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

unsafe fn smp_send(packet: &[u8]) {
    ble_ll_send(L2CAP_CID_SMP as u16, packet);
}

unsafe fn smp_fail(why: u8) {
    smp_send(&[SMP_FAILED, why]);
}

pub(super) unsafe fn ble_smp_reset() {
    bsmp = RESET;
    smp_passkey = u32::MAX;
}

pub(super) unsafe fn ble_smp_connected() {
    ble_smp_reset();
}

// Negotiation accepts key lengths from 7 through 16. Keep only the
// low octets of the little-endian encryption key.
fn smp_cut(mut key: [u8; 16], key_size: u8) -> [u8; 16] {
    key[usize::from(key_size)..].fill(0);
    key
}

unsafe fn smp_c1(random: &[u8; 16]) -> [u8; 16] {
    let mut own = [0; 6];
    let mut peer = [0; 6];
    let types = ble_ll_addrs(&mut own, &mut peer);
    let local = (types & 1, &own);
    let remote = ((types >> 1) & 1, &peer);

    // The initiator's address always goes first. The responder only
    // supports Just Works and therefore uses an all-zero temporary key.
    let (key, initiator, responder) = if bsmp.init != 0 {
        (bsmp.tk, local, remote)
    } else {
        ([0; 16], remote, local)
    };
    ble_smp_c1(
        &key,
        random,
        &{ bsmp.preq },
        &{ bsmp.pres },
        initiator,
        responder,
    )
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

unsafe fn smp_init_busy() -> bool {
    bsmp.init != 0 && bsmp.st >= I_RSP
}

unsafe fn smp_init_send(packet: &[u8]) {
    smp_send(packet);
    bsmp.t0 = ble_hw_time_us();
}

unsafe fn smp_init_fail(why: u8, send: bool) {
    if send {
        smp_fail(why);
    }
    bsmp.st = S_IDLE;
    smp_passkey = u32::MAX;
    ble_central_paired(0, why, bsmp.auth);
}

pub(super) unsafe fn ble_smp_pair(mitm: i32) {
    if smp_init_busy() {
        return;
    }
    ble_smp_reset();
    bsmp.init = 1;
    bsmp.mitm = u8::from(mitm != 0);
    // Request bonding and MITM protection. Both ends can distribute
    // encryption and identity keys, with a maximum key size of 16 bytes.
    let request = [SMP_PAIR_REQ, IO_DISPLAY_ONLY, 0, 0x05, 16, 0x03, 0x03];
    bsmp.preq = request;
    smp_init_send(&request);
    bsmp.st = I_RSP;
}

unsafe fn smp_init_rsp(p: &[u8; 7]) {
    let passkey = matches!(p[1], IO_KEYBOARD_ONLY | IO_KEYBOARD_DISPLAY);
    if !(7..=16).contains(&p[4]) {
        smp_init_fail(SMP_E_KEY_SIZE, true);
        return;
    }
    if bsmp.mitm != 0 && !passkey {
        smp_init_fail(SMP_E_AUTH_REQ, true);
        return;
    }
    bsmp.pres = *p;
    bsmp.key_size = p[4];
    bsmp.bond = u8::from(p[3] & 3 == 1);
    bsmp.ours = p[5] & bsmp.preq[5];
    bsmp.theirs = p[6] & bsmp.preq[6];
    if passkey {
        let mut bytes = [0; 4];
        ble_hw_rand(&mut bytes);
        smp_passkey = u32::from_le_bytes(bytes) % 1_000_000;
        bsmp.tk = ble_smp_passkey_tk(smp_passkey);
        bsmp.auth = 1;
    }
    let mut random = [0; 16];
    ble_hw_rand(&mut random);
    bsmp.mrand = random;
    smp_init_send(&command16(SMP_CONFIRM, &smp_c1(&random)));
    bsmp.st = I_CONFIRM;
}

unsafe fn smp_init_confirm(confirm: &[u8; 16]) {
    bsmp.mconf = *confirm;
    smp_init_send(&command16(SMP_RANDOM, &{ bsmp.mrand }));
    bsmp.st = I_RANDOM;
}

unsafe fn smp_init_random(random: &[u8; 16]) {
    if smp_c1(random) != bsmp.mconf {
        smp_init_fail(SMP_E_CONFIRM, true);
        return;
    }
    smp_passkey = u32::MAX;
    let stk = ble_smp_s1(&{ bsmp.tk }, random, &{ bsmp.mrand });
    bsmp.stk = smp_cut(stk, bsmp.key_size);
    bsmp.st = I_ENC;
    ble_ll_start_enc(&{ bsmp.stk }, &[0; 8], 0);
}

// Send both halves of each negotiated key before clearing our mask.
// Only the responder saves its own LTK for subsequent reconnections.
unsafe fn smp_our_keys(responder: bool) {
    if bsmp.ours & 1 != 0 {
        let mut key = [0; 16];
        ble_hw_rand(&mut key);
        let ltk = smp_cut(key, bsmp.key_size);
        let mut id = [0; 11];
        id[0] = SMP_MASTER_ID;
        ble_hw_rand(&mut id[1..]);
        smp_send(&command16(SMP_ENC_INFO, &ltk));
        smp_send(&id);
        if responder {
            let [_, lo, hi, rand @ ..] = id;
            let ediv = u16::from_le_bytes([lo, hi]);
            ble_host_set_key(&rand, ediv, &ltk);
            ble_app_bond(&rand, ediv, &ltk);
        }
    }
    if bsmp.ours & 2 != 0 {
        let mut own = [0; 6];
        let mut peer = [0; 6];
        let kind = ble_ll_addrs(&mut own, &mut peer) & 1;
        let mut id = [0; 8];
        id[0] = SMP_ID_ADDR;
        id[1] = kind;
        id[2..].copy_from_slice(&own);
        smp_send(&command16(SMP_ID_INFO, &smp_own_irk(&own)));
        smp_send(&id);
    }
    bsmp.ours = 0;
}

unsafe fn smp_init_keys_if_done() {
    if bsmp.st != I_KEYS || bsmp.theirs & 7 != 0 {
        return;
    }
    smp_our_keys(false);
    bsmp.st = S_IDLE;
    if bsmp.bond != 0 && bsmp.keys.has != 0 {
        if bsmp.auth != 0 {
            bsmp.keys.has |= 4;
        }
        ble_app_central_keys(&{ bsmp.keys });
    }
    ble_central_paired(1, 0, bsmp.auth);
}

unsafe fn smp_init_their_key(command: Command<'_>) {
    match command {
        Command::EncryptionInfo(ltk) => {
            bsmp.keys.ltk = *ltk;
            return;
        }
        Command::MasterId(ediv, rand) => {
            bsmp.keys.ediv = ediv;
            bsmp.keys.rand = *rand;
            bsmp.keys.has |= 1;
            bsmp.theirs &= !1;
        }
        Command::IdentityInfo(irk) => {
            bsmp.keys.irk = *irk;
            return;
        }
        Command::IdentityAddress(kind, addr) => {
            bsmp.keys.id = *addr;
            bsmp.keys.id_rand = kind;
            bsmp.keys.has |= 2;
            bsmp.theirs &= !2;
        }
        Command::SigningInfo => bsmp.theirs &= !4,
        _ => return,
    }
    smp_init_keys_if_done();
}

unsafe fn smp_init_rx(command: Command<'_>) {
    let busy = smp_init_busy();
    match command {
        Command::SecurityRequest(auth) => {
            if !busy {
                ble_central_sec_req(auth);
            }
        }
        Command::Failed(reason) => {
            let phase = if !busy {
                0
            } else if bsmp.st == I_RSP {
                1
            } else {
                2
            };
            if ble_central_late_fail(reason, phase) == 0 && smp_init_busy() {
                smp_init_fail(reason, false);
            }
        }
        Command::Response(response) if busy && bsmp.st == I_RSP => smp_init_rsp(response),
        Command::Confirm(confirm) if busy && bsmp.st == I_CONFIRM => smp_init_confirm(confirm),
        Command::Random(random) if busy && bsmp.st == I_RANDOM => smp_init_random(random),
        Command::Response(_) | Command::Confirm(_) | Command::Random(_) => {
            if busy {
                smp_init_fail(SMP_E_UNSPEC, true);
            }
        }
        _ if bsmp.init != 0 && bsmp.st == I_KEYS && ble_ll_encrypted() != 0 => {
            smp_init_their_key(command)
        }
        _ => {}
    }
}

pub(super) unsafe fn smp_init_rsp_late(now: u32) -> i32 {
    if bsmp.init == 0 || bsmp.st != I_RSP || now.wrapping_sub(bsmp.t0) <= 5_000_000 {
        return 0;
    }
    bsmp.st = S_IDLE;
    1
}

pub(super) unsafe fn smp_init_timed_out(now: u32) -> i32 {
    if !smp_init_busy() || now.wrapping_sub(bsmp.t0) <= 30_000_000 {
        return 0;
    }
    bsmp.st = S_IDLE;
    smp_passkey = u32::MAX;
    1
}

pub(super) unsafe fn pairing_stage() -> Option<super::PairingStage> {
    use super::PairingStage;

    match bsmp.st {
        I_RSP => Some(PairingStage::Response),
        I_CONFIRM => Some(PairingStage::Confirm),
        I_RANDOM => Some(PairingStage::Random),
        I_ENC => Some(PairingStage::Encryption),
        I_KEYS => Some(PairingStage::Keys),
        _ => None,
    }
}

pub(super) unsafe fn ble_central_passkey() -> u32 {
    if smp_init_busy() {
        smp_passkey
    } else {
        u32::MAX
    }
}

unsafe fn smp_pair_req(p: &[u8; 7]) {
    ble_smp_reset();
    if !(7..=16).contains(&p[4]) {
        smp_fail(SMP_E_KEY_SIZE);
        return;
    }
    bsmp.bond = u8::from(p[3] & 3 == 1);
    bsmp.key_size = p[4];
    bsmp.preq = *p;
    if bsmp.bond != 0 {
        bsmp.theirs = p[5] & 7;
        bsmp.ours = p[6] & 3;
    }
    let response = [SMP_PAIR_RSP, 3, 0, bsmp.bond, 16, bsmp.theirs, bsmp.ours];
    bsmp.pres = response;
    smp_send(&response);
    bsmp.st = S_CONFIRM;
}

unsafe fn smp_confirm(confirm: &[u8; 16]) {
    bsmp.mconf = *confirm;
    let mut random = [0; 16];
    ble_hw_rand(&mut random);
    bsmp.srand = random;
    smp_send(&command16(SMP_CONFIRM, &smp_c1(&random)));
    bsmp.st = S_RANDOM;
}

unsafe fn smp_random(random: &[u8; 16]) {
    if smp_c1(random) != bsmp.mconf {
        bsmp.st = S_IDLE;
        smp_fail(SMP_E_CONFIRM);
        return;
    }
    smp_send(&command16(SMP_RANDOM, &{ bsmp.srand }));
    let stk = ble_smp_s1(&[0; 16], &{ bsmp.srand }, random);
    bsmp.stk = smp_cut(stk, bsmp.key_size);
    bsmp.st = S_ENC;
}

unsafe fn smp_done_if() {
    if bsmp.st == S_KEYS && bsmp.theirs == 0 {
        bsmp.st = S_IDLE;
    }
}

pub(super) unsafe fn ble_host_encrypted() {
    if ble_ll_central() != 0 {
        if bsmp.init != 0 && bsmp.st == I_ENC {
            bsmp.st = I_KEYS;
            smp_init_keys_if_done();
        } else {
            ble_central_encrypted();
        }
    } else if bsmp.st == S_ENC {
        bsmp.st = S_KEYS;
        smp_our_keys(true);
        smp_done_if();
    }
}

pub(super) unsafe fn ble_smp_stk(rand: &[u8; 8], ediv: u16, ltk: &mut [u8; 16]) -> i32 {
    if bsmp.st != S_ENC || ediv != 0 || *rand != [0; 8] {
        return 0;
    }
    *ltk = bsmp.stk;
    1
}

unsafe fn smp_their_key(command: Command<'_>) {
    if bsmp.st != S_KEYS {
        return;
    }
    match command {
        Command::IdentityInfo(irk) => {
            bsmp.irk = *irk;
            bsmp.has_irk = 1;
        }
        Command::IdentityAddress(kind, addr) => {
            if bsmp.has_irk != 0 && bsmp.theirs & 2 != 0 {
                ble_app_peer_id(&{ bsmp.irk }, addr, kind);
            }
            bsmp.theirs &= !2;
        }
        Command::MasterId(_, _) => bsmp.theirs &= !1,
        Command::SigningInfo => bsmp.theirs &= !4,
        _ => {}
    }
    smp_done_if();
}

pub(super) unsafe fn ble_smp_rx(packet: &[u8]) {
    let Some(&op) = packet.first() else { return };
    let central = ble_ll_central() != 0;
    if fm1_ble_pairing_allowed() == 0 {
        if central && op == SMP_SEC_REQ {
            smp_fail(SMP_E_NOT_SUPP);
            fm1_ble_need_pair();
        } else if !central && op == SMP_PAIR_REQ {
            smp_fail(SMP_E_NOT_SUPP);
        }
        return;
    }
    match decode(packet, central) {
        // The responder ignores initiator-only commands. The initiator
        // rejects an unsupported opcode even if it is not pairing.
        Err(SMP_E_CMD) if !central && matches!(op, SMP_SEC_REQ | SMP_PAIR_RSP) => {}
        Err(SMP_E_CMD) => smp_fail(SMP_E_CMD),
        Err(reason) if central => {
            if smp_init_busy() {
                smp_init_fail(reason, true);
            }
        }
        Err(reason) => {
            bsmp.st = S_IDLE;
            smp_fail(reason);
        }
        Ok(command) if central => smp_init_rx(command),
        Ok(Command::Request(request)) => smp_pair_req(request),
        Ok(Command::Confirm(confirm)) if bsmp.st == S_CONFIRM => smp_confirm(confirm),
        Ok(Command::Random(random)) if bsmp.st == S_RANDOM => smp_random(random),
        Ok(Command::Confirm(_) | Command::Random(_)) => {
            bsmp.st = S_IDLE;
            smp_fail(SMP_E_UNSPEC);
        }
        Ok(Command::Failed(_)) => bsmp.st = S_IDLE,
        Ok(command) => smp_their_key(command),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

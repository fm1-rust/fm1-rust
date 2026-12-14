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
use super::prim::{ble_copy, ble_eq, ble_rd16, ble_zero};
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
const S_IDLE: u32 = 0;
const S_KEYS: u32 = 4;
const SMP_SIGN_INFO: u32 = 10;
const SMP_ID_ADDR: u32 = 9;
const SMP_MASTER_ID: u32 = 7;
const SMP_ID_INFO: u32 = 8;
const SMP_FAILED: u32 = 5;
const S_ENC: u32 = 3;
const SMP_RANDOM: u32 = 4;
const SMP_E_CONFIRM: u32 = 4;
const S_RANDOM: u32 = 2;
const SMP_CONFIRM: u32 = 3;
const SMP_E_UNSPEC: u32 = 8;
const S_CONFIRM: u32 = 1;
const SMP_PAIR_RSP: u32 = 2;
const SMP_E_KEY_SIZE: u32 = 6;
const SMP_PAIR_REQ: u32 = 1;
const SMP_E_INVALID: u32 = 10;
const SMP_E_CMD: u32 = 7;
const SMP_SEC_REQ: u32 = 11;
const SMP_ENC_INFO: u32 = 6;
const I_KEYS: u32 = 14;
const I_ENC: u32 = 13;
const I_RANDOM: u32 = 12;
const I_CONFIRM: u32 = 11;
const IO_KEYBOARD_DISPLAY: u32 = 4;
const IO_KEYBOARD_ONLY: u32 = 2;
const SMP_E_AUTH_REQ: u32 = 3;
const I_RSP: u32 = 10;
const IO_DISPLAY_ONLY: u32 = 0;
const SMP_E_NOT_SUPP: u32 = 5;

unsafe fn smp_send(p: *const u8, n: u16) {
    ble_ll_send(L2CAP_CID_SMP as u16, p, n);
}

unsafe fn smp_fail(why: u8) {
    let mut f: [u8; 2] = [0; 2];
    f[0] = SMP_FAILED as u8;
    f[1] = why;
    smp_send(&raw mut f as *mut u8, 2);
}

static mut bsmp: PairingState = PairingState {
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

static mut smp_passkey: u32 = 0xffffffffu32;

pub(super) unsafe fn ble_smp_reset() {
    ble_zero(&raw mut bsmp as *mut u8, size_of::<PairingState>() as u32);
    smp_passkey = 0xffffffff;
}

pub(super) unsafe fn ble_smp_connected() {
    ble_smp_reset();
    if ble_ll_central() != 0 {
        return;
    }
}

unsafe fn smp_cut(k: *mut u8) {
    ble_zero(
        k.offset(bsmp.key_size as isize),
        16u32.wrapping_sub(bsmp.key_size as u32),
    );
}

unsafe fn smp_c1(r: *const u8, out: *mut u8) {
    static mut tk: [u8; 16] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    let mut own: [u8; 6] = [0; 6];
    let mut peer: [u8; 6] = [0; 6];
    let t: u8 = ble_ll_addrs(&raw mut own as *mut u8, &raw mut peer as *mut u8);
    if bsmp.init != 0 {
        ble_smp_c1(
            &raw mut bsmp.tk as *const u8,
            r,
            &raw mut bsmp.preq as *const u8,
            &raw mut bsmp.pres as *const u8,
            (t as u32 & 1u32) as u8,
            &raw mut own as *const u8,
            ((t as i32 >> 1) as u32 & 1u32) as u8,
            &raw mut peer as *const u8,
            out,
        );
        return;
    }
    ble_smp_c1(
        &raw const tk as *const u8,
        r,
        &raw mut bsmp.preq as *const u8,
        &raw mut bsmp.pres as *const u8,
        ((t as i32 >> 1) as u32 & 1u32) as u8,
        &raw mut peer as *const u8,
        (t as u32 & 1u32) as u8,
        &raw mut own as *const u8,
        out,
    );
}

unsafe fn smp_own_irk(irk: *mut u8) {
    static K: [u8; 16] = *b"Optimist IRK v1\0";
    let mut own: [u8; 6] = [0; 6];
    let mut peer: [u8; 6] = [0; 6];
    let mut in_0: [u8; 16] = [0; 16];
    ble_ll_addrs(&raw mut own as *mut u8, &raw mut peer as *mut u8);
    ble_zero(&raw mut in_0 as *mut u8, 16);
    ble_copy(&raw mut in_0 as *mut u8, &raw mut own as *mut u8, 6);
    ble_aes128(&raw const K as *const u8, &raw mut in_0 as *const u8, irk);
}

unsafe fn smp_init_busy() -> i32 {
    return (bsmp.init != 0 && bsmp.st as i32 >= I_RSP as i32) as i32;
}

unsafe fn smp_init_send(p: *const u8, n: u16) {
    smp_send(p, n);
    bsmp.t0 = ble_hw_time_us();
}

unsafe fn smp_init_fail(why: u8, send: i32) {
    if send != 0 {
        smp_fail(why);
    }
    bsmp.st = S_IDLE as u8;
    smp_passkey = 0xffffffff;

    ble_central_paired(0, why, bsmp.auth);
}

pub(super) unsafe fn ble_smp_pair(mitm: i32) {
    let r: *mut u8 = &raw mut bsmp.preq as *mut u8;
    if smp_init_busy() != 0 {
        return;
    }
    ble_smp_reset();
    bsmp.init = 1;
    bsmp.mitm = (mitm != 0) as u8;
    *r = SMP_PAIR_REQ as u8;
    *r.offset(1) = IO_DISPLAY_ONLY as u8;
    *r.offset(2) = 0;
    *r.offset(3) = (0x1u32 | 0x4u32) as u8;
    *r.offset(4) = 16;
    *r.offset(5) = (0x1u32 | 0x2u32) as u8;
    *r.offset(6) = (0x1u32 | 0x2u32) as u8;
    smp_init_send(r, 7);
    bsmp.st = I_RSP as u8;
}

unsafe fn smp_init_passkey_method(rsp: *const u8) -> i32 {
    return (*rsp.offset(1) as i32 == IO_KEYBOARD_ONLY as i32
        || *rsp.offset(1) as i32 == IO_KEYBOARD_DISPLAY as i32) as i32;
}

unsafe fn smp_init_rsp(p: *const u8) {
    let mut c: [u8; 17] = [0; 17];
    let mut k: [u8; 4] = [0; 4];
    let pk: i32 = smp_init_passkey_method(p);
    if (*p.offset(4) as u32) < 7 || *p.offset(4) as u32 > 16 {
        smp_init_fail(SMP_E_KEY_SIZE as u8, 1);
        return;
    }
    if bsmp.mitm != 0 && pk == 0 {
        smp_init_fail(SMP_E_AUTH_REQ as u8, 1);
        return;
    }
    ble_copy(&raw mut bsmp.pres as *mut u8, p, 7);
    bsmp.key_size = *p.offset(4);
    bsmp.bond = (*p.offset(3) as u32 & 3u32 == 0x1) as u8;
    bsmp.ours = (*p.offset(5) as i32 & bsmp.preq[5] as i32) as u8;
    bsmp.theirs = (*p.offset(6) as i32 & bsmp.preq[6] as i32) as u8;
    if pk != 0 {
        ble_hw_rand(&raw mut k as *mut u8, 4);
        smp_passkey =
            (k[0] as u32 | (k[1] as u32) << 8 | (k[2] as u32) << 16 | (k[3] as u32) << 24)
                .wrapping_rem(1000000);
        ble_smp_passkey_tk(smp_passkey, &raw mut bsmp.tk as *mut u8);
        bsmp.auth = 1;
    }
    ble_hw_rand(&raw mut bsmp.mrand as *mut u8, 16);
    c[0] = SMP_CONFIRM as u8;
    smp_c1(
        &raw mut bsmp.mrand as *const u8,
        (&raw mut c as *mut u8).offset(1),
    );
    smp_init_send(&raw mut c as *mut u8, 17);
    bsmp.st = I_CONFIRM as u8;
}

unsafe fn smp_init_confirm(p: *const u8) {
    let mut c: [u8; 17] = [0; 17];
    ble_copy(&raw mut bsmp.mconf as *mut u8, p.offset(1), 16);
    c[0] = SMP_RANDOM as u8;
    ble_copy(
        (&raw mut c as *mut u8).offset(1),
        &raw mut bsmp.mrand as *mut u8,
        16,
    );
    smp_init_send(&raw mut c as *mut u8, 17);
    bsmp.st = I_RANDOM as u8;
}

unsafe fn smp_init_random(p: *const u8) {
    static mut zero: [u8; 8] = [0, 0, 0, 0, 0, 0, 0, 0];
    let mut c: [u8; 16] = [0; 16];
    smp_c1(p.offset(1), &raw mut c as *mut u8);
    if ble_eq(&raw mut c as *mut u8, &raw mut bsmp.mconf as *mut u8, 16) == 0 {
        smp_init_fail(SMP_E_CONFIRM as u8, 1);
        return;
    }
    smp_passkey = 0xffffffff;
    ble_smp_s1(
        &raw mut bsmp.tk as *const u8,
        p.offset(1),
        &raw mut bsmp.mrand as *const u8,
        &raw mut bsmp.stk as *mut u8,
    );
    smp_cut(&raw mut bsmp.stk as *mut u8);
    bsmp.st = I_ENC as u8;
    ble_ll_start_enc(
        &raw mut bsmp.stk as *const u8,
        &raw const zero as *const u8,
        0,
    );
}

unsafe fn smp_init_our_keys() {
    let mut e: [u8; 17] = [0; 17];
    let mut m: [u8; 11] = [0; 11];
    if bsmp.ours as u32 & 0x1u32 != 0 {
        e[0] = SMP_ENC_INFO as u8;
        ble_hw_rand((&raw mut e as *mut u8).offset(1), 16);
        smp_cut((&raw mut e as *mut u8).offset(1));
        m[0] = SMP_MASTER_ID as u8;
        ble_hw_rand((&raw mut m as *mut u8).offset(1), 10);
        smp_send(&raw mut e as *mut u8, 17);
        smp_send(&raw mut m as *mut u8, 11);
    }
    if bsmp.ours as u32 & 0x2u32 != 0 {
        let mut own: [u8; 6] = [0; 6];
        let mut peer: [u8; 6] = [0; 6];
        let t: u8 = ble_ll_addrs(&raw mut own as *mut u8, &raw mut peer as *mut u8);
        e[0] = SMP_ID_INFO as u8;
        smp_own_irk((&raw mut e as *mut u8).offset(1));
        m[0] = SMP_ID_ADDR as u8;
        m[1] = (t as u32 & 1u32) as u8;
        ble_copy(
            (&raw mut m as *mut u8).offset(2),
            &raw mut own as *mut u8,
            6,
        );
        smp_send(&raw mut e as *mut u8, 17);
        smp_send(&raw mut m as *mut u8, 8);
    }
    bsmp.ours = 0;
    bsmp.st = S_IDLE as u8;

    if bsmp.bond != 0 && bsmp.keys.has != 0 {
        if bsmp.auth != 0 {
            bsmp.keys.has = (bsmp.keys.has as u32 | 4u32) as u8;
        }
        ble_app_central_keys(&raw mut bsmp.keys);
    }
    ble_central_paired(1, 0, bsmp.auth);
}

unsafe fn smp_init_keys_if_done() {
    if bsmp.st as i32 == I_KEYS as i32 && bsmp.theirs as u32 & (0x1u32 | 0x2u32 | 0x4u32) == 0 {
        smp_init_our_keys();
    }
}

unsafe fn smp_init_encrypted() {
    if bsmp.init != 0 && bsmp.st as i32 == I_ENC as i32 {
        bsmp.st = I_KEYS as u8;
        smp_init_keys_if_done();
        return;
    }
    ble_central_encrypted();
}

unsafe fn smp_init_their_key(p: *const u8) {
    let op: u8 = *p;
    match op as i32 {
        6 => {
            ble_copy(&raw mut bsmp.keys.ltk as *mut u8, p.offset(1), 16);
            return;
        }
        7 => {
            bsmp.keys.ediv = ble_rd16(p.offset(1));
            ble_copy(&raw mut bsmp.keys.rand as *mut u8, p.offset(3), 8);
            bsmp.keys.has = (bsmp.keys.has as u32 | 1u32) as u8;
            bsmp.theirs = (bsmp.theirs as i32 & !0x1u32 as u8 as i32) as u8;
        }
        8 => {
            ble_copy(&raw mut bsmp.keys.irk as *mut u8, p.offset(1), 16);
            return;
        }
        9 => {
            ble_copy(&raw mut bsmp.keys.id as *mut u8, p.offset(2), 6);
            bsmp.keys.id_rand = (*p.offset(1) as u32 & 1u32) as u8;
            bsmp.keys.has = (bsmp.keys.has as u32 | 2u32) as u8;
            bsmp.theirs = (bsmp.theirs as i32 & !0x2u32 as u8 as i32) as u8;
        }
        _ => {
            bsmp.theirs = (bsmp.theirs as i32 & !0x4u32 as u8 as i32) as u8;
        }
    }
    smp_init_keys_if_done();
}

unsafe fn smp_init_rx(p: *const u8, n: u16) {
    static mut LEN: [u8; 12] = [0, 0, 7, 17, 17, 2, 17, 11, 17, 8, 17, 2];
    let op: u8 = *p;
    let mut want: u8 = 0;
    if op as usize >= size_of::<[u8; 12]>() || LEN[op as usize] == 0 {
        smp_fail(SMP_E_CMD as u8);
        return;
    }
    if n as i32 != LEN[op as usize] as i32 {
        if smp_init_busy() != 0 {
            smp_init_fail(SMP_E_INVALID as u8, 1);
        }
        return;
    }
    match op as i32 {
        11 => {
            if smp_init_busy() == 0 {
                ble_central_sec_req(*p.offset(1));
            }
            return;
        }
        5 => {
            if !(ble_central_late_fail(
                *p.offset(1),
                if smp_init_busy() == 0 {
                    0i32
                } else if bsmp.st as i32 == I_RSP as i32 {
                    1i32
                } else {
                    2i32
                },
            ) != 0)
            {
                if smp_init_busy() != 0 {
                    smp_init_fail(*p.offset(1), 0);
                }
            }
            return;
        }
        2 | 3 | 4 => {
            want = (if op as i32 == SMP_PAIR_RSP as i32 {
                I_RSP as i32
            } else if op as i32 == SMP_CONFIRM as i32 {
                I_CONFIRM as i32
            } else {
                I_RANDOM as i32
            }) as u8;
            if bsmp.init == 0 || bsmp.st as i32 != want as i32 {
                if smp_init_busy() != 0 {
                    smp_init_fail(SMP_E_UNSPEC as u8, 1);
                }
                return;
            }
            if op as i32 == SMP_PAIR_RSP as i32 {
                smp_init_rsp(p);
            } else if op as i32 == SMP_CONFIRM as i32 {
                smp_init_confirm(p);
            } else {
                smp_init_random(p);
            }
            return;
        }
        _ => {
            if bsmp.init != 0 && bsmp.st as i32 == I_KEYS as i32 && ble_ll_encrypted() != 0 {
                smp_init_their_key(p);
            }
            return;
        }
    };
}

pub(super) unsafe fn smp_init_rsp_late(now: u32) -> i32 {
    if bsmp.init == 0 || bsmp.st as i32 != I_RSP as i32 || now.wrapping_sub(bsmp.t0) <= 5000000 {
        return 0;
    }
    bsmp.st = S_IDLE as u8;
    return 1;
}

pub(super) unsafe fn smp_init_timed_out(now: u32) -> i32 {
    if smp_init_busy() == 0 || now.wrapping_sub(bsmp.t0) <= 30000000 {
        return 0;
    }
    bsmp.st = S_IDLE as u8;
    smp_passkey = 0xffffffff;
    return 1;
}

pub(super) unsafe fn ble_central_passkey() -> u32 {
    return if bsmp.init != 0 && smp_init_busy() != 0 {
        smp_passkey
    } else {
        0xffffffffu32
    };
}

unsafe fn smp_pair_req(p: *const u8) {
    let r: *mut u8 = &raw mut bsmp.pres as *mut u8;
    ble_smp_reset();
    if (*p.offset(4) as u32) < 7 || *p.offset(4) as u32 > 16 {
        smp_fail(SMP_E_KEY_SIZE as u8);
        return;
    }
    bsmp.bond = (*p.offset(3) as u32 & 3u32 == 0x1) as u8;
    bsmp.key_size = *p.offset(4);
    ble_copy(&raw mut bsmp.preq as *mut u8, p, 7);
    *r = SMP_PAIR_RSP as u8;
    *r.offset(1) = 0x3;
    *r.offset(2) = 0;
    *r.offset(3) = (if bsmp.bond != 0 { 0x1u32 } else { 0u32 }) as u8;
    *r.offset(4) = 16;
    *r.offset(5) = (if bsmp.bond != 0 {
        (*p.offset(5) as u32 & (0x1u32 | 0x2u32 | 0x4u32)) as u8 as u32
    } else {
        0u32
    }) as u8;
    *r.offset(6) = (if bsmp.bond != 0 {
        (*p.offset(6) as u32 & (0x1u32 | 0x2u32)) as u8 as u32
    } else {
        0u32
    }) as u8;
    bsmp.theirs = *r.offset(5);
    bsmp.ours = *r.offset(6);
    smp_send(r, 7);
    bsmp.st = S_CONFIRM as u8;
}

unsafe fn smp_confirm(p: *const u8) {
    let mut c: [u8; 17] = [0; 17];
    ble_copy(&raw mut bsmp.mconf as *mut u8, p.offset(1), 16);
    ble_hw_rand(&raw mut bsmp.srand as *mut u8, 16);
    c[0] = SMP_CONFIRM as u8;
    smp_c1(
        &raw mut bsmp.srand as *const u8,
        (&raw mut c as *mut u8).offset(1),
    );
    smp_send(&raw mut c as *mut u8, 17);
    bsmp.st = S_RANDOM as u8;
}

unsafe fn smp_random(p: *const u8) {
    static mut tk: [u8; 16] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    let mut c: [u8; 17] = [0; 17];
    smp_c1(p.offset(1), (&raw mut c as *mut u8).offset(1));
    if ble_eq(
        (&raw mut c as *mut u8).offset(1),
        &raw mut bsmp.mconf as *mut u8,
        16,
    ) == 0
    {
        bsmp.st = S_IDLE as u8;
        smp_fail(SMP_E_CONFIRM as u8);
        return;
    }
    c[0] = SMP_RANDOM as u8;
    ble_copy(
        (&raw mut c as *mut u8).offset(1),
        &raw mut bsmp.srand as *mut u8,
        16,
    );
    smp_send(&raw mut c as *mut u8, 17);
    ble_smp_s1(
        &raw const tk as *const u8,
        &raw mut bsmp.srand as *const u8,
        p.offset(1),
        &raw mut bsmp.stk as *mut u8,
    );
    smp_cut(&raw mut bsmp.stk as *mut u8);
    bsmp.st = S_ENC as u8;
}

unsafe fn smp_done_if() {
    if bsmp.st as i32 == S_KEYS as i32 && bsmp.theirs == 0 {
        bsmp.st = S_IDLE as u8;
    }
}

unsafe fn smp_our_keys() {
    let mut e: [u8; 17] = [0; 17];
    let mut m: [u8; 11] = [0; 11];
    if bsmp.ours as u32 & 0x1u32 != 0 {
        e[0] = SMP_ENC_INFO as u8;
        ble_hw_rand((&raw mut e as *mut u8).offset(1), 16);
        smp_cut((&raw mut e as *mut u8).offset(1));
        m[0] = SMP_MASTER_ID as u8;
        ble_hw_rand((&raw mut m as *mut u8).offset(1), 10);
        smp_send(&raw mut e as *mut u8, 17);
        smp_send(&raw mut m as *mut u8, 11);
        ble_host_set_key(
            (&raw mut m as *mut u8).offset(3) as *const u8,
            ble_rd16((&raw mut m as *mut u8).offset(1)),
            (&raw mut e as *mut u8).offset(1) as *const u8,
        );
        ble_app_bond(
            (&raw mut m as *mut u8).offset(3) as *const u8,
            ble_rd16((&raw mut m as *mut u8).offset(1)),
            (&raw mut e as *mut u8).offset(1) as *const u8,
        );
    }
    if bsmp.ours as u32 & 0x2u32 != 0 {
        let mut own: [u8; 6] = [0; 6];
        let mut peer: [u8; 6] = [0; 6];
        let t: u8 = ble_ll_addrs(&raw mut own as *mut u8, &raw mut peer as *mut u8);
        e[0] = SMP_ID_INFO as u8;
        smp_own_irk((&raw mut e as *mut u8).offset(1));
        m[0] = SMP_ID_ADDR as u8;
        m[1] = (t as u32 & 1u32) as u8;
        ble_copy(
            (&raw mut m as *mut u8).offset(2),
            &raw mut own as *mut u8,
            6,
        );
        smp_send(&raw mut e as *mut u8, 17);
        smp_send(&raw mut m as *mut u8, 8);
    }
    bsmp.ours = 0;
}

pub(super) unsafe fn ble_host_encrypted() {
    if ble_ll_central() != 0 {
        smp_init_encrypted();
        return;
    }
    if bsmp.st as i32 != S_ENC as i32 {
        return;
    }
    bsmp.st = S_KEYS as u8;
    smp_our_keys();
    smp_done_if();
}

pub(super) unsafe fn ble_smp_stk(rand: *const u8, ediv: u16, ltk: *mut u8) -> i32 {
    static mut zero: [u8; 8] = [0, 0, 0, 0, 0, 0, 0, 0];
    if bsmp.st as i32 != S_ENC as i32
        || ediv != 0
        || ble_eq(rand, &raw const zero as *const u8, 8) == 0
    {
        return 0;
    }
    ble_copy(ltk, &raw mut bsmp.stk as *mut u8, 16);
    return 1;
}

unsafe fn smp_their_key(p: *const u8) {
    let op: u8 = *p;
    if bsmp.st as i32 != S_KEYS as i32 {
        return;
    }
    if op as i32 == SMP_ID_INFO as i32 {
        ble_copy(&raw mut bsmp.irk as *mut u8, p.offset(1), 16);
        bsmp.has_irk = 1;
    } else if op as i32 == SMP_ID_ADDR as i32
        && bsmp.has_irk != 0
        && bsmp.theirs as u32 & 0x2u32 != 0
    {
        ble_app_peer_id(
            &raw mut bsmp.irk as *const u8,
            p.offset(2),
            (*p.offset(1) as u32 & 1u32) as u8,
        );
    }
    if op as i32 == SMP_MASTER_ID as i32 {
        bsmp.theirs = (bsmp.theirs as i32 & !0x1u32 as u8 as i32) as u8;
    } else if op as i32 == SMP_ID_ADDR as i32 {
        bsmp.theirs = (bsmp.theirs as i32 & !0x2u32 as u8 as i32) as u8;
    } else if op as i32 == SMP_SIGN_INFO as i32 {
        bsmp.theirs = (bsmp.theirs as i32 & !0x4u32 as u8 as i32) as u8;
    }
    smp_done_if();
}

static SMP_LEN: [u8; 12] = [0, 7, 0, 17, 17, 2, 17, 11, 17, 8, 17, 0];

pub(super) unsafe fn ble_smp_rx(p: *const u8, n: u16) {
    let mut op: u8 = 0;
    if n == 0 {
        return;
    }
    op = *p;
    if fm1_ble_pairing_allowed() == 0 {
        if ble_ll_central() != 0 {
            if op as i32 == SMP_SEC_REQ as i32 {
                smp_fail(SMP_E_NOT_SUPP as u8);
                fm1_ble_need_pair();
            }
        } else if op as i32 == SMP_PAIR_REQ as i32 {
            smp_fail(SMP_E_NOT_SUPP as u8);
        }
        return;
    }
    if ble_ll_central() != 0 {
        smp_init_rx(p, n);
        return;
    }
    if op as usize >= size_of::<[u8; 12]>() || SMP_LEN[op as usize] == 0 {
        if op as i32 != SMP_SEC_REQ as i32 && op as i32 != SMP_PAIR_RSP as i32 {
            smp_fail(SMP_E_CMD as u8);
        }
        return;
    }
    if n as i32 != SMP_LEN[op as usize] as i32 {
        bsmp.st = S_IDLE as u8;
        smp_fail(SMP_E_INVALID as u8);
        return;
    }
    match op as i32 {
        1 => {
            smp_pair_req(p);
            return;
        }
        3 | 4 => {
            if bsmp.st as i32
                != (if op as i32 == SMP_CONFIRM as i32 {
                    S_CONFIRM as i32
                } else {
                    S_RANDOM as i32
                })
            {
                bsmp.st = S_IDLE as u8;
                smp_fail(SMP_E_UNSPEC as u8);
                return;
            }
            if op as i32 == SMP_CONFIRM as i32 {
                smp_confirm(p);
            } else {
                smp_random(p);
            }
            return;
        }
        5 => {
            bsmp.st = S_IDLE as u8;
            return;
        }
        _ => {
            smp_their_key(p);
            return;
        }
    };
}

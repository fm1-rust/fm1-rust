// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Connection initiation and link procedures specific to the central role.

use super::baseband::{ble_hw_conn, ble_hw_init};
use super::central::ble_host_enc_failed;
use super::crypto::ble_aes128;
use super::host::ble_host_connected;
use super::link::{
    BLE_ERR_INVALID_LL_PARAMS, BLE_ERR_UNSPECIFIED, BLE_ERR_UNSUPP_REMOTE, LL_ADV, LL_CONN,
    LL_CONNECTION_UPDATE_IND, LL_ENC_REQ, LL_ENC_RSP, LL_FEATURE_REQ, LL_FEATURE_RSP, LL_INIT,
    LL_LENGTH_REQ, LL_OFF, LL_PAUSE_ENC_REQ, LL_PAUSE_ENC_RSP, LL_PHY_UPDATE_IND,
    LL_REJECT_EXT_IND, LL_REJECT_IND, LL_SCAN, LL_START_ENC_REQ, LL_START_ENC_RSP,
    LL_TERMINATE_IND, LL_UNKNOWN_RSP, P_ENC, P_FEAT, P_LEN, P_NONE, P_UPD, P_VER, bll,
    ll_conn_begin, ll_ctrl, ll_features, ll_idle, ll_our_lengths, ll_params_ok, ll_reject,
    ll_rx_ctrl, ll_unknown, ll_version_send,
};
use super::prim::{ble_aa_valid, ble_copy, ble_rd16, ble_rd32, ble_wr16, ble_zero};
use super::radio::{
    ble_hw_adv_stop, ble_hw_conn_update, ble_hw_init_start, ble_hw_init_stop, ble_hw_rand,
    ble_hw_scan_stop, ble_hw_time_us,
};
use super::security::ble_host_encrypted;
use crate::platform::fm1_ble_pairing_allowed;

#[derive(Copy, Clone)]
#[repr(C)]
struct InitiatorState {
    cind: [u8; 36],
    c: ble_hw_conn,
    peer: [u8; 6],
    peer_rand: u8,
    upd_want: u8,
    upd_interval: u16,
    upd_timeout: u16,
    enc_want: u8,
    ltk: [u8; 16],
    rand: [u8; 8],
    skdm: [u8; 8],
    ivm: [u8; 4],
    ediv: u16,
    pausing: u8,
    held: [u8; 27],
    held_n: u8,
}

static mut llc: InitiatorState = InitiatorState {
    cind: [0; 36],
    c: ble_hw_conn {
        aa: 0,
        crc_init: 0,
        win_size: 0,
        win_offset: 0,
        interval: 0,
        latency: 0,
        timeout: 0,
        chm: [0; 5],
        hop: 0,
        sca: 0,
    },
    peer: [0; 6],
    peer_rand: 0,
    upd_want: 0,
    upd_interval: 0,
    upd_timeout: 0,
    enc_want: 0,
    ltk: [0; 16],
    rand: [0; 8],
    skdm: [0; 8],
    ivm: [0; 4],
    ediv: 0,
    pausing: 0,
    held: [0; 27],
    held_n: 0,
};

unsafe fn llc_rand32() -> u32 {
    let mut b: [u8; 4] = [0; 4];
    ble_hw_rand(&raw mut b as *mut u8, 4);
    return ble_rd32(&raw mut b as *mut u8);
}

pub(super) unsafe fn ble_ll_initiating() -> i32 {
    return (bll.state as i32 == LL_INIT as i32) as i32;
}

pub(super) unsafe fn ble_ll_central() -> i32 {
    return (bll.state as i32 == LL_CONN as i32 && bll.central != 0) as i32;
}

unsafe fn llc_cind(peer: *const u8, peer_rand: u8) {
    static mut ALL: [u8; 5] = [0xff, 0xff, 0xff, 0xff, 0x1f];
    let c: *mut ble_hw_conn = &raw mut llc.c;
    let p: *mut u8 = &raw mut llc.cind as *mut u8;
    let mut r: u32 = 0;
    let mut k: u32 = 0;
    let iv: u32 = 9;
    k = 1;
    (*c).aa = llc_rand32();
    while ble_aa_valid((*c).aa) == 0 {
        (*c).aa = llc_rand32() ^ k.wrapping_mul(0x9e3779b1);
        k = k.wrapping_add(1);
    }
    (*c).crc_init = llc_rand32() & 0xffffffu32;
    r = llc_rand32();
    (*c).win_size = 2;
    (*c).win_offset =
        iv.wrapping_div(2)
            .wrapping_add(r.wrapping_rem(iv.wrapping_sub(iv.wrapping_div(2)))) as u16;
    (*c).interval = iv as u16;
    (*c).latency = 0;
    (*c).timeout = 200;
    ble_copy(&raw mut (*c).chm as *mut u8, &raw const ALL as *const u8, 5);
    (*c).hop = 5u32.wrapping_add((r >> 8).wrapping_rem(12)) as u8;
    (*c).sca = 0;
    *p = (0x5u32 | ((bll.addr_rand as i32) << 6) as u32 | (peer_rand as u32 & 1u32) << 7) as u8;
    *p.offset(1) = 34;
    ble_copy(p.offset(2), &raw mut bll.addr as *mut u8, 6);
    ble_copy(p.offset(8), peer, 6);
    *p.offset(14) = (*c).aa as u8;
    *p.offset(15) = ((*c).aa >> 8) as u8;
    *p.offset(16) = ((*c).aa >> 16) as u8;
    *p.offset(17) = ((*c).aa >> 24) as u8;
    *p.offset(18) = (*c).crc_init as u8;
    *p.offset(19) = ((*c).crc_init >> 8) as u8;
    *p.offset(20) = ((*c).crc_init >> 16) as u8;
    *p.offset(21) = (*c).win_size;
    ble_wr16(p.offset(22), (*c).win_offset as u32);
    ble_wr16(p.offset(24), (*c).interval as u32);
    ble_wr16(p.offset(26), (*c).latency as u32);
    ble_wr16(p.offset(28), (*c).timeout as u32);
    ble_copy(p.offset(30), &raw mut (*c).chm as *mut u8, 5);
    *p.offset(35) = ((*c).hop as i32 | ((*c).sca as i32) << 5) as u8;
}

pub(super) unsafe fn ble_ll_connect(peer: *const u8, peer_rand: u8) -> i32 {
    let mut in_0: ble_hw_init = ble_hw_init {
        interval: 0,
        window: 0,
        cind: core::ptr::null::<u8>(),
        conn: ble_hw_conn {
            aa: 0,
            crc_init: 0,
            win_size: 0,
            win_offset: 0,
            interval: 0,
            latency: 0,
            timeout: 0,
            chm: [0; 5],
            hop: 0,
            sca: 0,
        },
    };
    if bll.enabled == 0 || bll.state as i32 == LL_CONN as i32 {
        return 0;
    }
    if bll.state as i32 == LL_ADV as i32 {
        ble_hw_adv_stop();
    } else if bll.state as i32 == LL_SCAN as i32 {
        ble_hw_scan_stop();
    } else if bll.state as i32 == LL_INIT as i32 {
        ble_hw_init_stop();
    }
    llc_cind(peer, peer_rand);
    ble_copy(&raw mut llc.peer as *mut u8, peer, 6);
    llc.peer_rand = (peer_rand as u32 & 1u32) as u8;
    in_0.interval = 64;
    in_0.window = 60;
    in_0.cind = &raw mut llc.cind as *mut u8;
    in_0.conn = llc.c;
    bll.state = LL_INIT as u8;
    ble_hw_init_start(&raw mut in_0);
    return 1;
}

pub(super) unsafe fn ble_ll_connect_cancel() {
    if bll.state as i32 != LL_INIT as i32 {
        return;
    }
    ble_hw_init_stop();
    bll.state = LL_OFF as u8;
    ll_idle();
}

pub(super) unsafe fn ble_ll_hw_master_start() {
    if bll.state as i32 != LL_INIT as i32 {
        return;
    }
    ll_conn_begin(
        &raw mut llc.c,
        &raw mut llc.peer as *const u8,
        llc.peer_rand,
        1,
    );
    llc.upd_want = 0;
    llc.held_n = 0;
    llc.pausing = llc.held_n;
    llc.enc_want = llc.pausing;
    ble_host_connected();
}

unsafe fn llc_update(interval: u16, timeout: u16, now: u32) -> i32 {
    let mut d: [u8; 11] = [0; 11];
    let instant: u16 = (bll.last_evt as u32)
        .wrapping_add(8)
        .wrapping_add(llc_rand32().wrapping_rem(4)) as u16;
    if bll.lproc as i32 != P_NONE as i32 || bll.upd_pending != 0 || bll.chm_pending != 0 {
        return 0;
    }
    d[0] = 1;
    ble_wr16(
        (&raw mut d as *mut u8).offset(1),
        (interval as u32).wrapping_div(2),
    );
    ble_wr16((&raw mut d as *mut u8).offset(3), interval as u32);
    ble_wr16((&raw mut d as *mut u8).offset(5), 0);
    ble_wr16((&raw mut d as *mut u8).offset(7), timeout as u32);
    ble_wr16((&raw mut d as *mut u8).offset(9), instant as u32);
    if ll_ctrl(LL_CONNECTION_UPDATE_IND as u8, &raw mut d as *mut u8, 11) == 0 {
        return 0;
    }
    bll.upd.win_size = 1;
    bll.upd.win_offset = (interval as u32).wrapping_div(2) as u16;
    bll.upd.interval = interval;
    bll.upd.latency = 0;
    bll.upd.timeout = timeout;
    bll.upd.instant = instant;
    bll.upd_pending = 1;
    bll.lproc = P_UPD as u8;
    bll.lproc_t = now;
    ble_hw_conn_update(&raw mut bll.upd);
    return 1;
}

pub(super) unsafe fn ble_ll_conn_update(imin: u16, imax: u16, timeout: u16) -> i32 {
    let iv: u16 = (if 9u32 < imin as u32 {
        imin as u32
    } else if 9u32 > imax as u32 {
        imax as u32
    } else {
        9u32
    }) as u16;
    if ble_ll_central() == 0
        || (imin as u32) < 6
        || imin as i32 > imax as i32
        || ll_params_ok(iv as u32, 0, timeout as u32) == 0
    {
        return 0;
    }
    if llc_update(iv, timeout, ble_hw_time_us()) != 0 {
        return 1;
    }
    llc.upd_want = 1;
    llc.upd_interval = iv;
    llc.upd_timeout = timeout;
    return 0;
}

pub(super) unsafe fn ble_ll_start_enc(ltk: *const u8, rand: *const u8, ediv: u16) {
    if ble_ll_central() == 0 {
        return;
    }
    ble_copy(&raw mut llc.ltk as *mut u8, ltk, 16);
    ble_copy(&raw mut llc.rand as *mut u8, rand, 8);
    llc.ediv = ediv;
    llc.enc_want = 1;
}

unsafe fn llc_enc_req(now: u32) -> i32 {
    let mut d: [u8; 22] = [0; 22];
    ble_copy(&raw mut d as *mut u8, &raw mut llc.rand as *mut u8, 8);
    ble_wr16((&raw mut d as *mut u8).offset(8), llc.ediv as u32);
    ble_hw_rand(&raw mut llc.skdm as *mut u8, 8);
    ble_hw_rand(&raw mut llc.ivm as *mut u8, 4);
    ble_copy(
        (&raw mut d as *mut u8).offset(10),
        &raw mut llc.skdm as *mut u8,
        8,
    );
    ble_copy(
        (&raw mut d as *mut u8).offset(18),
        &raw mut llc.ivm as *mut u8,
        4,
    );
    if ll_ctrl(LL_ENC_REQ as u8, &raw mut d as *mut u8, 22) == 0 {
        return 0;
    }
    llc.enc_want = 0;
    bll.enc_tx = 0;
    bll.enc_rx = bll.enc_tx;
    bll.tx_paused = 1;
    bll.lproc = P_ENC as u8;
    bll.lproc_t = now;
    return 1;
}

unsafe fn llc_pause_req(now: u32) -> i32 {
    if ll_ctrl(LL_PAUSE_ENC_REQ as u8, &raw mut llc.ivm as *mut u8, 0) == 0 {
        return 0;
    }
    llc.enc_want = 0;
    llc.pausing = 1;
    bll.tx_paused = 1;
    bll.lproc = P_ENC as u8;
    bll.lproc_t = now;
    return 1;
}

unsafe fn llc_pause_rsp() {
    let mut d: [u8; 1] = [0; 1];
    llc.pausing = 0;
    bll.enc_tx = 0;
    bll.enc_rx = bll.enc_tx;
    if ll_ctrl(LL_PAUSE_ENC_RSP as u8, &raw mut d as *mut u8, 0) == 0
        || llc_enc_req(ble_hw_time_us()) == 0
    {
        llc_enc_failed(BLE_ERR_UNSPECIFIED as u8);
    }
}

unsafe fn llc_enc_rsp(p: *const u8) {
    let mut skd: [u8; 16] = [0; 16];
    let mut i: u8 = 0;
    i = 0;
    while (i as u32) < 8 {
        skd[i as usize] = *p.offset((1i32 + 7i32 - i as i32) as isize);
        skd[(8i32 + i as i32) as usize] = llc.skdm[(7i32 - i as i32) as usize];
        i = i.wrapping_add(1);
    }
    i = 0;
    while (i as u32) < 16 {
        bll.ccm_tx.key[i as usize] = llc.ltk[(15i32 - i as i32) as usize];
        i = i.wrapping_add(1);
    }
    ble_aes128(
        &raw mut bll.ccm_tx.key as *const u8,
        &raw mut skd as *const u8,
        &raw mut bll.ccm_tx.key as *mut u8,
    );
    ble_copy(
        &raw mut bll.ccm_tx.iv as *mut u8,
        &raw mut llc.ivm as *mut u8,
        4,
    );
    ble_copy(
        (&raw mut bll.ccm_tx.iv as *mut u8).offset(4),
        p.offset(9),
        4,
    );
    bll.ccm_tx.ctr = 0;
    bll.ccm_tx.ctr_hi = 0;
    bll.ccm_rx = bll.ccm_tx;
    bll.ccm_tx.dir = 1;
    bll.ccm_rx.dir = 0;
}

unsafe fn llc_enc_failed(err: u8) {
    bll.lproc = P_NONE as u8;
    bll.tx_paused = 0;
    if llc.pausing != 0 {
        llc.pausing = 0;
    } else {
        bll.enc_tx = 0;
        bll.enc_rx = bll.enc_tx;
    }
    ble_host_enc_failed(err);
}

pub(super) unsafe fn llc_start_procs(now: u32) {
    let mut d: [u8; 8] = [0; 8];
    if llc.held_n != 0 {
        d[0] = llc.held_n;
        llc.held_n = 0;
        ll_rx_ctrl(&raw mut llc.held as *mut u8, d[0]);
    }
    if bll.ver_sent == 0 {
        if ll_version_send() != 0 {
            bll.lproc = P_VER as u8;
            bll.lproc_t = now;
        }
        return;
    }
    if bll.feat_known == 0 {
        ble_zero(&raw mut d as *mut u8, 8);
        d[0] = ((if 1i32 != 0 && fm1_ble_pairing_allowed() != 0 {
            1u32 << 0 | 1u32 << 4
        } else {
            0u32
        }) | 1u32 << 1
            | 1u32 << 2
            | 1u32 << 3
            | (if 251u32 > 27u32 { 1u32 << 5 } else { 0u32 })) as u8;
        if ll_ctrl(LL_FEATURE_REQ as u8, &raw mut d as *mut u8, 8) != 0 {
            bll.lproc = P_FEAT as u8;
            bll.lproc_t = now;
        }
        return;
    }
    if 251u32 > 27u32 && bll.len_done == 0 && bll.peer_feat as u32 & 1u32 << 5 != 0 {
        ll_our_lengths(&raw mut d as *mut u8);
        if ll_ctrl(LL_LENGTH_REQ as u8, &raw mut d as *mut u8, 8) != 0 {
            bll.lproc = P_LEN as u8;
            bll.lproc_t = now;
        }
        return;
    }
    if llc.enc_want != 0 {
        if bll.enc_tx != 0 {
            llc_pause_req(now);
        } else {
            llc_enc_req(now);
        }
        return;
    }
    if llc.upd_want != 0 && llc_update(llc.upd_interval, llc.upd_timeout, now) != 0 {
        llc.upd_want = 0;
    }
}

pub(super) unsafe fn llc_rx_ctrl(op: u8, p: *const u8, n: u8) -> i32 {
    let mut d: [u8; 8] = [0; 8];
    if bll.lproc as i32 == P_ENC as i32
        && op as i32 != LL_ENC_RSP as i32
        && op as i32 != LL_START_ENC_REQ as i32
        && op as i32 != LL_START_ENC_RSP as i32
        && op as i32 != LL_PAUSE_ENC_RSP as i32
        && op as i32 != LL_REJECT_IND as i32
        && op as i32 != LL_REJECT_EXT_IND as i32
        && op as i32 != LL_UNKNOWN_RSP as i32
        && op as i32 != LL_TERMINATE_IND as i32
        && n as usize <= size_of::<[u8; 27]>()
    {
        ble_copy(&raw mut llc.held as *mut u8, p, n as u32);
        llc.held_n = n;
        return 1;
    }
    match op as i32 {
        0 | 1 | 3 | 24 | 8 => {
            ll_unknown(op);
            return 1;
        }
        12 => return 0,
        9 => return 0,
        21 => return 0,
        14 => {
            ll_features(LL_FEATURE_RSP as u8, *p.offset(1));
            return 1;
        }
        22 => {
            ble_zero(&raw mut d as *mut u8, 4);
            ll_ctrl(LL_PHY_UPDATE_IND as u8, &raw mut d as *mut u8, 4);
            return 1;
        }
        15 => {
            if ll_params_ok(
                ble_rd16(p.offset(3)) as u32,
                ble_rd16(p.offset(5)) as u32,
                ble_rd16(p.offset(7)) as u32,
            ) == 0
                || ble_rd16(p.offset(1)) as i32 > ble_rd16(p.offset(3)) as i32
                || (ble_rd16(p.offset(1)) as u32) < 6
            {
                ll_reject(op, BLE_ERR_INVALID_LL_PARAMS as u8);
                return 1;
            }
            ble_ll_conn_update(
                ble_rd16(p.offset(1)),
                ble_rd16(p.offset(3)),
                ble_rd16(p.offset(7)),
            );
            return 1;
        }
        16 => return 1,
        4 => {
            if bll.lproc as i32 == P_ENC as i32 {
                llc_enc_rsp(p);
            }
            return 1;
        }
        11 => {
            if bll.lproc as i32 == P_ENC as i32 && llc.pausing != 0 {
                llc_pause_rsp();
            }
            return 1;
        }
        5 => {
            if bll.lproc as i32 != P_ENC as i32 {
                return 1;
            }
            bll.enc_tx = 1;
            bll.enc_rx = bll.enc_tx;
            ll_ctrl(LL_START_ENC_RSP as u8, &raw mut d as *mut u8, 0);
            return 1;
        }
        6 => {
            if bll.lproc as i32 != P_ENC as i32 || bll.enc_rx == 0 {
                return 1;
            }
            bll.lproc = P_NONE as u8;
            bll.tx_paused = 0;
            ble_host_encrypted();
            return 1;
        }
        13 => {
            if bll.lproc as i32 != P_ENC as i32 {
                return 0;
            }
            llc_enc_failed(*p.offset(1));
            return 1;
        }
        17 => {
            if bll.lproc as i32 != P_ENC as i32
                || *p.offset(1) as i32 != LL_ENC_REQ as i32
                    && *p.offset(1) as i32 != LL_PAUSE_ENC_REQ as i32
            {
                return 0;
            }
            llc_enc_failed(*p.offset(2));
            return 1;
        }
        7 => {
            if bll.lproc as i32 != P_ENC as i32
                || *p.offset(1) as i32 != LL_ENC_REQ as i32
                    && *p.offset(1) as i32 != LL_PAUSE_ENC_REQ as i32
            {
                return 0;
            }
            llc_enc_failed(BLE_ERR_UNSUPP_REMOTE as u8);
            return 1;
        }
        _ => return 0,
    };
}

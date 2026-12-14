// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Link layer state, control procedures, and the transmit and receive paths.

use super::baseband::{ble_hw_adv, ble_hw_conn, ble_hw_conn_upd};
use super::crypto::{ble_aes128, ble_ccm, ble_ccm_decrypt, ble_ccm_encrypt};
use super::host::{
    ble_host_audio, ble_host_connected, ble_host_disconnected, ble_host_event, ble_host_ltk,
    ble_host_rx,
};
use super::initiator::{llc_rx_ctrl, llc_start_procs};
use super::prim::{
    ble_chmap, ble_chmap_set, ble_copy, ble_eq, ble_min, ble_rd16, ble_rd24, ble_rd32, ble_wr16,
    ble_zero,
};
use super::radio::{
    ble_hw_adv_start, ble_hw_adv_stop, ble_hw_chmap_update, ble_hw_conn_start, ble_hw_conn_stop,
    ble_hw_conn_update, ble_hw_init_stop, ble_hw_rand, ble_hw_scan_stop, ble_hw_set_lengths,
    ble_hw_time_us, ble_hw_tx_kick,
};
use super::scan::ll_scan_start;
use super::security::ble_host_encrypted;
use crate::platform::fm1_ble_pairing_allowed;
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

#[derive(Copy, Clone)]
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
    pub(super) peer_feat: u8,
    pub(super) feat_known: u8,
    pub(super) ver_sent: u8,
    pub(super) len_done: u8,
    pub(super) peer: [u8; 6],
    pub(super) peer_rand: u8,
    pub(super) central: u8,
    pub(super) upd_pending: u8,
    pub(super) chm_pending: u8,
    pub(super) upd: ble_hw_conn_upd,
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
    pub(super) ccm_rx: ble_ccm,
    pub(super) ccm_tx: ble_ccm,
    pub(super) rxbuf: [u8; 255],
}
const P_TERM: u32 = 3;
pub(super) const LL_CONN: u32 = 2;
pub(super) const LL_OFF: u32 = 0;
pub(super) const LL_INIT: u32 = 4;
pub(super) const LL_SCAN: u32 = 3;
pub(super) const UPD_CONN: u32 = 1;
pub(super) const P_UPD: u32 = 4;
pub(super) const P_NONE: u32 = 0;
pub(super) const UPD_CHM: u32 = 2;
const BDR_OK: u32 = 0;
const BDR_AA: u32 = 10;
const BDR_CHM: u32 = 9;
const BDR_HOP: u32 = 8;
const BDR_WINOFF: u32 = 7;
const BDR_WINSIZE: u32 = 6;
const BDR_PARAMS: u32 = 5;
const BDR_ADVA: u32 = 4;
const BDR_RXADD: u32 = 3;
const BDR_FORMAT: u32 = 2;
const BDR_NOT_ADV: u32 = 1;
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

pub(super) static mut bll: LinkState = LinkState {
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
    peer_feat: 0,
    feat_known: 0,
    ver_sent: 0,
    len_done: 0,
    peer: [0; 6],
    peer_rand: 0,
    central: 0,
    upd_pending: 0,
    chm_pending: 0,
    upd: ble_hw_conn_upd {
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
    ccm_rx: ble_ccm {
        key: [0; 16],
        iv: [0; 8],
        ctr: 0,
        ctr_hi: 0,
        dir: 0,
    },
    ccm_tx: ble_ccm {
        key: [0; 16],
        iv: [0; 8],
        ctr: 0,
        ctr_hi: 0,
        dir: 0,
    },
    rxbuf: [0; 255],
};

pub(super) unsafe fn ble_ll_init(addr: *const u8, addr_random: u8) {
    ble_zero(&raw mut bll as *mut u8, size_of::<LinkState>() as u32);
    ble_copy(&raw mut bll.addr as *mut u8, addr, 6);
    bll.addr_rand = (if addr_random != 0 { 1u32 } else { 0u32 }) as u8;
    ble_ll_set_adv_data(core::ptr::null::<u8>(), 0, core::ptr::null::<u8>(), 0);
}

unsafe fn ll_adv_pdu(pdu: *mut u8, type_0: u8, d: *const u8, mut n: u8) -> u8 {
    if n as u32 > 31 {
        n = 31;
    }
    *pdu = (type_0 as i32 | (bll.addr_rand as i32) << 6) as u8;
    *pdu.offset(1) = 6u32.wrapping_add(n as u32) as u8;
    ble_copy(pdu.offset(2), &raw mut bll.addr as *mut u8, 6);
    ble_copy(pdu.offset(8), d, n as u32);
    return 8u32.wrapping_add(n as u32) as u8;
}

pub(super) unsafe fn ll_adv_start() {
    let mut a: ble_hw_adv = ble_hw_adv {
        adv: core::ptr::null::<u8>(),
        adv_len: 0,
        scan_rsp: core::ptr::null::<u8>(),
        scan_rsp_len: 0,
        interval: 0,
        channels: 0,
    };
    a.adv = &raw mut bll.adv as *mut u8;
    a.adv_len = bll.adv_len;
    a.scan_rsp = &raw mut bll.sr as *mut u8;
    a.scan_rsp_len = bll.sr_len;
    a.interval = 160;
    a.channels = 7;
    bll.state = LL_ADV as u8;
    ble_hw_adv_start(&raw mut a);
}

pub(super) unsafe fn ble_ll_set_adv_data(ad: *const u8, ad_len: u8, sr: *const u8, sr_len: u8) {
    bll.adv_len = ll_adv_pdu(&raw mut bll.adv as *mut u8, 0, ad, ad_len);
    bll.sr_len = ll_adv_pdu(&raw mut bll.sr as *mut u8, 0x4, sr, sr_len);
    if bll.state as i32 == LL_ADV as i32 {
        ll_adv_start();
    }
}

pub(super) unsafe fn ble_ll_connected() -> i32 {
    return (bll.state as i32 == LL_CONN as i32) as i32;
}

pub(super) unsafe fn ble_ll_interval() -> u16 {
    return (if bll.state as i32 == LL_CONN as i32 {
        bll.interval as i32
    } else {
        0i32
    }) as u16;
}

pub(super) unsafe fn ble_ll_addrs(own: *mut u8, peer: *mut u8) -> u8 {
    ble_copy(own, &raw mut bll.addr as *mut u8, 6);
    ble_copy(peer, &raw mut bll.peer as *mut u8, 6);
    return (bll.addr_rand as i32 | (bll.peer_rand as i32) << 1) as u8;
}

pub(super) unsafe fn ble_ll_encrypted() -> i32 {
    return (bll.state as i32 == LL_CONN as i32 && bll.enc_tx != 0) as i32;
}

pub(super) unsafe fn ll_close_by(reason: u8, by: u8) {
    ble_hw_time_us();
    ble_hw_conn_stop();
    bll.state = LL_OFF as u8;
    ble_host_disconnected(reason);
    ll_idle();
}

unsafe fn ll_close(reason: u8) {
    ll_close_by(reason, BDC_PROTOCOL as u8);
}

pub(super) unsafe fn ll_idle() {
    if bll.enabled != 0 && bll.scan_want != 0 {
        ll_scan_start();
        return;
    }
    if bll.enabled != 0 {
        ll_adv_start();
    }
}

pub(super) unsafe fn ble_ll_enable(on: i32) {
    bll.enabled = (if on != 0 { 1u32 } else { 0u32 }) as u8;
    if on != 0 && bll.state as i32 == LL_OFF as i32 {
        ll_idle();
    } else if on == 0 && bll.state as i32 == LL_ADV as i32 {
        ble_hw_adv_stop();
        bll.state = LL_OFF as u8;
    } else if on == 0 && bll.state as i32 == LL_SCAN as i32 {
        ble_hw_scan_stop();
        bll.state = LL_OFF as u8;
    } else if on == 0 && bll.state as i32 == LL_INIT as i32 {
        ble_hw_init_stop();
        bll.state = LL_OFF as u8;
    } else if on == 0 && bll.state as i32 == LL_CONN as i32 {
        ble_ll_disconnect(BLE_ERR_REMOTE_USER as u8);
    }
}

pub(super) unsafe fn ll_params_ok(interval: u32, latency: u32, timeout: u32) -> i32 {
    return (interval >= 6
        && interval <= 3200
        && timeout >= 10
        && timeout <= 3200
        && latency <= 499
        && timeout.wrapping_mul(4) > 1u32.wrapping_add(latency).wrapping_mul(interval))
        as i32;
}

unsafe fn ll_cind_check(pdu: *const u8, len: u8, c: *const ble_hw_conn, m: *mut ble_chmap) -> u8 {
    let p: *const u8 = pdu.offset(2);
    if bll.state as i32 != LL_ADV as i32 {
        return BDR_NOT_ADV as u8;
    }
    if (len as u32) < 2u32.wrapping_add(34)
        || *pdu as u32 & 0xfu32 != 0x5
        || *pdu.offset(1) as u32 != 34
    {
        return BDR_FORMAT as u8;
    }
    if *pdu as i32 >> 7 != bll.addr_rand as i32 {
        return BDR_RXADD as u8;
    }
    if ble_eq(p.offset(6), &raw mut bll.addr as *mut u8, 6) == 0 {
        return BDR_ADVA as u8;
    }
    if ll_params_ok(
        (*c).interval as u32,
        (*c).latency as u32,
        (*c).timeout as u32,
    ) == 0
    {
        return BDR_PARAMS as u8;
    }
    if ((*c).win_size as u32) < 1
        || (*c).win_size as u32 > 8
        || (*c).win_size as i32 >= (*c).interval as i32
    {
        return BDR_WINSIZE as u8;
    }
    if (*c).win_offset as i32 > (*c).interval as i32 {
        return BDR_WINOFF as u8;
    }
    if ((*c).hop as u32) < 5 || (*c).hop as u32 > 16 {
        return BDR_HOP as u8;
    }
    if ble_chmap_set(m, &raw const (*c).chm as *const u8) == 0 {
        return BDR_CHM as u8;
    }
    if (*c).aa == 0x8e89bed6 {
        return BDR_AA as u8;
    }
    return BDR_OK as u8;
}

pub(super) unsafe fn ll_conn_begin(
    c: *const ble_hw_conn,
    peer: *const u8,
    peer_rand: u8,
    central: u8,
) {
    ble_zero(
        &raw mut bll.interval as *mut u8,
        (&raw mut bll.ring as *mut u8).offset_from(&raw mut bll.interval as *mut u8) as u32,
    );
    bll.off = 0;
    bll.rd = bll.off;
    bll.wr = bll.rd;
    bll.tx_paused = 0;
    bll.enc_tx = bll.tx_paused;
    bll.enc_rx = bll.enc_tx;
    ble_copy(
        &raw mut bll.chm as *mut u8,
        &raw const (*c).chm as *const u8,
        5,
    );
    ble_copy(&raw mut bll.peer as *mut u8, peer, 6);
    bll.peer_rand = peer_rand;
    bll.central = central;
    bll.interval = (*c).interval;
    bll.timeout = (*c).timeout;
    bll.win_size = (*c).win_size;
    bll.win_offset = (*c).win_offset;
    bll.last_evt = 0xffff;
    bll.max_rx = 27;
    bll.max_tx = bll.max_rx;
    ble_zero(
        &raw mut bll.peer_len as *mut u16 as *mut u8,
        size_of::<[u16; 4]>() as u32,
    );
    bll.state = LL_CONN as u8;
    bll.t_rx = ble_hw_time_us();
    bll.t_start = bll.t_rx;
}

pub(super) unsafe fn ble_ll_hw_connect_ind(pdu: *const u8, len: u8) -> i32 {
    let p: *const u8 = pdu.offset(2);
    let mut c: ble_hw_conn = ble_hw_conn {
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
    };
    let mut m: ble_chmap = ble_chmap {
        used: [0; 37],
        n: 0,
    };
    let mut why: u8 = 0;
    if (len as u32) < 2u32.wrapping_add(34) {
        return 0;
    }
    c.aa = ble_rd32(p.offset(12));
    c.crc_init = ble_rd24(p.offset(16));
    c.win_size = *p.offset(19);
    c.win_offset = ble_rd16(p.offset(20));
    c.interval = ble_rd16(p.offset(22));
    c.latency = ble_rd16(p.offset(24));
    c.timeout = ble_rd16(p.offset(26));
    ble_copy(&raw mut c.chm as *mut u8, p.offset(28), 5);
    c.chm[4] = (c.chm[4] as u32 & 0x1fu32) as u8;
    c.hop = (*p.offset(33) as u32 & 0x1fu32) as u8;
    c.sca = (*p.offset(33) as i32 >> 5) as u8;
    why = ll_cind_check(pdu, len, &raw mut c, &raw mut m);
    if why as i32 != BDR_OK as i32 {
        return 0;
    }
    ll_conn_begin(&raw mut c, p, ((*pdu as i32 >> 6) as u32 & 1u32) as u8, 0);
    c.latency = 0;
    ble_hw_conn_start(&raw mut c);
    ble_host_connected();
    return 1;
}

pub(super) unsafe fn ll_ctrl(op: u8, d: *const u8, n: u8) -> i32 {
    let mut i: u8 = 0;
    if bll.ctrl_n as u32 >= 4 {
        return 0;
    }
    i = ((bll.ctrl_rd as i32 + bll.ctrl_n as i32) as u32).wrapping_rem(4) as u8;
    bll.ctrl[i as usize][0] = op;
    ble_copy(
        (&raw mut *(&raw mut bll.ctrl as *mut [u8; 24]).offset(i as isize) as *mut u8).offset(1),
        d,
        n as u32,
    );
    bll.ctrl_len[i as usize] = (n as u32).wrapping_add(1) as u8;
    bll.ctrl_n = bll.ctrl_n.wrapping_add(1);
    ble_hw_tx_kick();
    return 1;
}

pub(super) unsafe fn ll_unknown(mut op: u8) {
    ll_ctrl(LL_UNKNOWN_RSP as u8, &raw mut op, 1);
}

pub(super) unsafe fn ll_reject(op: u8, err: u8) {
    let mut d: [u8; 2] = [0; 2];
    d[0] = op;
    d[1] = err;
    if bll.feat_known != 0 && bll.peer_feat as u32 & 1u32 << 2 != 0 {
        ll_ctrl(LL_REJECT_EXT_IND as u8, &raw mut d as *mut u8, 2);
    } else {
        ll_ctrl(LL_REJECT_IND as u8, (&raw mut d as *mut u8).offset(1), 1);
    };
}

pub(super) unsafe fn ble_ll_tx_room() -> u32 {
    let used: u32 = bll.wr.wrapping_sub(bll.rd);
    if bll.state as i32 != LL_CONN as i32 || used.wrapping_add(4) >= 1024 {
        return 0;
    }
    return 1024u32.wrapping_sub(used).wrapping_sub(4);
}

pub(super) unsafe fn ble_ll_send(cid: u16, p: *const u8, n: u16) -> i32 {
    let mut h: [u8; 4] = [0; 4];
    let mut i: u32 = 0;
    if n as u32 > ble_ll_tx_room() || bll.lproc as i32 == P_TERM as i32 {
        return 0;
    }
    ble_wr16(&raw mut h as *mut u8, n as u32);
    ble_wr16((&raw mut h as *mut u8).offset(2), cid as u32);
    i = 0;
    while i < 4 {
        bll.ring[(bll.wr.wrapping_add(i) & 1024u32.wrapping_sub(1)) as usize] = h[i as usize];
        i = i.wrapping_add(1);
    }
    i = 0;
    while i < n as u32 {
        bll.ring[(bll.wr.wrapping_add(4).wrapping_add(i) & 1024u32.wrapping_sub(1)) as usize] =
            *p.offset(i as isize);
        i = i.wrapping_add(1);
    }
    bll.wr = bll.wr.wrapping_add(4u32.wrapping_add(n as u32));

    ble_hw_tx_kick();
    return 1;
}

unsafe fn ll_head_len() -> u32 {
    return 4u32.wrapping_add(
        bll.ring[(bll.rd & 1024u32.wrapping_sub(1)) as usize] as u32
            | (bll.ring[(bll.rd.wrapping_add(1) & 1024u32.wrapping_sub(1)) as usize] as u32) << 8,
    );
}

unsafe fn ll_data_ready() -> i32 {
    if bll.tx_paused != 0 {
        return 0;
    }
    return (bll.rd != bll.wr) as i32;
}

pub(super) unsafe fn ble_ll_hw_tx(pdu: *mut u8) -> u16 {
    let mut n: u32 = 0;
    let mut i: u32 = 0;
    let room: u32 = bll.max_tx as u32;
    if bll.state as i32 != LL_CONN as i32 {
        return 0;
    }
    if bll.ctrl_n != 0 {
        n = bll.ctrl_len[bll.ctrl_rd as usize] as u32;
        *pdu = 3;
        ble_copy(
            pdu.offset(2),
            &raw mut *(&raw mut bll.ctrl as *mut [u8; 24]).offset(bll.ctrl_rd as isize) as *mut u8,
            n,
        );
        if *pdu.offset(2) as i32 == LL_TERMINATE_IND as i32 {
            bll.term_seq = (bll.handed as u32).wrapping_add(1) as u8;
            bll.term_out = 1;
        }
        bll.ctrl_rd = (bll.ctrl_rd as u32).wrapping_add(1).wrapping_rem(4) as u8;
        bll.ctrl_n = bll.ctrl_n.wrapping_sub(1);
    } else if ll_data_ready() != 0 {
        let total: u32 = ll_head_len();
        n = ble_min(total.wrapping_sub(bll.off), room);
        *pdu = (if bll.off != 0 { 1u32 } else { 2u32 }) as u8;
        i = 0;
        while i < n {
            *pdu.offset(2u32.wrapping_add(i) as isize) = bll.ring
                [(bll.rd.wrapping_add(bll.off).wrapping_add(i) & 1024u32.wrapping_sub(1)) as usize];
            i = i.wrapping_add(1);
        }
        bll.off = bll.off.wrapping_add(n);
        if bll.off == total {
            bll.rd = bll.rd.wrapping_add(total);
            bll.off = 0;
        }
    } else {
        return 0;
    }
    if bll.ctrl_n != 0 || ll_data_ready() != 0 {
        let ref mut fresh24 = *pdu;
        *fresh24 = (*fresh24 as u32 | 0x10u32) as u8;
    }
    *pdu.offset(1) = n as u8;
    if bll.enc_tx != 0 {
        ble_ccm_encrypt(&raw mut bll.ccm_tx, *pdu, pdu.offset(2), n as u8);
        *pdu.offset(1) = n.wrapping_add(4) as u8;
    }
    bll.handed = bll.handed.wrapping_add(1);
    return 2u32.wrapping_add(*pdu.offset(1) as u32) as u16;
}

pub(super) unsafe fn ble_ll_hw_tx_pending() -> i32 {
    return (bll.state as i32 == LL_CONN as i32 && (bll.ctrl_n != 0 || ll_data_ready() != 0))
        as i32;
}

pub(super) unsafe fn ble_ll_hw_tx_acked() {
    if bll.state as i32 != LL_CONN as i32 || bll.acked as i32 == bll.handed as i32 {
        return;
    }
    bll.acked = bll.acked.wrapping_add(1);
    if bll.term_out != 0 && bll.acked as i32 == bll.term_seq as i32 {
        ll_close_by(BLE_ERR_LOCAL_HOST as u8, BDC_LOCAL as u8);
    }
}

pub(super) unsafe fn ble_ll_disconnect(mut reason: u8) {
    if bll.state as i32 != LL_CONN as i32 || bll.lproc as i32 == P_TERM as i32 {
        return;
    }
    bll.ctrl_n = 0;
    bll.rd = bll.wr;
    bll.off = 0;
    bll.lproc = P_TERM as u8;
    bll.lproc_t = ble_hw_time_us();
    ll_ctrl(LL_TERMINATE_IND as u8, &raw mut reason, 1);
}

unsafe fn ll_lengths(d: *const u8) {
    let mut rx_o: u32 = ble_rd16(d) as u32;
    let rx_t: u32 = ble_rd16(d.offset(2)) as u32;
    let mut tx_o: u32 = ble_rd16(d.offset(4)) as u32;
    let tx_t: u32 = ble_rd16(d.offset(6)) as u32;
    let mut i: u32 = 0;
    i = 0;
    while i < 4 {
        bll.peer_len[i as usize] = ble_rd16(d.offset(2u32.wrapping_mul(i) as isize));
        i = i.wrapping_add(1);
    }
    let rx_by_t: u32 = if rx_t >= 328 {
        rx_t.wrapping_div(8).wrapping_sub(14)
    } else {
        27u32
    };
    let tx_by_t: u32 = if tx_t >= 328 {
        tx_t.wrapping_div(8).wrapping_sub(14)
    } else {
        27u32
    };
    rx_o = ble_min(ble_min(if rx_o < 27 { 27u32 } else { rx_o }, rx_by_t), 251);
    tx_o = ble_min(ble_min(if tx_o < 27 { 27u32 } else { tx_o }, tx_by_t), 251);
    bll.max_tx = rx_o as u8;
    bll.max_rx = tx_o as u8;
    bll.len_done = 1;
    ble_hw_set_lengths(bll.max_tx, bll.max_rx);
}

pub(super) unsafe fn ll_our_lengths(d: *mut u8) {
    ble_wr16(d, 251);
    ble_wr16(d.offset(2), 251u32.wrapping_add(14).wrapping_mul(8));
    ble_wr16(d.offset(4), 251);
    ble_wr16(d.offset(6), 251u32.wrapping_add(14).wrapping_mul(8));
}

pub(super) unsafe fn ll_features(op: u8, peer: u8) {
    let mut d: [u8; 8] = [0; 8];
    ble_zero(&raw mut d as *mut u8, 8);
    bll.peer_feat = peer;
    bll.feat_known = 1;
    d[0] = (((if 1i32 != 0 && fm1_ble_pairing_allowed() != 0 {
        1u32 << 0 | 1u32 << 4
    } else {
        0u32
    }) | 1u32 << 1
        | 1u32 << 2
        | 1u32 << 3
        | (if 251u32 > 27u32 { 1u32 << 5 } else { 0u32 }))
        & peer as u32) as u8;
    if op != 0 {
        ll_ctrl(op, &raw mut d as *mut u8, 8);
    }
}

pub(super) unsafe fn ll_version_send() -> i32 {
    let mut d: [u8; 5] = [0; 5];
    if bll.ver_sent != 0 {
        return 0;
    }
    d[0] = 9;
    ble_wr16((&raw mut d as *mut u8).offset(1), 0xffff);
    ble_wr16((&raw mut d as *mut u8).offset(3), 0x1);
    bll.ver_sent = ll_ctrl(LL_VERSION_IND as u8, &raw mut d as *mut u8, 5) as u8;
    return bll.ver_sent as i32;
}

unsafe fn ll_instant_ok(instant: u16) -> i32 {
    return (((instant as i32 - (bll.last_evt as u32).wrapping_add(1) as u16 as i32) as u16 as u32)
        < 32767) as i32;
}

pub(super) unsafe fn ll_rx_ctrl(p: *const u8, n: u8) {
    static mut LEN: [u8; 26] = [
        12, 8, 2, 23, 13, 1, 1, 2, 9, 9, 1, 1, 6, 2, 9, 24, 24, 3, 1, 1, 9, 9, 3, 3, 5, 3,
    ];
    let op: u8 = *p;
    let mut d: [u8; 24] = [0; 24];
    if n == 0 {
        return;
    }
    if op as usize >= size_of::<[u8; 26]>() || n as i32 != LEN[op as usize] as i32 {
        ll_unknown(op);
        return;
    }
    if (op as i32 == LL_ENC_RSP as i32
        || op as i32 == LL_START_ENC_REQ as i32
        || op as i32 == LL_START_ENC_RSP as i32
        || op as i32 == LL_PAUSE_ENC_RSP as i32)
        && fm1_ble_pairing_allowed() == 0
    {
        ll_unknown(op);
        return;
    }
    if bll.central != 0 && llc_rx_ctrl(op, p, n) != 0 {
        return;
    }
    match op as i32 {
        0 => {
            let instant: u16 = ble_rd16(p.offset(10));
            if ll_instant_ok(instant) == 0 {
                ll_close(BLE_ERR_INSTANT_PASSED as u8);
                return;
            }
            bll.upd.win_size = *p.offset(1);
            bll.upd.win_offset = ble_rd16(p.offset(2));
            bll.upd.interval = ble_rd16(p.offset(4));
            bll.upd.latency = 0;
            bll.upd.timeout = ble_rd16(p.offset(8));
            bll.upd.instant = instant;
            if ll_params_ok(
                bll.upd.interval as u32,
                ble_rd16(p.offset(6)) as u32,
                bll.upd.timeout as u32,
            ) == 0
            {
                ll_close(BLE_ERR_INVALID_LL_PARAMS as u8);
                return;
            }
            bll.upd_pending = 1;
            ble_hw_conn_update(&raw mut bll.upd);
            if bll.rproc as i32 == P_UPD as i32 {
                bll.rproc = P_NONE as u8;
            }
            return;
        }
        1 => {
            let mut m: ble_chmap = ble_chmap {
                used: [0; 37],
                n: 0,
            };
            let instant_0: u16 = ble_rd16(p.offset(6));
            if ll_instant_ok(instant_0) == 0 {
                ll_close(BLE_ERR_INSTANT_PASSED as u8);
                return;
            }
            ble_copy(&raw mut bll.new_chm as *mut u8, p.offset(1), 5);
            bll.new_chm[4] = (bll.new_chm[4] as u32 & 0x1fu32) as u8;
            if ble_chmap_set(&raw mut m, &raw mut bll.new_chm as *const u8) == 0 {
                ll_close(BLE_ERR_INVALID_LL_PARAMS as u8);
                return;
            }
            bll.chm_instant = instant_0;
            bll.chm_pending = 1;
            ble_hw_chmap_update(&raw mut bll.new_chm as *const u8, instant_0);
            return;
        }
        2 => {
            bll.term_rx = 1;
            bll.term_reason = *p.offset(1);
            return;
        }
        8 => {
            ll_features(LL_FEATURE_RSP as u8, *p.offset(1));
            return;
        }
        9 => {
            ll_features(0, *p.offset(1));
            if bll.lproc as i32 == P_FEAT as i32 {
                bll.lproc = P_NONE as u8;
            }
            return;
        }
        12 => {
            if bll.lproc as i32 == P_VER as i32 {
                bll.lproc = P_NONE as u8;
            }
            ll_version_send();
            return;
        }
        18 => {
            ll_ctrl(LL_PING_RSP as u8, &raw mut d as *mut u8, 0);
            return;
        }
        20 => {
            ll_lengths(p.offset(1));
            ll_our_lengths(&raw mut d as *mut u8);
            ll_ctrl(LL_LENGTH_RSP as u8, &raw mut d as *mut u8, 8);
            return;
        }
        21 => {
            ll_lengths(p.offset(1));
            if bll.lproc as i32 == P_LEN as i32 {
                bll.lproc = P_NONE as u8;
            }
            return;
        }
        22 => {
            d[0] = 1;
            d[1] = 1;
            ll_ctrl(LL_PHY_RSP as u8, &raw mut d as *mut u8, 2);
            bll.rproc = P_PHY as u8;
            bll.rproc_t = ble_hw_time_us();
            return;
        }
        24 => {
            if bll.rproc as i32 == P_PHY as i32 {
                bll.rproc = P_NONE as u8;
            }
            if (*p.offset(1) as i32 | *p.offset(2) as i32) as u32 & !1u32 != 0 {
                ll_close(BLE_ERR_UNSUPP_REMOTE as u8);
            }
            return;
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
                return;
            }
            if ble_host_audio() != 0 && (ble_rd16(p.offset(3)) as u32) < 24 {
                ll_reject(op, BLE_ERR_UNACCEPT_PARAMS as u8);
                return;
            }
            ll_ctrl(LL_CONNECTION_PARAM_RSP as u8, p.offset(1), 23);
            bll.rproc = P_UPD as u8;
            bll.rproc_t = ble_hw_time_us();
            return;
        }
        7 | 13 | 17 => {
            if bll.lproc as i32 == P_FEAT as i32 || bll.lproc as i32 == P_LEN as i32 {
                bll.lproc = P_NONE as u8;
            }
            if op as i32 == LL_UNKNOWN_RSP as i32
                && *p.offset(1) as i32 == LL_PERIPHERAL_FEATURE_REQ as i32
            {
                bll.feat_known = 1;
            }
            if op as i32 == LL_UNKNOWN_RSP as i32 && *p.offset(1) as i32 == LL_LENGTH_REQ as i32 {
                bll.len_done = 1;
            }
            return;
        }
        3 => {
            let mut ltk: [u8; 16] = [0; 16];
            let mut skd: [u8; 16] = [0; 16];
            let mut i: u8 = 0;
            if fm1_ble_pairing_allowed() == 0 {
                ll_reject(op, BLE_ERR_UNSUPP_REMOTE as u8);
                return;
            }
            bll.tx_paused = 1;
            ble_hw_rand(&raw mut d as *mut u8, 12);
            ll_ctrl(LL_ENC_RSP as u8, &raw mut d as *mut u8, 12);
            if ble_host_ltk(p.offset(1), ble_rd16(p.offset(9)), &raw mut ltk as *mut u8) == 0 {
                bll.tx_paused = 0;
                ll_reject(op, BLE_ERR_PIN_KEY_MISSING as u8);
                return;
            }
            i = 0;
            while (i as u32) < 8 {
                skd[i as usize] = d[(7i32 - i as i32) as usize];
                skd[(8i32 + i as i32) as usize] = *p.offset((11i32 + 7i32 - i as i32) as isize);
                i = i.wrapping_add(1);
            }
            i = 0;
            while (i as u32) < 16 {
                bll.ccm_rx.key[i as usize] = ltk[(15i32 - i as i32) as usize];
                i = i.wrapping_add(1);
            }
            ble_aes128(
                &raw mut bll.ccm_rx.key as *const u8,
                &raw mut skd as *const u8,
                &raw mut bll.ccm_rx.key as *mut u8,
            );
            ble_copy(&raw mut bll.ccm_rx.iv as *mut u8, p.offset(19), 4);
            ble_copy(
                (&raw mut bll.ccm_rx.iv as *mut u8).offset(4),
                (&raw mut d as *mut u8).offset(8),
                4,
            );
            bll.ccm_rx.ctr = 0;
            bll.ccm_rx.ctr_hi = 0;
            bll.ccm_tx = bll.ccm_rx;
            bll.ccm_rx.dir = 1;
            bll.ccm_tx.dir = 0;
            ll_ctrl(LL_START_ENC_REQ as u8, &raw mut d as *mut u8, 0);
            bll.enc_rx = 1;
            bll.rproc = P_ENC as u8;
            bll.rproc_t = ble_hw_time_us();
            return;
        }
        6 => {
            if bll.rproc as i32 != P_ENC as i32 || bll.enc_rx == 0 {
                return;
            }
            bll.enc_tx = 1;
            ll_ctrl(LL_START_ENC_RSP as u8, &raw mut d as *mut u8, 0);
            bll.tx_paused = 0;
            bll.rproc = P_NONE as u8;
            ble_host_encrypted();
            return;
        }
        _ => {
            ll_unknown(op);
            return;
        }
    };
}

pub(super) unsafe fn ble_ll_hw_rx(pdu: *const u8, len: u16) {
    let mut n: u8 = 0;
    let mut llid: u8 = 0;
    let mut p: *const u8 = pdu.offset(2);
    if bll.state as i32 != LL_CONN as i32
        || (len as u32) < 2
        || *pdu.offset(1) as u32 > (len as u32).wrapping_sub(2)
    {
        return;
    }
    n = *pdu.offset(1);
    llid = (*pdu as u32 & 3u32) as u8;
    bll.established = 1;
    if bll.enc_rx != 0 && n != 0 {
        if n as u32 > 4u32.wrapping_add(251) {
            return;
        }
        ble_copy(&raw mut bll.rxbuf as *mut u8, p, n as u32);
        if ble_ccm_decrypt(&raw mut bll.ccm_rx, *pdu, &raw mut bll.rxbuf as *mut u8, n) == 0 {
            ll_close(BLE_ERR_MIC_FAILURE as u8);
            return;
        }
        p = &raw mut bll.rxbuf as *mut u8;
        n = (n as u32).wrapping_sub(4) as u8;
    }
    if n as u32 > 251 {
        return;
    }
    if llid as u32 == 3 {
        ll_rx_ctrl(p, n);
    } else if llid != 0 && n != 0 && bll.lproc as i32 != P_TERM as i32 {
        ble_host_rx(p, n, (llid as u32 == 2) as u8);
    }
}

unsafe fn ll_start_procs(now: u32) {
    let mut d: [u8; 8] = [0; 8];
    if bll.lproc as i32 != P_NONE as i32 || bll.established == 0 {
        return;
    }
    if bll.central != 0 {
        llc_start_procs(now);
        return;
    }
    if 251u32 > 27u32
        && bll.len_done == 0
        && (bll.feat_known == 0 || bll.peer_feat as u32 & 1u32 << 5 != 0)
        && (bll.last_evt as u32).wrapping_add(1) as u16 as u32 >= 6
    {
        ll_our_lengths(&raw mut d as *mut u8);
        if ll_ctrl(LL_LENGTH_REQ as u8, &raw mut d as *mut u8, 8) != 0 {
            bll.lproc = P_LEN as u8;
            bll.lproc_t = now;
        }
    } else if bll.feat_known == 0
        && 1i32 != 0
        && (bll.last_evt as u32).wrapping_add(1) as u16 as u32 >= 6
    {
        ble_zero(&raw mut d as *mut u8, 8);
        d[0] = ((if 1i32 != 0 && fm1_ble_pairing_allowed() != 0 {
            1u32 << 0 | 1u32 << 4
        } else {
            0u32
        }) | 1u32 << 1
            | 1u32 << 2
            | 1u32 << 3
            | (if 251u32 > 27u32 { 1u32 << 5 } else { 0u32 })) as u8;
        if ll_ctrl(LL_PERIPHERAL_FEATURE_REQ as u8, &raw mut d as *mut u8, 8) != 0 {
            bll.lproc = P_FEAT as u8;
            bll.lproc_t = now;
        }
    } else if 251u32 > 27u32
        && bll.feat_known != 0
        && bll.len_done == 0
        && bll.peer_feat as u32 & 1u32 << 5 != 0
    {
        ll_our_lengths(&raw mut d as *mut u8);
        if ll_ctrl(LL_LENGTH_REQ as u8, &raw mut d as *mut u8, 8) != 0 {
            bll.lproc = P_LEN as u8;
            bll.lproc_t = now;
        }
    }
}

pub(super) unsafe fn ble_ll_hw_event_end(counter: u16, rx_ok: u8) {
    let now: u32 = ble_hw_time_us();
    if bll.state as i32 != LL_CONN as i32 {
        return;
    }
    bll.last_evt = counter;
    if rx_ok != 0 {
        bll.t_rx = now;
        bll.established = 1;
    }
    if bll.term_rx != 0 {
        ll_close_by(bll.term_reason, BDC_PEER as u8);
        return;
    }
    if bll.upd_pending != 0 && ((counter as i32 - bll.upd.instant as i32) as u16 as u32) < 0x8000 {
        bll.upd_pending = 0;
        bll.interval = bll.upd.interval;
        bll.timeout = bll.upd.timeout;
        bll.t_rx = now;
        if bll.lproc as i32 == P_UPD as i32 {
            bll.lproc = P_NONE as u8;
        }
    }
    if bll.chm_pending != 0 && ((counter as i32 - bll.chm_instant as i32) as u16 as u32) < 0x8000 {
        bll.chm_pending = 0;
        ble_copy(
            &raw mut bll.chm as *mut u8,
            &raw mut bll.new_chm as *mut u8,
            5,
        );
        if bll.lproc as i32 == P_UPD as i32 {
            bll.lproc = P_NONE as u8;
        }
    }
    if bll.established == 0 {
        if now.wrapping_sub(bll.t_start)
            > 1u32
                .wrapping_add(bll.win_offset as u32)
                .wrapping_add(bll.win_size as u32)
                .wrapping_add(6u32.wrapping_mul(bll.interval as u32))
                .wrapping_mul(1250)
        {
            ll_close_by(BLE_ERR_CONN_FAILED as u8, BDC_ESTABLISH as u8);
            return;
        }
    } else if now.wrapping_sub(bll.t_rx) > (bll.timeout as u32).wrapping_mul(10000) {
        ll_close_by(BLE_ERR_CONN_TIMEOUT as u8, BDC_SUPERVISION as u8);
        return;
    }
    if bll.lproc as i32 == P_TERM as i32
        && now.wrapping_sub(bll.lproc_t) > (bll.timeout as u32).wrapping_mul(10000)
    {
        ll_close_by(BLE_ERR_LOCAL_HOST as u8, BDC_TERM_UNACKED as u8);
        return;
    }
    if bll.lproc as i32 != P_NONE as i32
        && bll.lproc as i32 != P_TERM as i32
        && now.wrapping_sub(bll.lproc_t) > 40000000
        || bll.rproc as i32 != P_NONE as i32 && now.wrapping_sub(bll.rproc_t) > 40000000
    {
        ll_close_by(BLE_ERR_LL_RSP_TIMEOUT as u8, BDC_PROC_TIMEOUT as u8);
        return;
    }
    ll_start_procs(now);
    if bll.lproc as i32 != P_TERM as i32 {
        ble_host_event();
    }
}

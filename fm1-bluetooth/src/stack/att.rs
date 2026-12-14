// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Attribute server, local service database, and MIDI delivery for both roles.

use super::adapter::{ble_app_midi_in, ble_app_midi_peek, ble_app_midi_pop, ble_app_state};
use super::gatt::{ble_gattc_midi, ble_gattc_rx};
use super::host::{L2CAP_CID_ATT, ble_gap_name, ble_sig_want_fast};
use super::initiator::ble_ll_central;
use super::link::{ble_ll_connected, ble_ll_encrypted, ble_ll_send, ble_ll_tx_room};
use super::midi::{MIDI_IO, MIDI_SERVICE};
use super::midi::{
    ble_midi_dec, ble_midi_dec_reset, ble_midi_enc, ble_midi_enc_add, ble_midi_enc_begin,
    ble_midi_enc_len, ble_midi_enc_reset, ble_midi_last_ts,
};
use super::prim::{ble_copy, ble_eq, ble_min, ble_rd16, ble_wr16};

#[derive(Copy, Clone)]
#[repr(C)]
struct AttState {
    mtu: u16,
    ccc_sc: u8,
    ccc_midi: u8,
    sc_due: u8,
    ind_wait: u8,
    enc: ble_midi_enc,
    dec: ble_midi_dec,
    buf: [u8; 247],
    dyn_0: [u8; 2],
}
const ATT_ERR_PDU: u32 = 4;
const ATT_ERR_NOT_SUPP: u32 = 6;
const H_SC_CCC: u32 = 11;
const ATT_ERR_VAL_LEN: u32 = 13;
const H_MIDI_IO: u32 = 14;
const ATT_ERR_AUTHEN: u32 = 5;
const H_MIDI_CCC: u32 = 15;
const ATT_ERR_WRITE: u32 = 3;
const A_W: u32 = 2;

#[derive(Copy, Clone)]
#[repr(C)]
struct Attribute {
    type_0: u16,
    flags: u8,
    len: u8,
    val: *const u8,
}
const A_R: u32 = 1;
const A_128: u32 = 8;
const A_SVC: u32 = 4;
const H_SC: u32 = 10;
const H_PPCP: u32 = 7;
const H_APP: u32 = 5;
const H_NAME: u32 = 3;
const ATT_ERR_HANDLE: u32 = 1;
const H_LAST: u32 = 15;
const ATT_ERR_OFFSET: u32 = 7;
const ATT_ERR_READ: u32 = 2;
const ATT_ERR_NOT_FOUND: u32 = 10;
const ATT_ERR_GROUP: u32 = 16;
const H_MIDI_D: u32 = 13;
const H_MIDI: u32 = 12;
const H_SC_D: u32 = 9;
const H_GATT: u32 = 8;
const H_PPCP_D: u32 = 6;
const H_APP_D: u32 = 4;
const H_NAME_D: u32 = 2;
const H_GAP: u32 = 1;

static ATT_BASE: [u8; 16] = [
    0xfb, 0x34, 0x9b, 0x5f, 0x80, 0, 0, 0x80, 0, 0x10, 0, 0, 0, 0, 0, 0,
];

static V_GAP: [u8; 2] = [0, 0x18];

static V_GATT: [u8; 2] = [0x1, 0x18];

static V_NAME_D: [u8; 5] = [0x2, H_NAME as u8, 0, 0, 0x2a];

static V_APP_D: [u8; 5] = [0x2, H_APP as u8, 0, 0x1, 0x2a];

static V_PPCP_D: [u8; 5] = [0x2, H_PPCP as u8, 0, 0x4, 0x2a];

static V_SC_D: [u8; 5] = [0x20, H_SC as u8, 0, 0x5, 0x2a];

static V_APP: [u8; 2] = [(0u32 & 0xffu32) as u8, (0u32 >> 8i32) as u8];

static V_PPCP: [u8; 8] = [
    (6u32 & 0xffu32) as u8,
    (6u32 >> 8i32) as u8,
    (9u32 & 0xffu32) as u8,
    (9u32 >> 8i32) as u8,
    (0u32 & 0xffu32) as u8,
    (0u32 >> 8i32) as u8,
    (100u32 & 0xffu32) as u8,
    (100u32 >> 8i32) as u8,
];

static V_SC: [u8; 4] = [0x1, 0, 0xff, 0xff];

static V_MIDI_D: [u8; 19] = [
    0x16,
    H_MIDI_IO as u8,
    0,
    0xf3,
    0x6b,
    0x10,
    0x9d,
    0x66,
    0xf2,
    0xa9,
    0xa1,
    0x12,
    0x41,
    0x68,
    0x38,
    0xdb,
    0xe5,
    0x72,
    0x77,
];

static mut ATT_DB: [Attribute; 16] = {
    [
        Attribute {
            type_0: 0u16,
            flags: 0u8,
            len: 0u8,
            val: core::ptr::null::<u8>(),
        },
        Attribute {
            type_0: 0x2800u16,
            flags: (A_R as i32 | A_SVC as i32) as u8,
            len: 2u8,
            val: &raw const V_GAP as *const u8,
        },
        Attribute {
            type_0: 0x2803u16,
            flags: A_R as u8,
            len: 5u8,
            val: &raw const V_NAME_D as *const u8,
        },
        Attribute {
            type_0: 0x2a00u16,
            flags: A_R as u8,
            len: 1u8,
            val: core::ptr::null::<u8>(),
        },
        Attribute {
            type_0: 0x2803u16,
            flags: A_R as u8,
            len: 5u8,
            val: &raw const V_APP_D as *const u8,
        },
        Attribute {
            type_0: 0x2a01u16,
            flags: A_R as u8,
            len: 2u8,
            val: &raw const V_APP as *const u8,
        },
        Attribute {
            type_0: 0x2803u16,
            flags: A_R as u8,
            len: 5u8,
            val: &raw const V_PPCP_D as *const u8,
        },
        Attribute {
            type_0: 0x2a04u16,
            flags: A_R as u8,
            len: 8u8,
            val: &raw const V_PPCP as *const u8,
        },
        Attribute {
            type_0: 0x2800u16,
            flags: (A_R as i32 | A_SVC as i32) as u8,
            len: 2u8,
            val: &raw const V_GATT as *const u8,
        },
        Attribute {
            type_0: 0x2803u16,
            flags: A_R as u8,
            len: 5u8,
            val: &raw const V_SC_D as *const u8,
        },
        Attribute {
            type_0: 0x2a05u16,
            flags: 0u8,
            len: 4u8,
            val: &raw const V_SC as *const u8,
        },
        Attribute {
            type_0: 0x2902u16,
            flags: (A_R as i32 | A_W as i32) as u8,
            len: 2u8,
            val: core::ptr::null::<u8>(),
        },
        Attribute {
            type_0: 0x2800u16,
            flags: (A_R as i32 | A_SVC as i32) as u8,
            len: 16u8,
            val: MIDI_SERVICE.as_ptr(),
        },
        Attribute {
            type_0: 0x2803u16,
            flags: A_R as u8,
            len: 19u8,
            val: &raw const V_MIDI_D as *const u8,
        },
        Attribute {
            type_0: 0u16,
            flags: (A_R as i32 | A_W as i32 | A_128 as i32) as u8,
            len: 0u8,
            val: core::ptr::null::<u8>(),
        },
        Attribute {
            type_0: 0x2902u16,
            flags: (A_R as i32 | A_W as i32) as u8,
            len: 2u8,
            val: core::ptr::null::<u8>(),
        },
    ]
};

static mut batt: AttState = AttState {
    mtu: 0,
    ccc_sc: 0,
    ccc_midi: 0,
    sc_due: 0,
    ind_wait: 0,
    enc: ble_midi_enc {
        buf: core::ptr::null::<u8>() as *mut u8,
        cap: 0,
        len: 0,
        hi: 0,
        lo: 0,
        rs: 0,
        sysex: 0,
    },
    dec: ble_midi_dec {
        rs: 0,
        need: 0,
        got: 0,
        d: [0; 2],
        cur: 0,
        sysex: 0,
        sx_n: 0,
        sx: [0; 3],
    },
    buf: [0; 247],
    dyn_0: [0; 2],
};

pub(super) unsafe fn ble_att_reset() {
    batt.mtu = 23;
    batt.ind_wait = 0;
    batt.sc_due = batt.ind_wait;
    batt.ccc_midi = batt.sc_due;
    batt.ccc_sc = batt.ccc_midi;
    ble_midi_enc_reset(&raw mut batt.enc);
    ble_midi_dec_reset(&raw mut batt.dec);
}

pub(super) unsafe fn ble_midi_ready() -> i32 {
    if ble_ll_central() != 0 {
        return (ble_gattc_midi() as i32 != 0) as i32;
    }
    return (ble_ll_connected() != 0 && batt.ccc_midi as u32 & 1u32 != 0) as i32;
}

pub(super) unsafe fn ble_att_set_mtu(client_mtu: u16) {
    batt.mtu = ble_min(
        if (client_mtu as u32) < 23 {
            23u32
        } else {
            client_mtu as u32
        },
        247,
    ) as u16;
}

unsafe fn att_send(n: u16) {
    ble_ll_send(L2CAP_CID_ATT as u16, &raw mut batt.buf as *mut u8, n);
}

unsafe fn att_need_enc(h: u16) -> i32 {
    return (0i32 != 0
        && (h as i32 == H_MIDI_IO as i32 || h as i32 == H_MIDI_CCC as i32)
        && ble_ll_encrypted() == 0) as i32;
}

unsafe fn att_error(op: u8, h: u16, err: u8) {
    batt.buf[0] = 0x1;
    batt.buf[1] = op;
    ble_wr16((&raw mut batt.buf as *mut u8).offset(2), h as u32);
    batt.buf[4] = err;
    att_send(5);
}

unsafe fn att_len(h: u16, v: *mut *const u8) -> u8 {
    if !ATT_DB[h as usize].val.is_null() || ATT_DB[h as usize].len == 0 {
        *v = ATT_DB[h as usize].val;
        return ATT_DB[h as usize].len;
    }
    if h as i32 == H_NAME as i32 {
        return ble_gap_name(v);
    }
    batt.dyn_0[0] = (if h as i32 == H_SC_CCC as i32 {
        batt.ccc_sc as i32
    } else {
        batt.ccc_midi as i32
    }) as u8;
    batt.dyn_0[1] = 0;
    *v = &raw mut batt.dyn_0 as *mut u8;
    return 2;
}

unsafe fn att_uuid16(u: *const u8, n: u16) -> u16 {
    if n as u32 == 2 {
        return ble_rd16(u);
    }
    if n as u32 == 16
        && ble_eq(u, &raw const ATT_BASE as *const u8, 12) != 0
        && *u.offset(14) == 0
        && *u.offset(15) == 0
    {
        return ble_rd16(u.offset(12));
    }
    return 0;
}

unsafe fn att_type_is(h: u16, u: *const u8, n: u16) -> i32 {
    if ATT_DB[h as usize].flags as i32 & A_128 as i32 != 0 {
        return (n as u32 == 16 && ble_eq(u, MIDI_IO.as_ptr(), 16) != 0) as i32;
    }
    return (ATT_DB[h as usize].type_0 as i32 == att_uuid16(u, n) as i32
        && ATT_DB[h as usize].type_0 != 0) as i32;
}

unsafe fn att_group_end(mut h: u16) -> u16 {
    while (h as i32) < H_LAST as i32
        && ATT_DB[(h as u32).wrapping_add(1) as usize].flags as i32 & A_SVC as i32 == 0
    {
        h = h.wrapping_add(1);
    }
    return h;
}

unsafe fn att_range(p: *const u8, s: *mut u16, e: *mut u16) -> i32 {
    *s = ble_rd16(p.offset(1));
    *e = ble_rd16(p.offset(3));
    if *s == 0 || *s as i32 > *e as i32 {
        att_error(*p, *s, ATT_ERR_HANDLE as u8);
        return 0;
    }
    return 1;
}

unsafe fn att_find_info(p: *const u8) {
    let mut s: u16 = 0;
    let mut e: u16 = 0;
    let mut h: u16 = 0;
    let mut k: u16 = 2;
    if att_range(p, &raw mut s, &raw mut e) == 0 {
        return;
    }
    batt.buf[0] = 0x5;
    h = s;
    while h as i32 <= e as i32 && h as i32 <= H_LAST as i32 {
        let fmt: u8 = (if ATT_DB[h as usize].flags as i32 & A_128 as i32 != 0 {
            2u32
        } else {
            1u32
        }) as u8;
        let ul: u8 = (if fmt as u32 == 2 { 16u32 } else { 2u32 }) as u8;
        if k as u32 == 2 {
            batt.buf[1] = fmt;
        } else if batt.buf[1] as i32 != fmt as i32 {
            break;
        }
        if (k as u32).wrapping_add(2).wrapping_add(ul as u32) > batt.mtu as u32 {
            break;
        }
        ble_wr16((&raw mut batt.buf as *mut u8).offset(k as isize), h as u32);
        if fmt as u32 == 2 {
            ble_copy(
                (&raw mut batt.buf as *mut u8).offset(k as isize).offset(2),
                MIDI_IO.as_ptr(),
                16,
            );
        } else {
            ble_wr16(
                (&raw mut batt.buf as *mut u8).offset(k as isize).offset(2),
                ATT_DB[h as usize].type_0 as u32,
            );
        }
        k = (k as u32).wrapping_add(2).wrapping_add(ul as u32) as u16;
        h = h.wrapping_add(1);
    }
    if k as u32 == 2 {
        att_error(*p, s, ATT_ERR_NOT_FOUND as u8);
    } else {
        att_send(k);
    };
}

unsafe fn att_find_by_type(p: *const u8, n: u16) {
    let mut s: u16 = 0;
    let mut e: u16 = 0;
    let mut h: u16 = 0;
    let mut k: u16 = 1;
    let type_0: u16 = ble_rd16(p.offset(5));
    if att_range(p, &raw mut s, &raw mut e) == 0 {
        return;
    }
    batt.buf[0] = 0x7;
    h = s;
    while h as i32 <= e as i32
        && h as i32 <= H_LAST as i32
        && (k as u32).wrapping_add(4) <= batt.mtu as u32
    {
        let mut v: *const u8 = core::ptr::null::<u8>();
        let mut vl: u8 = 0;
        if !(ATT_DB[h as usize].flags as i32 & A_128 as i32 != 0
            || ATT_DB[h as usize].type_0 as i32 != type_0 as i32)
        {
            vl = att_len(h, &raw mut v);
            if !(vl as u32 != (n as u32).wrapping_sub(7) || ble_eq(v, p.offset(7), vl as u32) == 0)
            {
                ble_wr16((&raw mut batt.buf as *mut u8).offset(k as isize), h as u32);
                ble_wr16(
                    (&raw mut batt.buf as *mut u8).offset(k as isize).offset(2),
                    (if ATT_DB[h as usize].flags as i32 & A_SVC as i32 != 0 {
                        att_group_end(h) as i32
                    } else {
                        h as i32
                    }) as u32,
                );
                k = (k as u32).wrapping_add(4) as u16;
            }
        }
        h = h.wrapping_add(1);
    }
    if k as u32 == 1 {
        att_error(*p, s, ATT_ERR_NOT_FOUND as u8);
    } else {
        att_send(k);
    };
}

unsafe fn att_read_by(p: *const u8, n: u16) {
    let mut s: u16 = 0;
    let mut e: u16 = 0;
    let mut h: u16 = 0;
    let mut k: u16 = 2;
    let grp: u16 = (*p as u32 == 0x10) as u16;
    let ul: u16 = (n as u32).wrapping_sub(5) as u16;
    let mut t: u16 = 0;
    if ul as u32 != 2 && ul as u32 != 16 {
        att_error(*p, 0, ATT_ERR_PDU as u8);
        return;
    }
    if att_range(p, &raw mut s, &raw mut e) == 0 {
        return;
    }
    t = att_uuid16(p.offset(5), ul);
    if grp != 0 && t as u32 != 0x2800 && t as u32 != 0x2801 {
        att_error(*p, s, ATT_ERR_GROUP as u8);
        return;
    }
    batt.buf[0] = (*p as u32).wrapping_add(1) as u8;
    h = s;
    while h as i32 <= e as i32 && h as i32 <= H_LAST as i32 {
        let mut v: *const u8 = core::ptr::null::<u8>();
        let mut vl: u32 = 0;
        let mut el: u32 = 0;
        if !(att_type_is(h, p.offset(5), ul) == 0) {
            if ATT_DB[h as usize].flags as i32 & A_R as i32 == 0 {
                if !(k as u32 == 2) {
                    break;
                }
                att_error(*p, h, ATT_ERR_READ as u8);
                return;
            } else {
                vl = ble_min(
                    att_len(h, &raw mut v) as u32,
                    (batt.mtu as u32).wrapping_sub(2).wrapping_sub(if grp != 0 {
                        4u32
                    } else {
                        2u32
                    }),
                );
                vl = ble_min(vl, 251);
                el = (if grp != 0 { 4u32 } else { 2u32 }).wrapping_add(vl);
                if k as u32 == 2 {
                    batt.buf[1] = el as u8;
                } else if batt.buf[1] as u32 != el || (k as u32).wrapping_add(el) > batt.mtu as u32
                {
                    break;
                }
                ble_wr16((&raw mut batt.buf as *mut u8).offset(k as isize), h as u32);
                if grp != 0 {
                    ble_wr16(
                        (&raw mut batt.buf as *mut u8).offset(k as isize).offset(2),
                        att_group_end(h) as u32,
                    );
                }
                ble_copy(
                    (&raw mut batt.buf as *mut u8)
                        .offset(k as isize)
                        .offset(el as isize)
                        .offset(-(vl as isize)),
                    v,
                    vl,
                );
                k = (k as u32).wrapping_add(el) as u16;
            }
        }
        h = h.wrapping_add(1);
    }
    if k as u32 == 2 {
        att_error(*p, s, ATT_ERR_NOT_FOUND as u8);
    } else {
        att_send(k);
    };
}

unsafe fn att_read(p: *const u8, n: u16) {
    let h: u16 = ble_rd16(p.offset(1));
    let off: u16 = (if *p as u32 == 0xc {
        ble_rd16(p.offset(3)) as u32
    } else {
        0u32
    }) as u16;
    let mut v: *const u8 = core::ptr::null::<u8>();
    let mut vl: u32 = 0;
    if (n as u32) < (if *p as u32 == 0xc { 5u32 } else { 3u32 }) {
        att_error(*p, 0, ATT_ERR_PDU as u8);
        return;
    }
    if h == 0 || h as i32 > H_LAST as i32 {
        att_error(*p, h, ATT_ERR_HANDLE as u8);
        return;
    }
    if ATT_DB[h as usize].flags as i32 & A_R as i32 == 0 {
        att_error(*p, h, ATT_ERR_READ as u8);
        return;
    }
    if att_need_enc(h) != 0 {
        att_error(*p, h, ATT_ERR_AUTHEN as u8);
        return;
    }
    vl = att_len(h, &raw mut v) as u32;
    if off as u32 > vl {
        att_error(*p, h, ATT_ERR_OFFSET as u8);
        return;
    }
    vl = ble_min(
        vl.wrapping_sub(off as u32),
        (batt.mtu as u32).wrapping_sub(1),
    );
    batt.buf[0] = (*p as u32).wrapping_add(1) as u8;
    if vl != 0 {
        ble_copy(
            (&raw mut batt.buf as *mut u8).offset(1),
            v.offset(off as isize),
            vl,
        );
    }
    att_send(1u32.wrapping_add(vl) as u16);
}

unsafe fn att_midi_in(ctx: *mut core::ffi::c_void, pkt: u32, ts: u16) {
    ble_app_midi_in(pkt, ts, *(ctx as *const u16));
}

pub(super) unsafe fn ble_att_midi_packet(v: *const u8, n: u16) {
    let mut last: u16 = ble_midi_last_ts(v, n);
    ble_midi_dec(
        &raw mut batt.dec,
        v,
        n,
        Some(att_midi_in),
        &raw mut last as *mut core::ffi::c_void,
    );
}

unsafe fn att_write(h: u16, v: *const u8, n: u16) -> u8 {
    if h == 0 || h as i32 > H_LAST as i32 {
        return ATT_ERR_HANDLE as u8;
    }
    if ATT_DB[h as usize].flags as i32 & A_W as i32 == 0 {
        return ATT_ERR_WRITE as u8;
    }
    if att_need_enc(h) != 0 {
        return ATT_ERR_AUTHEN as u8;
    }
    if h as i32 == H_MIDI_IO as i32 {
        ble_att_midi_packet(v, n);
        return 0;
    }
    if n as u32 != 2 {
        return ATT_ERR_VAL_LEN as u8;
    }
    if h as i32 == H_SC_CCC as i32 {
        batt.ccc_sc = (*v as u32 & 2u32) as u8;
        // This configuration never sends a Service Changed indication.
        batt.sc_due = 0;
    } else {
        let was: u8 = batt.ccc_midi;
        batt.ccc_midi = (*v as u32 & 1u32) as u8;
        if batt.ccc_midi as i32 != was as i32 {
            if batt.ccc_midi != 0 {
                ble_midi_enc_reset(&raw mut batt.enc);
                ble_sig_want_fast();
            }
            ble_app_state();
        }
    }
    return 0;
}

pub(super) unsafe fn ble_att_rx(p: *const u8, n: u16) {
    let mut op: u8 = 0;
    let mut err: u8 = 0;
    if n == 0 {
        return;
    }
    op = *p;
    if ble_ll_central() != 0 && ble_gattc_rx(p, n) != 0 {
        return;
    }
    match op as i32 {
        2 => {
            if !(n as u32 != 3) {
                batt.mtu = ble_min(
                    if (ble_rd16(p.offset(1)) as u32) < 23 {
                        23u32
                    } else {
                        ble_rd16(p.offset(1)) as u32
                    },
                    247,
                ) as u16;
                batt.buf[0] = 0x3;
                ble_wr16((&raw mut batt.buf as *mut u8).offset(1), 247);
                att_send(3);
                return;
            }
        }
        4 => {
            if !(n as u32 != 5) {
                att_find_info(p);
                return;
            }
        }
        6 => {
            if !((n as u32) < 7) {
                att_find_by_type(p, n);
                return;
            }
        }
        8 | 16 => {
            if !((n as u32) < 7) {
                att_read_by(p, n);
                return;
            }
        }
        10 | 12 => {
            att_read(p, n);
            return;
        }
        18 | 82 => {
            if !((n as u32) < 3) {
                err = att_write(
                    ble_rd16(p.offset(1)),
                    p.offset(3),
                    (n as u32).wrapping_sub(3) as u16,
                );
                if op as i32 == 0x52 {
                    return;
                }
                if err != 0 {
                    att_error(op, ble_rd16(p.offset(1)), err);
                } else {
                    batt.buf[0] = 0x13;
                    att_send(1);
                }
                return;
            }
        }
        30 => {
            batt.ind_wait = 0;
            return;
        }
        _ => {
            if op as u32 & 0x40u32 == 0 && op as u32 & 1u32 == 0 && op as u32 != 0x1e {
                att_error(op, 0, ATT_ERR_NOT_SUPP as u8);
            }
            return;
        }
    }
    att_error(op, 0, ATT_ERR_PDU as u8);
}

unsafe fn att_midi_out() {
    let mut pkt: u32 = 0;
    let mut t: u32 = 0;
    let mut k: u32 = 0;
    let mut h: u16 = H_MIDI_IO as u16;
    let mut op: u8 = 0x1b;
    let mut on: u8 = (batt.ccc_midi as u32 & 1u32) as u8;
    if ble_ll_central() != 0 {
        h = ble_gattc_midi();
        op = 0x52;
        on = (h != 0) as u8;
    }
    if on == 0 {
        while ble_app_midi_peek(&raw mut pkt, &raw mut t) != 0 {
            ble_app_midi_pop();
        }
        return;
    }
    k = 0;
    while k < 2 {
        let mut len: u16 = 0;
        if ble_app_midi_peek(&raw mut pkt, &raw mut t) == 0
            || ble_ll_tx_room() < (batt.mtu as u32).wrapping_add(247u32.wrapping_add(8))
        {
            return;
        }
        ble_midi_enc_begin(
            &raw mut batt.enc,
            (&raw mut batt.buf as *mut u8).offset(3),
            (batt.mtu as u32).wrapping_sub(3) as u16,
        );
        while ble_app_midi_peek(&raw mut pkt, &raw mut t) != 0 {
            let r: i32 = ble_midi_enc_add(&raw mut batt.enc, pkt, t);
            if r == 0 {
                break;
            }
            ble_app_midi_pop();
        }
        len = ble_midi_enc_len(&raw mut batt.enc);
        if len == 0 {
            return;
        }
        batt.buf[0] = op;
        ble_wr16((&raw mut batt.buf as *mut u8).offset(1), h as u32);
        att_send(3u32.wrapping_add(len as u32) as u16);
        k = k.wrapping_add(1);
    }
}

pub(super) unsafe fn ble_att_event() {
    if batt.sc_due != 0
        && batt.ind_wait == 0
        && ble_ll_tx_room() >= 7u32.wrapping_add(247u32.wrapping_add(8))
    {
        batt.buf[0] = 0x1d;
        ble_wr16((&raw mut batt.buf as *mut u8).offset(1), H_SC);
        ble_copy(
            (&raw mut batt.buf as *mut u8).offset(3),
            &raw const V_SC as *const u8,
            4,
        );
        att_send(7);
        batt.sc_due = 0;
        batt.ind_wait = 1;
    }
    att_midi_out();
}

#[cfg(test)]
mod tests {
    use super::ble_att_event;
    use crate::stack::host::ble_enable;
    use crate::stack::link::{LL_ADV, ble_ll_hw_connect_ind, ble_ll_hw_event_end, bll};
    use crate::stack::radio::{Event, Peer};

    fn connect(peer: &mut Peer) {
        // SAFETY: The peer owns the stack lock. Copy both advertising packets
        // while the simulated radio is idle so no borrow of link state escapes.
        let (state, adv, adv_len, scan, scan_len) = unsafe {
            ble_enable(1);
            (bll.state, bll.adv, bll.adv_len, bll.sr, bll.sr_len)
        };
        assert_eq!(u32::from(state), LL_ADV);
        // The advertisement lists the 128-bit MIDI service in wire order.
        // The scan response carries a complete name derived from the address.
        assert_eq!(
            &adv[11..usize::from(adv_len)],
            &[
                17, 7, 0, 0xc7, 0xc4, 0x4e, 0xe3, 0x6c, 0x51, 0xa7, 0x33, 0x4b, 0xe8, 0xed, 0x5a,
                0x0e, 0xb8, 3
            ]
        );
        assert_eq!(&scan[8..usize::from(scan_len)], b"\x0a\x09FM-1 ABCD");

        let request: [u8; 36] = [
            0xc5, 34, 1, 2, 3, 4, 5, 0xc0, 0xcd, 0xab, 3, 4, 5, 0xc0, 0x6b, 0x4a, 0x65, 0x50, 0x56,
            0x34, 0x12, 2, 0, 0, 6, 0, 0, 0, 72, 0, 255, 255, 255, 255, 31, 7,
        ];
        // SAFETY: The peer still owns the stack and all 36 request bytes
        // are readable until the connection handler returns.
        assert_eq!(unsafe { ble_ll_hw_connect_ind(request.as_ptr(), 36) }, 1);
        assert_eq!(peer.events(), [Event::Link(1, 0, 0)]);
    }

    #[test]
    fn a_fragmented_midi_write_is_delivered_once_when_complete() {
        let mut peer = Peer::new();
        connect(&mut peer);

        // Split a write after the timestamp, in the middle of the MIDI
        // value. A continuation without a preceding L2CAP header is ignored.
        let tail = [1, 3, 0x90, 60, 100];
        peer.rx(&tail);
        peer.rx(&[2, 9, 8, 0, 4, 0, 0x52, 14, 0, 0x80, 0x81]);
        assert!(peer.events().is_empty());
        peer.rx(&tail);
        peer.rx(&tail);
        assert_eq!(peer.events(), [Event::Midi([9, 0x90, 60, 100], 1, 1)]);
    }

    #[test]
    fn peripheral_receives_writes_and_notifies_after_subscription() {
        let mut peer = Peer::new();
        connect(&mut peer);

        // One write to handle 14 carries two controller changes under running
        // status. The 13-bit clock wraps, so both report a final time of zero.
        peer.rx(&[
            2, 15, 11, 0, 4, 0, 0x52, 14, 0, 0xbf, 0xff, 0xb0, 7, 64, 0x80, 7, 127,
        ]);
        assert_eq!(
            peer.events(),
            [
                Event::Midi([11, 0xb0, 7, 64], 8191, 0),
                Event::Midi([11, 0xb0, 7, 127], 0, 0)
            ]
        );

        // Enable notifications through the client configuration at handle 15.
        peer.rx(&[2, 9, 5, 0, 4, 0, 0x12, 15, 0, 1, 0]);
        assert_eq!(peer.events(), [Event::Link(1, 1, 0)]);
        peer.send([9, 0x90, 60, 100], 8191);
        // SAFETY: The peer serializes this ATT event with all radio callbacks.
        unsafe { ble_att_event() };

        // The write response sets the link's More Data bit because the MIDI
        // notification follows it in the transmit queue.
        assert_eq!(peer.tx(), [0x12, 5, 1, 0, 4, 0, 0x13]);
        assert_eq!(
            peer.tx(),
            [2, 12, 8, 0, 4, 0, 0x1b, 14, 0, 0xbf, 0xff, 0x90, 60, 100]
        );

        peer.rx(&[3, 2, 2, 0x13]);
        // SAFETY: The peer still holds the lock as the radio ends this event.
        let state = unsafe {
            ble_ll_hw_event_end(0, 1);
            bll.state
        };
        assert_eq!(peer.events(), [Event::Link(0, 0, 0)]);
        assert_eq!(u32::from(state), LL_ADV);
    }

    /// Read the first handle beyond the service database, as in [fm1-base].
    ///
    /// [fm1-base]: https://github.com/charlesvestal/fm1-base/blob/a62027dd80f663e1bec8e22662c8343872d76cb8/tests/bt/ble_stack_test.c#L633-L634
    #[test]
    fn invalid_handle_error_echoes_the_read_opcode_and_handle() {
        let mut peer = Peer::new();
        connect(&mut peer);
        peer.rx(&[2, 7, 3, 0, 4, 0, 0x0a, 16, 0]);
        assert_eq!(peer.tx(), [2, 9, 5, 0, 4, 0, 0x01, 0x0a, 16, 0, 0x01]);
        assert!(peer.events().is_empty());
    }
}

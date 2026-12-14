// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! GAP, L2CAP reassembly, signalling, and dispatch to ATT and SMP.

use super::adapter::ble_app_state;
use super::att::{ble_att_event, ble_att_reset, ble_att_rx};
use super::central::{
    ble_central_connected, ble_central_disconnected, ble_central_event, ble_central_sig,
};
use super::initiator::ble_ll_central;
use super::link::{
    ble_ll_connected, ble_ll_enable, ble_ll_init, ble_ll_interval, ble_ll_send, ble_ll_set_adv_data,
};
use super::midi::MIDI_SERVICE;
use super::prim::{ble_copy, ble_eq, ble_min, ble_rd16, ble_wr16};
use super::security::{ble_smp_connected, ble_smp_reset, ble_smp_rx, ble_smp_stk};
pub(super) const L2CAP_CID_ATT: u32 = 4;

#[derive(Copy, Clone)]
#[repr(C)]
struct HostState {
    rx: [u8; 251],
    have: u16,
    need: u16,
    skip: u16,
    sig_id: u8,
    fast: u8,
    audio: u8,
    slow: u8,
    asked: u8,
    ask_us: u32,
}
pub(super) const L2CAP_CID_SMP: u32 = 6;
const L2CAP_CID_SIG: u32 = 5;

#[derive(Copy, Clone)]
#[repr(C)]
struct LinkKey {
    valid: u8,
    rand: [u8; 8],
    ltk: [u8; 16],
    ediv: u16,
}

static mut bhs: HostState = HostState {
    rx: [0; 251],
    have: 0,
    need: 0,
    skip: 0,
    sig_id: 0,
    fast: 0,
    audio: 0,
    slow: 0,
    asked: 0,
    ask_us: 0,
};

const NAME_LEN: u8 = 9;
static mut GAP_NAME: [u8; NAME_LEN as usize] = *b"FM-1 0000";

pub(super) unsafe fn ble_gap_name(p: *mut *const u8) -> u8 {
    *p = (&raw const GAP_NAME).cast();
    NAME_LEN
}

pub(super) unsafe fn ble_init(addr: *const u8, addr_random: u8) {
    // The advertising data holds the flags followed by a complete list of
    // 128-bit service UUIDs. Each length includes its type and payload.
    let mut ad = [0; 21];
    ad[..5].copy_from_slice(&[2, 0x01, 0x06, 17, 0x07]);
    ad[5..].copy_from_slice(&MIDI_SERVICE);

    // Display the low two address bytes as four hexadecimal digits.
    // BLE supplies the least significant byte first, so display byte 1 first.
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let high = *addr.add(1);
    let low = *addr;
    let mut name = *b"FM-1 0000";
    name[5] = HEX[usize::from(high >> 4)];
    name[6] = HEX[usize::from(high & 15)];
    name[7] = HEX[usize::from(low >> 4)];
    name[8] = HEX[usize::from(low & 15)];
    GAP_NAME = name;

    // The scan response and the local GATT attribute return the same name.
    let mut response = [0; NAME_LEN as usize + 2];
    response[..2].copy_from_slice(&[NAME_LEN + 1, 0x09]);
    response[2..].copy_from_slice(&name);
    ble_ll_init(addr, addr_random);
    ble_ll_set_adv_data(ad.as_ptr(), 21, response.as_ptr(), NAME_LEN + 2);
    ble_att_reset();
}

pub(super) unsafe fn ble_enable(on: i32) {
    ble_ll_enable(on);
}

pub(super) unsafe fn ble_connected() -> i32 {
    return ble_ll_connected();
}

pub(super) unsafe fn ble_host_connected() {
    bhs.skip = 0;
    bhs.need = bhs.skip;
    bhs.have = bhs.need;
    bhs.asked = 0;
    bhs.slow = bhs.asked;
    bhs.fast = bhs.slow;
    ble_att_reset();
    ble_smp_connected();
    ble_central_connected();
    ble_app_state();
}

pub(super) unsafe fn ble_host_disconnected(reason: u8) {
    bhs.skip = 0;
    bhs.need = bhs.skip;
    bhs.have = bhs.need;
    ble_att_reset();
    ble_smp_reset();
    ble_central_disconnected(reason);
    ble_app_state();
}

unsafe fn sig_send(code: u8, id: u8, d: *const u8, n: u16) -> i32 {
    let mut p: [u8; 12] = [0; 12];
    p[0] = code;
    p[1] = id;
    ble_wr16((&raw mut p as *mut u8).offset(2), n as u32);
    ble_copy((&raw mut p as *mut u8).offset(4), d, n as u32);
    return ble_ll_send(
        L2CAP_CID_SIG as u16,
        &raw mut p as *mut u8,
        4u32.wrapping_add(n as u32) as u16,
    );
}

unsafe fn sig_conn_params(lo: u16, hi: u16, timeout: u16) -> i32 {
    let mut d: [u8; 8] = [0; 8];
    ble_wr16(&raw mut d as *mut u8, lo as u32);
    ble_wr16((&raw mut d as *mut u8).offset(2), hi as u32);
    ble_wr16((&raw mut d as *mut u8).offset(4), 0);
    ble_wr16((&raw mut d as *mut u8).offset(6), timeout as u32);
    bhs.sig_id = bhs.sig_id.wrapping_add(1);
    if bhs.sig_id == 0 {
        bhs.sig_id = 1;
    }
    return sig_send(0x12, bhs.sig_id, &raw mut d as *mut u8, 8);
}

pub(super) unsafe fn ble_sig_want_fast() {
    let iv: u16 = ble_ll_interval();
    if ble_ll_central() != 0 {
        return;
    }
    if bhs.fast != 0 || iv == 0 {
        return;
    }
    bhs.fast = 3;
    if (iv as u32) < 6 || iv as u32 > 9 {
        bhs.fast = 1;
        sig_conn_params(6, 9, 100);
    }
}

pub(super) unsafe fn ble_host_audio() -> i32 {
    return bhs.audio as i32;
}

unsafe fn sig_rx(p: *const u8, n: u16) {
    let mut code: u8 = 0;
    let mut id: u8 = 0;
    let mut d: [u8; 2] = [0, 0];
    if (n as u32) < 4
        || (ble_rd16(p.offset(2)) as u32).wrapping_add(4) > n as u32
        || *p.offset(1) == 0
    {
        return;
    }
    code = *p;
    id = *p.offset(1);
    match code as i32 {
        19 => {
            if id as i32 != bhs.sig_id as i32 || (n as u32) < 6 {
                return;
            }
            if ble_rd16(p.offset(4)) as i32 != 0 && bhs.fast as i32 == 1 && 12u32 > 0u32 {
                bhs.fast = 2;
                sig_conn_params(12, 12, 100);
            } else {
                bhs.fast = 3;
            }
            return;
        }
        1 => {
            if id as i32 == bhs.sig_id as i32 {
                bhs.fast = 3;
            }
            return;
        }
        7 | 21 | 22 | 24 | 26 => return,
        18 => {
            if ble_ll_central() != 0 {
                d[0] = ble_central_sig(p.offset(4), (n as u32).wrapping_sub(4) as u16);
                sig_send(0x13, id, &raw mut d as *mut u8, 2);
            } else {
                sig_send(0x1, id, &raw mut d as *mut u8, 2);
            }
            return;
        }
        _ => {
            sig_send(0x1, id, &raw mut d as *mut u8, 2);
            return;
        }
    };
}

unsafe fn l2cap_frame(f: *const u8, n: u16) {
    let cid: u16 = ble_rd16(f.offset(2));

    if cid as i32 == L2CAP_CID_ATT as i32 {
        ble_att_rx(f.offset(4), (n as u32).wrapping_sub(4) as u16);
    } else if cid as i32 == L2CAP_CID_SIG as i32 {
        sig_rx(f.offset(4), (n as u32).wrapping_sub(4) as u16);
    } else if cid as i32 == L2CAP_CID_SMP as i32 {
        ble_smp_rx(f.offset(4), (n as u32).wrapping_sub(4) as u16);
    }
}

pub(super) unsafe fn ble_host_rx(p: *const u8, len: u8, start: u8) {
    let mut take: u32 = 0;
    if start != 0 {
        bhs.skip = 0;
        bhs.need = bhs.skip;
        bhs.have = bhs.need;
        if (len as u32) < 2 {
            return;
        }
        bhs.need = (ble_rd16(p) as u32).wrapping_add(4) as u16;
        if bhs.need as usize > size_of::<[u8; 251]>() {
            bhs.skip = (bhs.need as u32).wrapping_sub(ble_min(len as u32, bhs.need as u32)) as u16;
            bhs.need = 0;
            return;
        }
    } else if bhs.skip != 0 {
        bhs.skip = (bhs.skip as u32).wrapping_sub(ble_min(len as u32, bhs.skip as u32)) as u16;
        return;
    } else if bhs.need == 0 {
        return;
    }
    take = ble_min(len as u32, (bhs.need as i32 - bhs.have as i32) as u32);
    ble_copy(
        (&raw mut bhs.rx as *mut u8).offset(bhs.have as isize),
        p,
        take,
    );
    bhs.have = (bhs.have as u32).wrapping_add(take) as u16;
    if bhs.have as u32 >= 4 && bhs.have as i32 == bhs.need as i32 {
        bhs.need = 0;
        l2cap_frame(&raw mut bhs.rx as *mut u8, bhs.have);
        bhs.have = 0;
    }
}

pub(super) unsafe fn ble_host_event() {
    ble_central_event();
    ble_att_event();
}

static mut bhs_key: LinkKey = LinkKey {
    valid: 0,
    rand: [0; 8],
    ltk: [0; 16],
    ediv: 0,
};

pub(super) unsafe fn ble_host_set_key(rand: *const u8, ediv: u16, ltk: *const u8) {
    ble_copy(&raw mut bhs_key.rand as *mut u8, rand, 8);
    ble_copy(&raw mut bhs_key.ltk as *mut u8, ltk, 16);
    bhs_key.ediv = ediv;
    bhs_key.valid = 1;
}

pub(super) unsafe fn ble_host_ltk(rand: *const u8, ediv: u16, ltk: *mut u8) -> i32 {
    if ble_smp_stk(rand, ediv, ltk) != 0 {
        return 1;
    }
    if bhs_key.valid == 0
        || ediv as i32 != bhs_key.ediv as i32
        || ble_eq(rand, &raw mut bhs_key.rand as *mut u8, 8) == 0
    {
        return 0;
    }
    ble_copy(ltk, &raw mut bhs_key.ltk as *mut u8, 16);
    return 1;
}

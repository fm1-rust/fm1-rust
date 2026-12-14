// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! FM-1 startup, link control, and MIDI callbacks across the platform boundary.

use super::att::ble_midi_ready;
use super::calibration::{
    fm1_rf_cal_on, fm1_rfc_scan_rc, fm1_rfc_scanned, fm1_rfc_trim_rc, fm1_rfc_trimmed,
};
use super::central::{
    BLE_CF_KEY, bcen, ble_central_cancel, ble_central_code, ble_central_connect, ble_central_fail,
    ble_peer,
};
use super::driver::{ble_hw_rand, ble_hw_wl82_attach, ble_hw_wl82_start};
use super::host::{ble_connected, ble_enable, ble_init};
use super::initiator::ble_ll_initiating;
use super::link::{BDC_LOCAL, BLE_ERR_LOCAL_HOST, ble_ll_encrypted, ll_close_by};
use super::prim::{ble_copy, ble_eq};
use super::registers::{FM1_IRQ_BLE_EVENT, FM1_IRQ_BLE_RX, fm1_ble_irqs_hold};
use super::rf::{ble_rf_trims, fm1_ble_rf_stat};
use super::scan::{ble_ll_scan, ble_ll_scan_take, ble_ll_scanning, bscan};
use super::security::{ble_central_passkey, ble_keys};
use crate::platform::{
    fm1_ble_cpu1_active, fm1_ble_link, fm1_ble_rx, fm1_ble_tx_peek, fm1_ble_tx_pop,
    restore_interrupts, save_interrupts,
};

pub(super) unsafe fn ble_app_midi_peek(pkt: *mut u32, time_ms: *mut u32) -> i32 {
    *pkt = fm1_ble_tx_peek(time_ms);
    return (*pkt != 0u32) as i32;
}

pub(super) unsafe fn ble_app_midi_pop() {
    fm1_ble_tx_pop();
}

pub(super) unsafe fn ble_app_midi_in(packet: u32, time_ms: u16, last_ms: u16) {
    fm1_ble_rx(packet, time_ms, last_ms);
}

pub(super) unsafe fn ble_app_state() {
    fm1_ble_link(
        ble_connected() as u32,
        ble_midi_ready() as u32,
        ble_ll_initiating() as u32,
    );
}

static mut remembered: ble_peer = ble_peer {
    addr: [0; 6],
    addr_rand: 0,
    bonded: 0,
    sec: 0,
    ltk: [0; 16],
    rand: [0; 8],
    ediv: 0,
};

pub(super) unsafe fn ble_app_bond(rand: *const u8, ediv: u16, ltk: *const u8) {}

pub(super) unsafe fn ble_app_peer_id(irk: *const u8, addr: *const u8, random: u8) {}

pub(super) unsafe fn ble_app_central_keys(keys: *const ble_keys) {
    remembered = bcen.peer;
    remembered.bonded = ((*keys).has as u32 & 1u32 != 0) as u8;
    remembered.sec = (if (*keys).has as u32 & 4u32 != 0 {
        1u32
    } else {
        0u32
    }) as u8;
    remembered.ediv = (*keys).ediv;
    ble_copy(
        &raw mut remembered.rand as *mut u8,
        &raw const (*keys).rand as *const u8,
        size_of::<[u8; 8]>() as u32,
    );
    ble_copy(
        &raw mut remembered.ltk as *mut u8,
        &raw const (*keys).ltk as *const u8,
        size_of::<[u8; 16]>() as u32,
    );
}

unsafe fn assigned(irq: u32) -> i32 {
    return (core::ptr::read_volatile(
        0x1eef100u32.wrapping_add(4u32.wrapping_mul(irq >> 3)) as *mut u32
    ) >> 4u32.wrapping_mul(irq & 7u32)
        & 1u32) as i32;
}

unsafe fn hold_radio(hold: i32) {
    let saved: u32 = save_interrupts();
    fm1_ble_irqs_hold(hold);
    restore_interrupts(saved);
}

pub(crate) unsafe fn fm1_ble_start(addr: *mut u8, central: u32) -> u32 {
    static mut trims: ble_rf_trims = ble_rf_trims {
        x106: [11, 11],
        x107: [1, 7, 4, 7, 11, 1, 7],
        x108: [0; 20],
        x187: [0; 68],
    };
    let saved: u32 = save_interrupts();
    let c1_con: u32 = core::ptr::read_volatile(0x1eee004usize as *mut u32);
    if fm1_ble_cpu1_active() != 0 || c1_con & 0xau32 == 8 {
        restore_interrupts(saved);
        return 1;
    }
    if assigned(FM1_IRQ_BLE_RX) != 0 || assigned(FM1_IRQ_BLE_EVENT) != 0 {
        restore_interrupts(saved);
        return 2;
    }
    ble_hw_wl82_attach();
    restore_interrupts(saved);
    fm1_rf_cal_on = 1;
    ble_hw_wl82_start(&raw const trims);
    if fm1_ble_rf_stat.ran == 0
        || fm1_ble_rf_stat.burst == 0
        || fm1_ble_rf_stat.bad_op != 0
        || fm1_ble_rf_stat.bbp_timeouts != 0
        || fm1_ble_rf_stat.spi_timeouts != 0
        || fm1_rfc_scanned == 0
        || fm1_rfc_trimmed == 0
        || fm1_rfc_scan_rc != 0
        || fm1_rfc_trim_rc != 0
    {
        return 3;
    }
    let mut i: u32 = 0;
    while i < 8 {
        ble_hw_rand(addr, 6);
        let ref mut fresh87 = *addr.offset(5);
        *fresh87 = (*fresh87 as i32 | 0xc0i32) as u8;
        static mut zero: [u8; 6] = [0, 0, 0, 0, 0, 0xc0];
        static mut ones: [u8; 6] = [255, 255, 255, 255, 255, 255];
        if ble_eq(addr as *const u8, &raw const zero as *const u8, 6) != 0
            || ble_eq(addr as *const u8, &raw const ones as *const u8, 6) != 0
        {
            i = i.wrapping_add(1);
        } else {
            ble_init(addr as *const u8, 1);
            if central != 0 {
                ble_ll_scan(1);
            }
            ble_enable(1);
            hold_radio(0);
            return 0;
        }
    }
    return 4;
}

pub(crate) unsafe fn fm1_ble_stop() {
    hold_radio(1);
    ble_enable(0);
    if ble_connected() != 0 {
        ll_close_by(BLE_ERR_LOCAL_HOST as u8, BDC_LOCAL as u8);
    }
}

pub(crate) unsafe fn fm1_ble_report(pdu: *mut u8) -> u32 {
    let mut rssi: u16 = 0;
    return ble_ll_scan_take(pdu, &raw mut rssi) as u32;
}

pub(crate) unsafe fn fm1_ble_connect(addr: *const u8, random: u32) -> u32 {
    let mut peer: ble_peer = ble_peer {
        addr: [0; 6],
        addr_rand: (random != 0) as u8,
        bonded: 0,
        sec: 0,
        ltk: [0; 16],
        rand: [0; 8],
        ediv: 0,
    };
    ble_copy(&raw mut peer.addr as *mut u8, addr, 6);
    hold_radio(1);
    if ble_central_fail() as i32 == BLE_CF_KEY as i32 {
        remembered.bonded = 0;
    }
    if remembered.bonded != 0
        && remembered.addr_rand as i32 == peer.addr_rand as i32
        && ble_eq(
            &raw mut remembered.addr as *mut u8,
            &raw mut peer.addr as *mut u8,
            6,
        ) != 0
    {
        peer = remembered;
    }
    let started: i32 = (ble_ll_scanning() != 0 && ble_central_connect(&raw mut peer) != 0) as i32;
    if started != 0 {
        core::ptr::write_volatile(
            &raw mut bscan.r,
            core::ptr::read_volatile(&raw const bscan.w),
        );
        ble_app_state();
    }
    hold_radio(0);
    return started as u32;
}

pub(crate) unsafe fn fm1_ble_cancel() {
    hold_radio(1);
    let initiating: i32 = ble_ll_initiating();
    ble_central_cancel();
    if initiating != 0 {
        ble_app_state();
    }
    hold_radio(0);
}

pub(crate) unsafe fn fm1_ble_failure() -> u32 {
    hold_radio(1);
    let failure: u32 = ble_central_fail() as u32 | (ble_central_code() as u32) << 8;
    hold_radio(0);
    return failure;
}

pub(crate) unsafe fn fm1_ble_encrypted() -> u32 {
    hold_radio(1);
    let encrypted: u32 = ble_ll_encrypted() as u32;
    hold_radio(0);
    return encrypted;
}

pub(crate) unsafe fn fm1_ble_passkey() -> u32 {
    hold_radio(1);
    let passkey: u32 = ble_central_passkey();
    hold_radio(0);
    return passkey;
}

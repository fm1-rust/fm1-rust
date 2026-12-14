// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Advertising reports and the queue shared by the scanner and foreground.

use super::baseband::ble_hw_scan;
use super::link::{LL_ADV, LL_OFF, LL_SCAN, bll, ll_adv_start};
use super::prim::ble_copy;
use super::radio::{ble_hw_adv_stop, ble_hw_scan_start, ble_hw_scan_stop};
use crate::platform::fm1_ble_compiler_barrier;

#[derive(Copy, Clone)]
#[repr(C)]
pub(super) struct ScanQueue {
    pub(super) pdu: [[u8; 39]; 16],
    pub(super) len: [u8; 16],
    pub(super) rssi: [u16; 16],
    pub(super) w: u32,
    pub(super) r: u32,
}

pub(super) static mut bscan: ScanQueue = ScanQueue {
    pdu: [[0; 39]; 16],
    len: [0; 16],
    rssi: [0; 16],
    w: 0,
    r: 0,
};

pub(super) unsafe fn ll_scan_start() {
    let mut s: ble_hw_scan = ble_hw_scan {
        interval: 0,
        window: 0,
        active: 0,
        own_rand: 0,
        own: core::ptr::null::<u8>(),
    };
    s.interval = 64;
    s.window = 60;
    s.active = 1;
    s.own = &raw mut bll.addr as *mut u8;
    s.own_rand = bll.addr_rand;
    bll.state = LL_SCAN as u8;
    ble_hw_scan_start(&raw mut s);
}

pub(super) unsafe fn ble_ll_scanning() -> i32 {
    return (bll.state as i32 == LL_SCAN as i32) as i32;
}

pub(super) unsafe fn ble_ll_hw_adv_report(pdu: *const u8, len: u8, rssi: u16, ch: u8) {
    let mut i: u32 = 0;
    let t: u32 = *pdu as u32 & 0xfu32;
    if bll.state as i32 != LL_SCAN as i32 || (len as u32) < 8 || len as u32 > 2u32.wrapping_add(37)
    {
        return;
    }
    if t != 0 && t != 0x4 {
        return;
    }
    if core::ptr::read_volatile(&raw const bscan.w)
        .wrapping_sub(core::ptr::read_volatile(&raw const bscan.r))
        >= 16
    {
        return;
    }

    i = core::ptr::read_volatile(&raw const bscan.w) & 16u32.wrapping_sub(1);
    ble_copy(
        &raw mut *(&raw mut bscan.pdu as *mut [u8; 39]).offset(i as isize) as *mut u8,
        pdu,
        len as u32,
    );
    bscan.len[i as usize] = len;
    bscan.rssi[i as usize] = rssi;
    fm1_ble_compiler_barrier();
    core::ptr::write_volatile(
        &raw mut bscan.w,
        core::ptr::read_volatile::<u32>(&raw const bscan.w).wrapping_add(1),
    );
}

pub(super) unsafe fn ble_ll_scan_take(pdu: *mut u8, rssi: *mut u16) -> u8 {
    let mut i: u32 = 0;
    let mut n: u8 = 0;
    if core::ptr::read_volatile(&raw const bscan.r) == core::ptr::read_volatile(&raw const bscan.w)
    {
        return 0;
    }
    fm1_ble_compiler_barrier();
    i = core::ptr::read_volatile(&raw const bscan.r) & 16u32.wrapping_sub(1);
    n = bscan.len[i as usize];
    ble_copy(
        pdu,
        &raw mut *(&raw mut bscan.pdu as *mut [u8; 39]).offset(i as isize) as *mut u8,
        n as u32,
    );
    *rssi = bscan.rssi[i as usize];
    fm1_ble_compiler_barrier();
    core::ptr::write_volatile(
        &raw mut bscan.r,
        core::ptr::read_volatile::<u32>(&raw const bscan.r).wrapping_add(1),
    );
    return n;
}

pub(super) unsafe fn ble_ll_scan(on: i32) {
    bll.scan_want = (if on != 0 { 1u32 } else { 0u32 }) as u8;
    if on != 0 && bll.enabled != 0 && bll.state as i32 == LL_ADV as i32 {
        ble_hw_adv_stop();
        ll_scan_start();
    } else if on != 0 && bll.enabled != 0 && bll.state as i32 == LL_OFF as i32 {
        ll_scan_start();
    } else if on == 0 && bll.state as i32 == LL_SCAN as i32 {
        ble_hw_scan_stop();
        bll.state = LL_OFF as u8;
        if bll.enabled != 0 {
            ll_adv_start();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stack::{host::ble_enable, radio::Peer};

    #[test]
    fn reports_preserve_order_and_signal_strength_across_counter_wrap() {
        let _peer = Peer::new();
        let mut packet = [0x40, 6, 0, 1, 2, 3, 4, 0xc0];
        let mut output = [0; 39];
        let mut strength = 0;
        // SAFETY: The peer serializes all queue access. The report has
        // eight readable bytes and output can hold the longest scan PDU.
        unsafe {
            ble_ll_scan(1);
            ble_enable(1);
            bscan.r = u32::MAX - 7;
            bscan.w = bscan.r;

            // The ring holds 16 entries. Drop the seventeenth report
            // without overwriting the oldest unread address or its RSSI.
            for i in 0..17u8 {
                packet[2] = i;
                ble_ll_hw_adv_report(packet.as_ptr(), 8, 200 + u16::from(i), 37);
            }
            for i in 0..16u8 {
                packet[2] = i;
                assert_eq!(ble_ll_scan_take(output.as_mut_ptr(), &mut strength), 8);
                assert_eq!(&output[..8], &packet);
                assert_eq!(strength, 200 + u16::from(i));
            }
            assert_eq!(ble_ll_scan_take(output.as_mut_ptr(), &mut strength), 0);
        }
    }
}

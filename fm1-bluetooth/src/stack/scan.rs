// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Advertising reports and the queue shared by the scanner and foreground.

use core::ptr::{read_volatile, write_volatile};

use super::baseband::ble_hw_scan;
use super::link::{LL_ADV, LL_OFF, LL_SCAN, bll, ll_adv_start};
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
    let scan = ble_hw_scan {
        interval: 64,
        window: 60,
        active: 1,
        own_rand: bll.addr_rand,
        own: (&raw const bll.addr).cast(),
    };
    bll.state = LL_SCAN as u8;
    ble_hw_scan_start(&scan);
}

pub(super) unsafe fn ble_ll_scanning() -> i32 {
    i32::from(u32::from(bll.state) == LL_SCAN)
}

pub(super) unsafe fn ble_ll_hw_adv_report(packet: &[u8], rssi: u16) {
    // Both ADV_IND and SCAN_RSP carry a two-byte header, a six-byte
    // advertiser address, and up to 31 bytes of data.
    if u32::from(bll.state) != LL_SCAN
        || !(8..=39).contains(&packet.len())
        || !matches!(packet[0] & 0x0f, 0 | 4)
    {
        return;
    }
    let w = read_volatile(&raw const bscan.w);
    let r = read_volatile(&raw const bscan.r);
    if w.wrapping_sub(r) >= 16 {
        return;
    }

    // Only the radio interrupt writes this slot. Publish it to the
    // foreground after the packet and its metadata are complete.
    let i = (w & 15) as usize;
    let slot = &mut *(&raw mut bscan.pdu[i]);
    slot[..packet.len()].copy_from_slice(packet);
    bscan.len[i] = packet.len() as u8;
    bscan.rssi[i] = rssi;
    fm1_ble_compiler_barrier();
    write_volatile(&raw mut bscan.w, w.wrapping_add(1));
}

pub(super) unsafe fn ble_ll_scan_take(pdu: &mut [u8; 39]) -> Option<(usize, u16)> {
    let r = read_volatile(&raw const bscan.r);
    let w = read_volatile(&raw const bscan.w);
    if r == w {
        return None;
    }

    // Borrow only the oldest unread slot. The interrupt can fill other
    // slots while we copy, but cannot reuse this one until we advance r.
    fm1_ble_compiler_barrier();
    let i = (r & 15) as usize;
    let len = usize::from(bscan.len[i]);
    let slot = &*(&raw const bscan.pdu[i]);
    pdu[..len].copy_from_slice(&slot[..len]);
    let rssi = bscan.rssi[i];
    fm1_ble_compiler_barrier();
    write_volatile(&raw mut bscan.r, r.wrapping_add(1));
    Some((len, rssi))
}

pub(super) unsafe fn ble_ll_scan(on: i32) {
    bll.scan_want = u8::from(on != 0);
    let state = u32::from(bll.state);
    if on != 0 && bll.enabled != 0 && matches!(state, LL_ADV | LL_OFF) {
        if state == LL_ADV {
            ble_hw_adv_stop();
        }
        ll_scan_start();
    } else if on == 0 && state == LL_SCAN {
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
        // SAFETY: The peer serializes all queue access.
        unsafe {
            ble_ll_scan(1);
            ble_enable(1);
            bscan.r = u32::MAX - 7;
            bscan.w = bscan.r;

            // The ring holds 16 entries. Drop the seventeenth report
            // without overwriting the oldest unread address or its RSSI.
            for i in 0..17u8 {
                packet[2] = i;
                ble_ll_hw_adv_report(&packet, 200 + u16::from(i));
            }
            for i in 0..16u8 {
                packet[2] = i;
                assert_eq!(ble_ll_scan_take(&mut output), Some((8, 200 + u16::from(i))));
                assert_eq!(&output[..8], &packet);
            }
            assert_eq!(ble_ll_scan_take(&mut output), None);
        }
    }

    #[test]
    fn only_queue_legacy_advertisements_and_scan_responses_that_fit() {
        let _peer = Peer::new();
        let mut packet = [0x55; 39];
        packet[..2].copy_from_slice(&[0x44, 37]);
        let mut output = [0; 39];
        // SAFETY: The peer serializes all queue access.
        unsafe {
            ble_ll_scan(1);
            ble_enable(1);
            ble_ll_hw_adv_report(&[], 1);
            ble_ll_hw_adv_report(&packet[..7], 2);
            ble_ll_hw_adv_report(&[0; 40], 3);
            ble_ll_hw_adv_report(&[1; 8], 4);
            assert_eq!(ble_ll_scan_take(&mut output), None);
            ble_ll_hw_adv_report(&packet, 5);
            assert_eq!(ble_ll_scan_take(&mut output), Some((39, 5)));
            assert_eq!(output, packet);
        }
    }
}

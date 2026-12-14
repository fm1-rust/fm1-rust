// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! WL82 shared memory, DMA buffers, and radio configuration records.

#[derive(Copy, Clone)]
#[repr(C)]
pub(super) struct ble_hw_conn {
    pub(super) aa: u32,
    pub(super) crc_init: u32,
    pub(super) win_size: u8,
    pub(super) win_offset: u16,
    pub(super) interval: u16,
    pub(super) latency: u16,
    pub(super) timeout: u16,
    pub(super) chm: [u8; 5],
    pub(super) hop: u8,
    pub(super) sca: u8,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub(super) struct ble_hw_adv {
    pub(super) adv: *const u8,
    pub(super) adv_len: u8,
    pub(super) scan_rsp: *const u8,
    pub(super) scan_rsp_len: u8,
    pub(super) interval: u16,
    pub(super) channels: u8,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub(super) struct ble_hw_conn_upd {
    pub(super) win_size: u8,
    pub(super) win_offset: u16,
    pub(super) interval: u16,
    pub(super) latency: u16,
    pub(super) timeout: u16,
    pub(super) instant: u16,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub(super) struct ble_cb {
    pub(super) anchor: u16,
    pub(super) bitoff: u16,
    pub(super) advidx: u16,
    pub(super) format: u16,
    pub(super) optcntl: u16,
    pub(super) bdaddr: [u16; 2],
    pub(super) txtog: u16,
    pub(super) rxtog: u16,
    pub(super) txptr: [u16; 2],
    pub(super) txahdr: [u16; 2],
    pub(super) txdhdr: [u16; 2],
    pub(super) rxptr: [u16; 2],
    pub(super) wincntl: [u16; 2],
    pub(super) rxahdr: [u16; 2],
    pub(super) rxdhdr: [u16; 2],
    pub(super) chmap: [u16; 3],
    pub(super) lastchmap: u16,
    pub(super) rxmaxbuf: u16,
    pub(super) rxstat: [u16; 2],
    pub(super) filtercntl: u16,
    pub(super) whitelist: [u16; 3],
    pub(super) crcword: [u16; 2],
    pub(super) widen: [u16; 2],
    pub(super) targetadr: [u16; 3],
    pub(super) localadr: [u16; 3],
    pub(super) evtcount: u16,
    pub(super) rxbit: u16,
    pub(super) ifscnt: u16,
    pub(super) rfpriostat: u16,
    pub(super) rfpriocntl: u16,
    pub(super) intframe: u16,
    pub(super) txbufcntl: [u8; 2],
    pub(super) rxbufcntl: [u8; 2],
    pub(super) frq_idx0: [u8; 40],
    pub(super) frq_idx1: [u8; 40],
    pub(super) frq_tbl0: [u8; 40],
    pub(super) frq_tbl1: [u8; 40],
    pub(super) ext: [u16; 5],
    pub(super) wincntl2: u16,
    pub(super) ext2: [u16; 3],
    pub(super) unused: [u16; 3],
    pub(super) tx_pwer: u32,
    pub(super) rx_gain0: u32,
    pub(super) tx_set: u32,
    pub(super) rx_set: u32,
    pub(super) pll_comp: u32,
    pub(super) mdm_set: u32,
    pub(super) rssi: [u16; 4],
    pub(super) anl_out: u32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub(super) struct ble_bb {
    pub(super) inst: [u16; 8],
    pub(super) sw: [u8; 48],
    pub(super) cb: ble_cb,
    pub(super) rx: [RxBuffer; 2],
    pub(super) tx: [TxBuffer; 2],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub(super) struct TxBuffer {
    pub(super) buf: [u8; 276],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub(super) struct RxBuffer {
    pub(super) buf: [u8; 284],
}

#[derive(Copy, Clone)]
#[repr(C, align(32))]
pub(super) struct ble_bb_storage(pub(super) ble_bb_storage_Inner);

#[derive(Copy, Clone)]
#[repr(C)]
pub(super) struct ble_bb_storage_Inner {
    pub(super) block: ble_bb,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub(super) struct ble_hw_scan {
    pub(super) interval: u16,
    pub(super) window: u16,
    pub(super) active: u8,
    pub(super) own_rand: u8,
    pub(super) own: *const u8,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub(super) struct ble_hw_init {
    pub(super) interval: u16,
    pub(super) window: u16,
    pub(super) cind: *const u8,
    pub(super) conn: ble_hw_conn,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub(super) struct ble_hw_stats {
    pub(super) events: u32,
    pub(super) rx: u32,
    pub(super) rx_repeat: u32,
    pub(super) rx_error: u32,
    pub(super) tx: u32,
    pub(super) acked: u32,
    pub(super) connects: u32,
    pub(super) late_instant: u32,
    pub(super) isr_max_ticks: u32,
}

#[derive(Copy, Clone)]
#[repr(C, align(32))]
pub(super) struct ble_pll_storage(pub(super) ble_pll_storage_Inner);

#[derive(Copy, Clone)]
#[repr(C)]
pub(super) struct ble_pll_storage_Inner {
    pub(super) words: [u32; 243],
}

// C2Rust ignores _Static_assert. Keep the device-visible layout checked in
// every build, including the actual firmware target.
const _: () = {
    use core::mem::{align_of, offset_of, size_of};
    assert!(size_of::<ble_cb>() == 324);
    assert!(offset_of!(ble_cb, evtcount) == 0x58);
    assert!(offset_of!(ble_cb, txbufcntl) == 0x64);
    assert!(offset_of!(ble_cb, wincntl2) == 0x112);
    assert!(offset_of!(ble_cb, tx_pwer) == 0x120);
    assert!(offset_of!(ble_bb, cb) == 0x40);
    assert!(size_of::<ble_bb>() == 0x5e4);
    assert!(align_of::<ble_bb_storage>() == 32);
    assert!(align_of::<ble_pll_storage>() == 32);
};

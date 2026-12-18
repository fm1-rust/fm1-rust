// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! WL82 baseband driver, connection events, and radio interrupt handlers.

#![allow(unsafe_op_in_unsafe_fn)]

use super::adapter::{Device, Radio, dispatch};
use super::baseband::{
    RxBuffer, TxBuffer, ble_bb, ble_bb_storage, ble_bb_storage_Inner, ble_cb, ble_hw_adv,
    ble_hw_stats,
};
use crate::bluetooth::{Connection as ble_hw_conn, ConnectionUpdate as ble_hw_conn_upd, Handler};

use super::registers::{
    CYCLES_PER_US, elapsed_us, fm1_ble_col_rd, fm1_ble_col_wr, fm1_ble_event_ack,
    fm1_ble_event_tail, fm1_ble_irq_attach, fm1_ble_irqs_hold, fm1_ble_link_irqs_on,
    fm1_ble_link_stop, fm1_ble_rng32, fm1_ble_rx_ack, fm1_ble_rx_pending, rfs_le_ble, rfs_rf_up,
};
use super::rf::{
    FM1_BLE_STEP_ADV_PROG, FM1_BLE_STEP_ADV_STARTED, FM1_BLE_STEP_BB_INIT, FM1_BLE_STEP_LINK_OPEN,
    FM1_BLE_STEP_LINK_STOP, FM1_BLE_STEP_RF_INIT, ble_rf_trims, fm1_ble_bc, fm1_ble_step,
};
use super::{fm1_ble_compiler_barrier, sync_peripherals};
use crate::time::cycles;

const UPD_CONN: u32 = 1;
const UPD_CHM: u32 = 2;

#[derive(Copy, Clone)]
#[repr(C)]
struct RadioClock {
    base: u32,
    us: u32,
    isr_t0: u32,
    conn_t0: u32,
    first_rx: u8,
    c3_seen: u8,
}
const HW_CONN: u32 = 2;

#[derive(Copy, Clone)]
#[repr(C)]
struct DriverState {
    state: u8,
    // Both IRQs are non-nesting. Latch any radio restart until IRQ exit so
    // a handler cannot revive a stale DMA slot by cycling back to this mode.
    reconfigured: bool,
    rx_next: u8,
    rx_sn: u8,
    rx_seen: u8,
    rx_any: u8,
    win_wide: u8,
    upd: u8,
    sca: u8,
    interval: u16,
    last_evt: u16,
    wide_from: u16,
    upd_instant: u16,
    chm_instant: u16,
    widening: u16,
    u: ble_hw_conn_upd,
    chm: [u8; 5],
    adv: ble_hw_adv,
    t_conn: u8,
    tx_rec: [u8; 2],
    tx_md: [u8; 2],
    tx_at: [u16; 2],
    t_us: u32,
    scan_ch: u8,
    scan_active: u8,
    bo_count: u8,
    bo_sent: u8,
    bo_succ: u8,
    bo_fail: u8,
    bo_upper: u16,
    scan_evts: u32,
    master: u8,
    init_hit: u8,
    init_own_rand: u8,
    init_peer_rand: u8,
    init_own: [u8; 6],
    init_peer: [u8; 6],
    init_t_hit: u32,
    init_t0: u32,
    ic: ble_hw_conn,
}
const HW_ADV: u32 = 1;
const BDS_OPEN: u32 = 4;
const HW_OFF: u32 = 0;
const BDS_INIT: u32 = 2;
const BDS_SCAN: u32 = 1;
const BDS_ADV: u32 = 0;
const BDS_CONN: u32 = 3;
const HW_SCAN: u32 = 3;
const HW_INIT: u32 = 4;
const BDF_TOG_CUR: u32 = 4;
const BDF_TOG_PREV: u32 = 3;
const BDF_CNTL_OTHER: u32 = 2;
const BDF_CNTL: u32 = 1;
const BDF_NONE: u32 = 0;
const BDS_COUNT: u32 = 5;

#[derive(Copy, Clone)]
#[repr(C)]
struct hw_adv_pdu {
    pdu: *mut u8,
    type_0: u8,
    len: u8,
    layout: u8,
}

#[cfg_attr(fm1, unsafe(link_section = ".fm1_stage"))]
static mut bb_storage: ble_bb_storage = ble_bb_storage(ble_bb_storage_Inner {
    block: ble_bb {
        inst: [0; 8],
        sw: [0; 48],
        cb: ble_cb {
            anchor: 0,
            bitoff: 0,
            advidx: 0,
            format: 0,
            optcntl: 0,
            bdaddr: [0; 2],
            txtog: 0,
            rxtog: 0,
            txptr: [0; 2],
            txahdr: [0; 2],
            txdhdr: [0; 2],
            rxptr: [0; 2],
            wincntl: [0; 2],
            rxahdr: [0; 2],
            rxdhdr: [0; 2],
            chmap: [0; 3],
            lastchmap: 0,
            rxmaxbuf: 0,
            rxstat: [0; 2],
            filtercntl: 0,
            whitelist: [0; 3],
            crcword: [0; 2],
            widen: [0; 2],
            targetadr: [0; 3],
            localadr: [0; 3],
            evtcount: 0,
            rxbit: 0,
            ifscnt: 0,
            rfpriostat: 0,
            rfpriocntl: 0,
            intframe: 0,
            txbufcntl: [0; 2],
            rxbufcntl: [0; 2],
            frq_idx0: [0; 40],
            frq_idx1: [0; 40],
            frq_tbl0: [0; 40],
            frq_tbl1: [0; 40],
            ext: [0; 5],
            wincntl2: 0,
            ext2: [0; 3],
            unused: [0; 3],
            tx_pwer: 0,
            rx_gain0: 0,
            tx_set: 0,
            rx_set: 0,
            pll_comp: 0,
            mdm_set: 0,
            rssi: [0; 4],
            anl_out: 0,
        },
        rx: [RxBuffer { buf: [0; 284] }; 2],
        tx: [TxBuffer { buf: [0; 276] }; 2],
    },
});

static mut drv: DriverState = DriverState {
    state: 0,
    reconfigured: false,
    rx_next: 0,
    rx_sn: 0,
    rx_seen: 0,
    rx_any: 0,
    win_wide: 0,
    upd: 0,
    sca: 0,
    interval: 0,
    last_evt: 0,
    wide_from: 0,
    upd_instant: 0,
    chm_instant: 0,
    widening: 0,
    u: ble_hw_conn_upd {
        win_size: 0,
        win_offset: 0,
        interval: 0,
        latency: 0,
        timeout: 0,
        instant: 0,
    },
    chm: [0; 5],
    adv: ble_hw_adv {
        adv: [0; 39],
        adv_len: 0,
        scan_rsp: [0; 39],
        scan_rsp_len: 0,
        interval: 0,
        channels: 0,
    },
    t_conn: 0,
    tx_rec: [0; 2],
    tx_md: [0; 2],
    tx_at: [0; 2],
    t_us: 0,
    scan_ch: 0,
    scan_active: 0,
    bo_count: 0,
    bo_sent: 0,
    bo_succ: 0,
    bo_fail: 0,
    bo_upper: 0,
    scan_evts: 0,
    master: 0,
    init_hit: 0,
    init_own_rand: 0,
    init_peer_rand: 0,
    init_own: [0; 6],
    init_peer: [0; 6],
    init_t_hit: 0,
    init_t0: 0,
    ic: ble_hw_conn {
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

static mut ble_hw_stat: ble_hw_stats = ble_hw_stats {
    events: 0,
    rx: 0,
    rx_repeat: 0,
    rx_error: 0,
    tx: 0,
    acked: 0,
    connects: 0,
    late_instant: 0,
    isr_max_ticks: 0,
};

static mut hwd: RadioClock = RadioClock {
    base: 0,
    us: 0,
    isr_t0: 0,
    conn_t0: 0,
    first_rx: 0,
    c3_seen: 0,
};

// Advance by whole microseconds only. Moving the base all the way to
// 'now' would discard up to 23 crystal cycles at each radio event.
fn advance_clock(base: u32, us: u32, now: u32) -> (u32, u32) {
    let delta = now.wrapping_sub(base) / CYCLES_PER_US;
    (
        base.wrapping_add(delta.wrapping_mul(CYCLES_PER_US)),
        us.wrapping_add(delta),
    )
}

unsafe fn ble_hw_diag_now() -> u32 {
    (hwd.base, hwd.us) = advance_clock(hwd.base, hwd.us, cycles());
    hwd.us
}

unsafe fn hw_stop(radio: &mut Radio, path: u8, max_us: u32) {
    let mut us: u32 = 0;
    core::ptr::write_volatile(
        &raw mut fm1_ble_bc.stop,
        0x5d000000u32 | (path as u32) << 16,
    );
    us = fm1_ble_link_stop(radio, 0, max_us);
    core::ptr::write_volatile(
        &raw mut fm1_ble_bc.stop,
        0x5e000000u32 | (path as u32) << 16 | (if us > 0xffff { 0xffffu32 } else { us }),
    );
}

unsafe fn hw_copy(mut d: *mut u8, mut s: *const u8, mut n: u32) {
    loop {
        let fresh18 = n;
        n = n.wrapping_sub(1);
        if !(fresh18 != 0) {
            break;
        }
        let fresh19 = s;
        s = s.offset(1);
        let fresh20 = d;
        d = d.offset(1);
        *fresh20 = *fresh19;
    }
}

pub(super) unsafe fn ble_hw_time_us() -> u32 {
    let t: u32 = ble_hw_diag_now();
    drv.t_us = t;
    drv.t_conn = (drv.state as i32 == HW_CONN as i32) as u8;
    return t;
}

pub(super) fn ble_hw_rand(radio: &Radio, out: &mut [u8]) {
    for chunk in out.chunks_mut(4) {
        let word = fm1_ble_rng32(radio).to_le_bytes();
        chunk.copy_from_slice(&word[..chunk.len()]);
    }
}

unsafe fn cb_rfprio(p: u16) {
    core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.rfpriostat, p);
    core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.rfpriocntl, p);
}

fn hw_freq(i: u32) -> u8 {
    if i == 37 {
        return 0;
    }
    if i == 38 {
        return 24;
    }
    if i == 39 {
        return 78;
    }
    return (if i <= 10 {
        2u32.wrapping_mul(i.wrapping_add(1))
    } else {
        2u32.wrapping_mul(i.wrapping_add(1)).wrapping_add(2)
    }) as u8;
}

unsafe fn cb_channels(chm: *const u8) {
    let mut i: u32 = 0;
    let mut used: u32 = 0;
    i = 0;
    while i < 40 {
        core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.frq_idx0[i as usize], i as u8);
        core::ptr::write_volatile(
            &raw mut bb_storage.0.block.cb.frq_tbl0[i as usize],
            hw_freq(i),
        );
        i = i.wrapping_add(1);
    }
    i = 0;
    while i < 37 {
        if (*chm.offset((i >> 3) as isize) as i32 >> (i & 7u32)) as u32 & 1u32 != 0 {
            core::ptr::write_volatile(
                &raw mut bb_storage.0.block.cb.frq_idx1[used as usize],
                i as u8,
            );
            core::ptr::write_volatile(
                &raw mut bb_storage.0.block.cb.frq_tbl1[used as usize],
                hw_freq(i),
            );
            used = used.wrapping_add(1);
        }
        i = i.wrapping_add(1);
    }
    i = used;
    while i < 40 {
        core::ptr::write_volatile(
            &raw mut bb_storage.0.block.cb.frq_idx1[i as usize],
            (if i >= 37 { i } else { 0u32 }) as u8,
        );
        core::ptr::write_volatile(
            &raw mut bb_storage.0.block.cb.frq_tbl1[i as usize],
            (if i >= 37 { hw_freq(i) as u32 } else { 0u32 }) as u8,
        );
        i = i.wrapping_add(1);
    }
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.chmap[0],
        (*chm as i32 | (*chm.offset(1) as i32) << 8) as u16,
    );
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.chmap[1],
        (*chm.offset(2) as i32 | (*chm.offset(3) as i32) << 8) as u16,
    );
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.chmap[2],
        (*chm.offset(4) as u32 & 0x1fu32 | used << 5) as u16,
    );
}

fn hw_widening(interval: u16, sca: u8) -> u32 {
    const PPM: [u16; 8] = [500, 250, 150, 100, 75, 50, 30, 20];
    let w: u32 = 2u32.wrapping_add(
        2u32.wrapping_mul(
            (interval as u32)
                .wrapping_mul(1250)
                .wrapping_mul((PPM[(sca as u32 & 7u32) as usize] as u32).wrapping_add(200))
                .wrapping_add(999999)
                .wrapping_div(1000000),
        ),
    );
    return if w < 16 { 16u32 } else { w };
}

unsafe fn cb_widen(us: u32) {
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.widen[0],
        us.wrapping_div(625) as u16,
    );
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.widen[1],
        (0x5000u32 | us.wrapping_rem(625)) as u16,
    );
}

unsafe fn cb_window(us: u32) {
    core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.wincntl[0], us as u16);
    core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.wincntl[1], (us >> 16) as u16);
}

unsafe fn hw_link_open(radio: &mut Radio) {
    const ALL: [u8; 5] = [0xff, 0xff, 0xff, 0xff, 0x1f];
    let mut c: u32 = 0;
    let p: *mut u8 = &raw mut bb_storage.0.block.sw as *mut u8;
    fm1_ble_step(FM1_BLE_STEP_LINK_STOP);
    hw_stop(radio, BDS_OPEN as u8, 200);
    fm1_ble_step(FM1_BLE_STEP_LINK_OPEN);
    c = 0;
    while c <= 16 {
        fm1_ble_col_wr(radio, 0, c, 0);
        c = c.wrapping_add(1);
    }
    fm1_ble_col_wr(radio, 0, 14, 0);
    c = 0;
    while c < size_of::<[u8; 48]>() as u32 {
        *p.offset(c as isize) = 0;
        c = c.wrapping_add(1);
    }
    let q: *mut u8 = &raw mut bb_storage.0.block.cb as *mut u8;
    c = 0;
    while c < size_of::<ble_cb>() as u32 {
        core::ptr::write_volatile(q.offset(c as isize), 0u8);
        c = c.wrapping_add(1);
    }
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.inst[0],
        (0x8000u32
            | (&raw mut bb_storage.0.block.cb as usize)
                .wrapping_sub(&raw mut bb_storage.0.block as usize) as u16 as u32) as u16,
    );
    core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.anchor, 0u16);
    core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.bitoff, 0u16);
    core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.advidx, 0xd388u16);
    core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.widen[0], 0u16);
    core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.widen[1], 0x51e7u16);
    core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.bdaddr[0], 0xbed6u16);
    core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.bdaddr[1], 0x8e89u16);
    core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.crcword[0], 0x5555u16);
    core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.crcword[1], 0x55u16);
    core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.optcntl, 0x28u16);
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.optcntl,
        (core::ptr::read_volatile::<u16>(&raw const bb_storage.0.block.cb.optcntl) as u32
            | 0x200u32) as u16,
    );
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.txptr[0],
        ((&raw mut (*(&raw mut bb_storage.0.block.tx as *mut TxBuffer)).buf as *mut u8).offset(20)
            as usize)
            .wrapping_sub(&raw mut bb_storage.0.block as usize) as u16,
    );
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.txptr[1],
        ((&raw mut (*(&raw mut bb_storage.0.block.tx as *mut TxBuffer).offset(1)).buf as *mut u8)
            .offset(20) as usize)
            .wrapping_sub(&raw mut bb_storage.0.block as usize) as u16,
    );
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.intframe,
        (core::ptr::read_volatile::<u16>(&raw const bb_storage.0.block.cb.intframe) as u32 | 2u32)
            as u16,
    );
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.intframe,
        (core::ptr::read_volatile::<u16>(&raw const bb_storage.0.block.cb.intframe) as u32 | 4u32)
            as u16,
    );
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.rxbufcntl[0],
        (core::ptr::read_volatile::<u8>(&raw const bb_storage.0.block.cb.rxbufcntl[0]) as i32
            & !1u32 as u8 as i32) as u8,
    );
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.rxbufcntl[1],
        (core::ptr::read_volatile::<u8>(&raw const bb_storage.0.block.cb.rxbufcntl[1]) as i32
            & !1u32 as u8 as i32) as u8,
    );
    core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.tx_pwer, 0x16u32);
    core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.tx_set, 0x16u32);
    core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.pll_comp, 0u32);
    core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.rfpriocntl, 0x101u16);
    core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.rfpriostat, 1u16);
    core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.txtog, 0u16);
    core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.rxtog, 0u16);
    core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.txahdr[1], 0u16);
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.txahdr[0],
        core::ptr::read_volatile::<u16>(&raw const bb_storage.0.block.cb.txahdr[1]),
    );
    core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.txdhdr[1], 1u16);
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.txdhdr[0],
        core::ptr::read_volatile::<u16>(&raw const bb_storage.0.block.cb.txdhdr[1]),
    );
    core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.rxmaxbuf, 255u16);
    core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.ifscnt, 0x8295u16);
    core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.filtercntl, 0u16);
    cb_channels(ALL.as_ptr());
}

unsafe fn hw_rx_wipe(b: u32) {
    let p: *mut u8 = (&raw mut (*(&raw mut bb_storage.0.block.rx as *mut RxBuffer)
        .offset(b as isize))
    .buf as *mut u8)
        .offset(20u32.wrapping_sub(2) as isize);
    let mut i: u32 = 0;
    i = 0;
    while i < 40 {
        *p.offset(i as isize) = 0;
        i = i.wrapping_add(1);
    }
    core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.rxahdr[b as usize], 0u16);
    core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.rxdhdr[b as usize], 0u16);
    core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.rxstat[b as usize], 0u16);
}

unsafe fn hw_adv_buffer(b: u32, pdu: *const u8, len: u8) {
    let n: u8 = (len as u32).wrapping_sub(2) as u8;
    hw_copy(
        (&raw mut (*(&raw mut bb_storage.0.block.tx as *mut TxBuffer).offset(b as isize)).buf
            as *mut u8)
            .offset(20),
        pdu.offset(2),
        n as u32,
    );
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.txahdr[b as usize],
        (*pdu as u32 & 0xfu32 | ((*pdu as i32 >> 6) as u32 & 3u32) << 4) as u16,
    );
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.txdhdr[b as usize],
        ((n as i32) << 8) as u16,
    );
}

unsafe fn hw_adv_program(radio: &mut Radio) {
    let a: *const ble_hw_adv = &raw mut drv.adv;
    let adva: *const u8 = (&raw const (*a).adv).cast::<u8>().add(2);
    hw_link_open(radio);
    fm1_ble_step(FM1_BLE_STEP_ADV_PROG);
    cb_rfprio(26);
    core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.crcword[0], 0x5555u16);
    core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.crcword[1], 0x55u16);
    cb_window(50);
    core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.wincntl2, 50u16);
    fm1_ble_col_wr(radio, 0, 1, (*a).interval as u32);
    fm1_ble_col_wr(radio, 0, 15, 0x8000u32 | (*a).interval as u32 >> 16);
    core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.filtercntl, 0u16);
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.advidx,
        (3u32 << 14 | 1250u32) as u16,
    );
    fm1_ble_col_wr(radio, 0, 8, 0xc000);
    fm1_ble_col_wr(radio, 0, 6, 0x41a5);
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.rxptr[0],
        ((&raw mut (*(&raw mut bb_storage.0.block.rx as *mut RxBuffer)).buf as *mut u8).offset(20)
            as usize)
            .wrapping_sub(&raw mut bb_storage.0.block as usize) as u16,
    );
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.rxptr[1],
        ((&raw mut (*(&raw mut bb_storage.0.block.rx as *mut RxBuffer).offset(1)).buf as *mut u8)
            .offset(20) as usize)
            .wrapping_sub(&raw mut bb_storage.0.block as usize) as u16,
    );
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.rxbufcntl[0],
        (core::ptr::read_volatile::<u8>(&raw const bb_storage.0.block.cb.rxbufcntl[0]) as i32
            & !1u32 as u8 as i32) as u8,
    );
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.rxbufcntl[1],
        (core::ptr::read_volatile::<u8>(&raw const bb_storage.0.block.cb.rxbufcntl[1]) as i32
            & !1u32 as u8 as i32) as u8,
    );
    hw_rx_wipe(0);
    hw_rx_wipe(1);
    drv.rx_next = 0;
    hw_adv_buffer(0, (&raw const (*a).adv).cast(), (*a).adv_len);
    hw_adv_buffer(1, (&raw const (*a).scan_rsp).cast(), (*a).scan_rsp_len);
    core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.txtog, 0u16);
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.optcntl,
        (core::ptr::read_volatile::<u16>(&raw const bb_storage.0.block.cb.optcntl) as i32
            & !0x10u32 as u16 as i32) as u16,
    );
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.localadr[0],
        (*adva as i32 | (*adva.offset(1) as i32) << 8) as u16,
    );
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.localadr[1],
        (*adva.offset(2) as i32 | (*adva.offset(3) as i32) << 8) as u16,
    );
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.localadr[2],
        (*adva.offset(4) as i32 | (*adva.offset(5) as i32) << 8) as u16,
    );
    core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.format, 0xcu16);
    sync_peripherals();
    fm1_ble_col_wr(radio, 0, 2, 0x2000);
    fm1_ble_link_irqs_on(radio, 0);
    fm1_ble_col_wr(radio, 0, 7, 0);
    fm1_ble_col_wr(radio, 0, 0, 0);
    fm1_ble_col_wr(radio, 0, 14, 0);
    fm1_ble_col_wr(radio, 0, 0, 0);
    fm1_ble_col_wr(radio, 0, 14, 0x8000);
    drv.state = HW_ADV as u8;
    drv.reconfigured = true;
    fm1_ble_step(FM1_BLE_STEP_ADV_STARTED);
}

pub(super) unsafe fn ble_hw_adv_start(radio: &mut Radio, a: &ble_hw_adv) {
    drv.adv = *a;
    hw_adv_program(radio);
}

pub(super) unsafe fn ble_hw_adv_stop(radio: &mut Radio) {
    hw_stop(
        radio,
        (if drv.state as i32 == HW_CONN as i32 {
            BDS_CONN as i32
        } else {
            BDS_ADV as i32
        }) as u8,
        if drv.state as i32 == HW_CONN as i32 {
            3000u32
        } else {
            60u32.wrapping_mul(625).wrapping_add(2500)
        },
    );
    drv.state = HW_OFF as u8;
    drv.reconfigured = true;
}

unsafe fn hw_scan_backoff_reset() {
    drv.bo_upper = 1;
    drv.bo_count = 1;
    drv.bo_fail = 0;
    drv.bo_succ = drv.bo_fail;
    drv.bo_sent = drv.bo_succ;
}

pub(super) unsafe fn ble_hw_scan_start(
    radio: &mut Radio,
    interval: u16,
    window: u16,
    active: u8,
    own_rand: u8,
    own: &[u8; 6],
) {
    let mut iv: u32 = interval as u32;
    let mut win: u32 = window as u32;
    let mut b: u32 = 0;
    let mut i: u32 = 0;
    hw_link_open(radio);
    cb_rfprio(17);
    fm1_ble_col_wr(radio, 0, 8, 0);
    if win.wrapping_add(4) > iv {
        if iv > 4 {
            win = iv.wrapping_sub(4);
        } else {
            iv = 5;
            win = 1;
        }
    }
    cb_window(win.wrapping_mul(625));
    core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.wincntl2, 50u16);
    fm1_ble_col_wr(radio, 0, 1, iv & 0xffffu32);
    fm1_ble_col_wr(radio, 0, 15, iv >> 16);
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.filtercntl,
        (core::ptr::read_volatile::<u16>(&raw const bb_storage.0.block.cb.filtercntl) as i32
            & !8u32 as u16 as i32) as u16,
    );
    drv.scan_active = (if active != 0 { 1u32 } else { 0u32 }) as u8;
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.format,
        (if drv.scan_active != 0 { 0u32 } else { 0x100u32 }) as u16,
    );
    fm1_ble_col_wr(radio, 0, 6, 0x2100u32 | 37u32);
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.rxptr[0],
        ((&raw mut (*(&raw mut bb_storage.0.block.rx as *mut RxBuffer)).buf as *mut u8).offset(20)
            as usize)
            .wrapping_sub(&raw mut bb_storage.0.block as usize) as u16,
    );
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.rxptr[1],
        ((&raw mut (*(&raw mut bb_storage.0.block.rx as *mut RxBuffer).offset(1)).buf as *mut u8)
            .offset(20) as usize)
            .wrapping_sub(&raw mut bb_storage.0.block as usize) as u16,
    );
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.rxbufcntl[0],
        (core::ptr::read_volatile::<u8>(&raw const bb_storage.0.block.cb.rxbufcntl[0]) as i32
            & !1u32 as u8 as i32) as u8,
    );
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.rxbufcntl[1],
        (core::ptr::read_volatile::<u8>(&raw const bb_storage.0.block.cb.rxbufcntl[1]) as i32
            & !1u32 as u8 as i32) as u8,
    );
    hw_rx_wipe(0);
    hw_rx_wipe(1);
    b = 0;
    while b < 2 {
        let p: *mut u8 = (&raw mut (*(&raw mut bb_storage.0.block.tx as *mut TxBuffer)
            .offset(b as isize))
        .buf as *mut u8)
            .offset(20);
        i = 0;
        while i < 6 {
            *p.offset(i as isize) = own[i as usize];
            *p.offset(6u32.wrapping_add(i) as isize) = 0;
            i = i.wrapping_add(1);
        }
        core::ptr::write_volatile(
            &raw mut bb_storage.0.block.cb.txahdr[b as usize],
            (3u32 | (own_rand as u32 & 1u32) << 4) as u16,
        );
        core::ptr::write_volatile(
            &raw mut bb_storage.0.block.cb.txdhdr[b as usize],
            (12u32 << 8) as u16,
        );
        b = b.wrapping_add(1);
    }
    core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.txtog, 0u16);
    sync_peripherals();
    fm1_ble_col_wr(radio, 0, 2, 0x1000);
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.optcntl,
        (core::ptr::read_volatile::<u16>(&raw const bb_storage.0.block.cb.optcntl) as i32
            & !0x200u32 as u16 as i32) as u16,
    );
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.optcntl,
        (core::ptr::read_volatile::<u16>(&raw const bb_storage.0.block.cb.optcntl) as u32
            | 0xc00u32) as u16,
    );
    hw_scan_backoff_reset();
    drv.scan_ch = 37;
    drv.scan_evts = 0;
    sync_peripherals();
    fm1_ble_link_irqs_on(radio, 0);
    fm1_ble_col_wr(radio, 0, 7, 0);
    fm1_ble_col_wr(radio, 0, 0, 0);
    fm1_ble_col_wr(radio, 0, 14, 0);
    fm1_ble_col_wr(radio, 0, 0, 0);
    fm1_ble_col_wr(radio, 0, 14, 0x8000);
    drv.state = HW_SCAN as u8;
    drv.reconfigured = true;
}

pub(super) unsafe fn ble_hw_scan_stop(radio: &mut Radio) {
    hw_stop(
        radio,
        BDS_SCAN as u8,
        60u32.wrapping_mul(625).wrapping_add(2500),
    );
    drv.state = HW_OFF as u8;
    drv.reconfigured = true;
}

unsafe fn hw_scan_backoff(radio: &Radio, type_0: u8) {
    let mut r: u8 = 0;
    if drv.scan_active == 0 {
        return;
    }
    if type_0 as u32 == 0x4 {
        if drv.bo_sent != 0 {
            drv.bo_sent = 0;
            drv.bo_fail = 0;
            drv.bo_succ = drv.bo_succ.wrapping_add(1);
            if drv.bo_succ as u32 >= 2 {
                drv.bo_succ = 0;
                drv.bo_upper = (if drv.bo_upper as u32 > 1 {
                    (drv.bo_upper as u32).wrapping_div(2)
                } else {
                    1u32
                }) as u16;
            }
        }
        return;
    }
    if type_0 != 0 && type_0 as u32 != 0x6 {
        return;
    }
    drv.bo_count = drv.bo_count.wrapping_sub(1);
    if drv.bo_count == 0 {
        if drv.bo_sent != 0 {
            drv.bo_succ = 0;
            drv.bo_fail = drv.bo_fail.wrapping_add(1);
            if drv.bo_fail as u32 >= 2 {
                drv.bo_fail = 0;
                drv.bo_upper = (if (drv.bo_upper as u32) < 256 {
                    (drv.bo_upper as u32).wrapping_mul(2)
                } else {
                    256u32
                }) as u16;
            }
        }
        drv.bo_sent = 1;
        ble_hw_rand(radio, core::slice::from_mut(&mut r));
        drv.bo_count = 1u32.wrapping_add((r as i32 % drv.bo_upper as i32) as u32) as u8;
        if drv.bo_count == 0 {
            drv.bo_count = 1;
        }
    }
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.format,
        (core::ptr::read_volatile(&raw const bb_storage.0.block.cb.format) as u32 & !0x100u32
            | (if drv.bo_count as u32 == 1 {
                0u32
            } else {
                0x100u32
            })) as u16,
    );
}

unsafe fn hw_scan_take(radio: &mut Radio, device: &mut Device<impl Handler>, b: u32) {
    let ah: u16 = core::ptr::read_volatile(&raw const bb_storage.0.block.cb.rxahdr[b as usize]);
    let dh: u16 = core::ptr::read_volatile(&raw const bb_storage.0.block.cb.rxdhdr[b as usize]);
    let st: u16 = core::ptr::read_volatile(&raw const bb_storage.0.block.cb.rxstat[b as usize]);
    let rssi: u16 = core::ptr::read_volatile(&raw const bb_storage.0.block.cb.rssi[2]);
    let n: u8 = (dh as i32 >> 8) as u8;
    let type_0: u8 = (ah as u32 & 0xfu32) as u8;
    let _ = core::ptr::read_volatile(&raw const bb_storage.0.block.cb.lastchmap);
    let mut pdu: *mut u8 = core::ptr::null_mut::<u8>();
    core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.rxstat[b as usize], 0u16);
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.rxdhdr[b as usize],
        core::ptr::read_volatile::<u16>(&raw const bb_storage.0.block.cb.rxstat[b as usize]),
    );
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.rxahdr[b as usize],
        core::ptr::read_volatile::<u16>(&raw const bb_storage.0.block.cb.rxdhdr[b as usize]),
    );
    if st as u32 & 0xfu32 != 1 {
        return;
    }
    if (n as u32) < 6 || n as u32 > 37 {
        return;
    }
    if type_0 as u32 == 0x3 || type_0 as u32 == 0x5 {
        return;
    }
    pdu = (&raw mut (*(&raw mut bb_storage.0.block.rx as *mut RxBuffer).offset(b as isize)).buf
        as *mut u8)
        .offset(20u32.wrapping_sub(2) as isize);
    *pdu = ah as u8;
    *pdu.offset(1) = n;
    hw_scan_backoff(radio, type_0);
    // Read the completed slot before hw_rx_scan returns it to the radio.
    let len = usize::from(n) + 2;
    core::ptr::copy_nonoverlapping(pdu, device.packet.as_mut_ptr(), len);
    fm1_ble_compiler_barrier();
    device
        .stack
        .advertisement(radio, &device.packet[..len], rssi);
}

unsafe fn hw_rx_scan(radio: &mut Radio, device: &mut Device<impl Handler>) {
    let mut t1: u32 = 0;
    let mut t2: u32 = 0;
    let mut k: u32 = 0;
    let mut took: u32 = 0;
    let mut tries: u32 = 0;
    let mut c0: u8 = 0;
    let mut c1: u8 = 0;
    loop {
        t1 = core::ptr::read_volatile(&raw const bb_storage.0.block.cb.rxtog) as u32 & 1u32;
        c0 = core::ptr::read_volatile(&raw const bb_storage.0.block.cb.rxbufcntl[0]);
        c1 = core::ptr::read_volatile(&raw const bb_storage.0.block.cb.rxbufcntl[1]);
        t2 = core::ptr::read_volatile(&raw const bb_storage.0.block.cb.rxtog) as u32 & 1u32;
        if !(t1 != t2 && {
            tries = tries.wrapping_add(1);
            tries < 4
        }) {
            break;
        }
    }
    k = 0;
    while k < 2 {
        let b: u32 = t2 ^ k;
        if (if b != 0 { c1 as i32 } else { c0 as i32 }) as u32 & 1u32 != 0 {
            hw_scan_take(radio, device, b);
            if drv.reconfigured {
                return;
            }
            core::ptr::write_volatile(
                &raw mut bb_storage.0.block.cb.rxbufcntl[b as usize],
                (core::ptr::read_volatile::<u8>(
                    &raw const bb_storage.0.block.cb.rxbufcntl[b as usize],
                ) as i32
                    & !1u32 as u8 as i32) as u8,
            );
            took = took.wrapping_add(1);
        }
        k = k.wrapping_add(1);
    }
    if took == 0
        && (core::ptr::read_volatile(&raw const bb_storage.0.block.cb.rxdhdr[(t2 ^ 1u32) as usize])
            as i32
            != 0
            || core::ptr::read_volatile(
                &raw const bb_storage.0.block.cb.rxstat[(t2 ^ 1u32) as usize],
            ) as i32
                != 0)
    {
        hw_scan_take(radio, device, t2 ^ 1u32);
        took = took.wrapping_add(1);
    }
}

unsafe fn hw_scan_event(radio: &mut Radio) {
    fm1_ble_col_wr(radio, 0, 6, 0x2100u32 | drv.scan_ch as u32);
    drv.scan_ch = (if drv.scan_ch as u32 >= 39 {
        37u32
    } else {
        (drv.scan_ch as u32).wrapping_add(1)
    }) as u8;
    drv.scan_evts = drv.scan_evts.wrapping_add(1);
    cb_rfprio(
        (if drv.scan_evts.wrapping_rem(6) != 0 {
            17u32
        } else {
            26u32
        }) as u16,
    );
}

unsafe fn hw_adr(r: *mut u16, a: *const u8) {
    core::ptr::write_volatile(r, (*a as i32 | (*a.offset(1) as i32) << 8) as u16);
    core::ptr::write_volatile(
        r.offset(1),
        (*a.offset(2) as i32 | (*a.offset(3) as i32) << 8) as u16,
    );
    core::ptr::write_volatile(
        r.offset(2),
        (*a.offset(4) as i32 | (*a.offset(5) as i32) << 8) as u16,
    );
}

pub(super) unsafe fn ble_hw_init_start(
    radio: &mut Radio,
    interval: u16,
    window: u16,
    cind: &[u8; 36],
    conn: &ble_hw_conn,
) {
    let p: *const u8 = cind.as_ptr();
    let mut iv: u32 = interval as u32;
    let mut win: u32 = window as u32;
    let mut b: u32 = 0;
    let mut i: u32 = 0;
    hw_copy(&raw mut drv.init_own as *mut u8, p.offset(2), 6);
    hw_copy(&raw mut drv.init_peer as *mut u8, p.offset(8), 6);
    drv.init_own_rand = ((*p as i32 >> 6) as u32 & 1u32) as u8;
    drv.init_peer_rand = ((*p as i32 >> 7) as u32 & 1u32) as u8;
    drv.ic = *conn;
    hw_link_open(radio);
    cb_rfprio(26);
    fm1_ble_col_wr(radio, 0, 8, 0);
    if win.wrapping_add(4) > iv {
        if iv > 4 {
            win = iv.wrapping_sub(4);
        } else {
            iv = 5;
            win = 1;
        }
    }
    cb_window(win.wrapping_mul(625));
    core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.wincntl2, 50u16);
    fm1_ble_col_wr(radio, 0, 1, iv & 0xffffu32);
    fm1_ble_col_wr(radio, 0, 15, iv >> 16);
    fm1_ble_col_wr(radio, 0, 6, 0x2100u32 | 37u32);
    hw_adr(
        &raw mut bb_storage.0.block.cb.localadr as *mut u16,
        &raw mut drv.init_own as *const u8,
    );
    core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.format, 0x8u16);
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.optcntl,
        (core::ptr::read_volatile::<u16>(&raw const bb_storage.0.block.cb.optcntl) as i32
            & !0x10u32 as u16 as i32) as u16,
    );
    hw_adr(
        &raw mut bb_storage.0.block.cb.whitelist as *mut u16,
        &raw mut drv.init_peer as *const u8,
    );
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.filtercntl,
        (core::ptr::read_volatile(&raw const bb_storage.0.block.cb.filtercntl) as u32 & 0x7eu32
            | 1u32
            | (drv.init_peer_rand as u32) << 8) as u16,
    );
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.filtercntl,
        (core::ptr::read_volatile::<u16>(&raw const bb_storage.0.block.cb.filtercntl) as u32
            | 0x10u32) as u16,
    );
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.optcntl,
        (core::ptr::read_volatile::<u16>(&raw const bb_storage.0.block.cb.optcntl) as i32
            & !0x8u32 as u16 as i32) as u16,
    );
    hw_adr(
        &raw mut bb_storage.0.block.cb.targetadr as *mut u16,
        &raw mut drv.init_peer as *const u8,
    );
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.rxptr[0],
        ((&raw mut (*(&raw mut bb_storage.0.block.rx as *mut RxBuffer)).buf as *mut u8).offset(20)
            as usize)
            .wrapping_sub(&raw mut bb_storage.0.block as usize) as u16,
    );
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.rxptr[1],
        ((&raw mut (*(&raw mut bb_storage.0.block.rx as *mut RxBuffer).offset(1)).buf as *mut u8)
            .offset(20) as usize)
            .wrapping_sub(&raw mut bb_storage.0.block as usize) as u16,
    );
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.rxbufcntl[0],
        (core::ptr::read_volatile::<u8>(&raw const bb_storage.0.block.cb.rxbufcntl[0]) as i32
            & !1u32 as u8 as i32) as u8,
    );
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.rxbufcntl[1],
        (core::ptr::read_volatile::<u8>(&raw const bb_storage.0.block.cb.rxbufcntl[1]) as i32
            & !1u32 as u8 as i32) as u8,
    );
    hw_rx_wipe(0);
    hw_rx_wipe(1);
    b = 0;
    while b < 2 {
        let q: *mut u8 = (&raw mut (*(&raw mut bb_storage.0.block.tx as *mut TxBuffer)
            .offset(b as isize))
        .buf as *mut u8)
            .offset(20);
        i = 0;
        while i < 34 {
            *q.offset(i as isize) = *p.offset(2u32.wrapping_add(i) as isize);
            i = i.wrapping_add(1);
        }
        core::ptr::write_volatile(
            &raw mut bb_storage.0.block.cb.txahdr[b as usize],
            (5u32 | (drv.init_own_rand as u32) << 4 | (drv.init_peer_rand as u32) << 5) as u16,
        );
        core::ptr::write_volatile(
            &raw mut bb_storage.0.block.cb.txdhdr[b as usize],
            (34u32 << 8) as u16,
        );
        b = b.wrapping_add(1);
    }
    core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.txtog, 0u16);
    sync_peripherals();
    fm1_ble_col_wr(radio, 0, 2, 0x3000);
    drv.scan_ch = 37;
    drv.scan_evts = 0;
    drv.init_hit = 0;
    drv.master = 0;
    sync_peripherals();
    fm1_ble_link_irqs_on(radio, 0);
    fm1_ble_col_wr(radio, 0, 7, 0);
    fm1_ble_col_wr(radio, 0, 0, 0);
    fm1_ble_col_wr(radio, 0, 14, 0);
    fm1_ble_col_wr(radio, 0, 0, 0);
    fm1_ble_col_wr(radio, 0, 14, 0x8000);
    fm1_ble_col_wr(radio, 0, 9, 1);
    drv.state = HW_INIT as u8;
    drv.reconfigured = true;
    drv.init_t0 = cycles();
}

pub(super) unsafe fn ble_hw_init_stop(radio: &mut Radio) {
    hw_stop(
        radio,
        BDS_INIT as u8,
        60u32.wrapping_mul(625).wrapping_add(2500),
    );
    drv.state = HW_OFF as u8;
    drv.reconfigured = true;
}

unsafe fn hw_init_stale(n: u32) -> i32 {
    return (elapsed_us(drv.init_t0) < 10u32.wrapping_add(n).wrapping_mul(8)) as i32;
}

unsafe fn hw_init_take(b: u32) {
    let ah: u16 = core::ptr::read_volatile(&raw const bb_storage.0.block.cb.rxahdr[b as usize]);
    let dh: u16 = core::ptr::read_volatile(&raw const bb_storage.0.block.cb.rxdhdr[b as usize]);
    let st: u16 = core::ptr::read_volatile(&raw const bb_storage.0.block.cb.rxstat[b as usize]);
    let p: *const u8 = (&raw mut (*(&raw mut bb_storage.0.block.rx as *mut RxBuffer)
        .offset(b as isize))
    .buf as *mut u8)
        .offset(20);
    let n: u8 = (dh as i32 >> 8) as u8;
    let type_0: u8 = (ah as u32 & 0xfu32) as u8;
    core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.rxstat[b as usize], 0u16);
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.rxdhdr[b as usize],
        core::ptr::read_volatile::<u16>(&raw const bb_storage.0.block.cb.rxstat[b as usize]),
    );
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.rxahdr[b as usize],
        core::ptr::read_volatile::<u16>(&raw const bb_storage.0.block.cb.rxdhdr[b as usize]),
    );
    if st as u32 & 0xfu32 != 1 || (n as u32) < 6 || n as u32 > 37 {
        return;
    }
    if hw_init_stale(n as u32) != 0 {
        return;
    }
    if (type_0 == 0
        || type_0 as u32 == 0x1
            && n as u32 == 12
            && p.add(6).cast::<[u8; 6]>().read() == { drv.init_own }
            && ((ah as i32 >> 7) as u32 & 1u32) as u8 as i32 == drv.init_own_rand as i32)
        && p.cast::<[u8; 6]>().read() == { drv.init_peer }
        && ((ah as i32 >> 6) as u32 & 1u32) as u8 as i32 == drv.init_peer_rand as i32
    {
        if drv.init_hit == 0 {
            drv.init_hit = 1;
            drv.init_t_hit = cycles();
        }
    }
}

unsafe fn hw_rx_init() {
    let t: u32 = core::ptr::read_volatile(&raw const bb_storage.0.block.cb.rxtog) as u32 & 1u32;
    let mut k: u32 = 0;
    let mut took: u32 = 0;
    k = 0;
    while k < 2 {
        if core::ptr::read_volatile(&raw const bb_storage.0.block.cb.rxbufcntl[k as usize]) as u32
            & 1u32
            != 0
        {
            hw_init_take(k);
            core::ptr::write_volatile(
                &raw mut bb_storage.0.block.cb.rxbufcntl[k as usize],
                (core::ptr::read_volatile::<u8>(
                    &raw const bb_storage.0.block.cb.rxbufcntl[k as usize],
                ) as i32
                    & !1u32 as u8 as i32) as u8,
            );
            took = took.wrapping_add(1);
        }
        k = k.wrapping_add(1);
    }
    if took == 0
        && (core::ptr::read_volatile(&raw const bb_storage.0.block.cb.rxdhdr[(t ^ 1u32) as usize])
            as i32
            != 0
            || core::ptr::read_volatile(
                &raw const bb_storage.0.block.cb.rxstat[(t ^ 1u32) as usize],
            ) as i32
                != 0)
    {
        hw_init_take(t ^ 1u32);
    }
}

unsafe fn hw_first_anchor(c: *const ble_hw_conn) -> u32 {
    let n: u32 = 2u32.wrapping_mul((*c).win_offset as u32).wrapping_add(4);
    let late = elapsed_us(drv.init_t_hit);
    let mut adj: u32 = 0;
    if late > 625 {
        adj = late.wrapping_sub(500).wrapping_add(624).wrapping_div(625);
    }
    if adj.wrapping_add(3) > n {
        adj = n.wrapping_sub(3);
    }
    return n.wrapping_sub(adj).wrapping_sub(1);
}

unsafe fn hw_master_setup(radio: &mut Radio, device: &mut Device<impl Handler>) {
    let c: *const ble_hw_conn = &raw mut drv.ic;
    let mut a: u32 = 0;
    let mut k: u32 = 0;
    cb_rfprio(28);
    core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.anchor, 0x8000u16);
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.txtog,
        (core::ptr::read_volatile::<u16>(&raw const bb_storage.0.block.cb.txtog) as i32
            & !2u32 as u16 as i32) as u16,
    );
    core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.rxtog, 0u16);
    core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.bdaddr[0], (*c).aa as u16);
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.bdaddr[1],
        ((*c).aa >> 16) as u16,
    );
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.crcword[0],
        (*c).crc_init as u16,
    );
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.crcword[1],
        ((*c).crc_init >> 16 & 0xffu32) as u16,
    );
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.optcntl,
        (core::ptr::read_volatile::<u16>(&raw const bb_storage.0.block.cb.optcntl) as u32 | 4u32)
            as u16,
    );
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.optcntl,
        (core::ptr::read_volatile::<u16>(&raw const bb_storage.0.block.cb.optcntl) as i32
            & !0x200u32 as u16 as i32) as u16,
    );
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.optcntl,
        (core::ptr::read_volatile::<u16>(&raw const bb_storage.0.block.cb.optcntl) as u32
            | 0xc00u32) as u16,
    );
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.optcntl,
        (core::ptr::read_volatile::<u16>(&raw const bb_storage.0.block.cb.optcntl) as u32
            | 0x1000u32) as u16,
    );
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.intframe,
        (core::ptr::read_volatile(&raw const bb_storage.0.block.cb.intframe) as u32 & !0x30u32
            | 0x10u32) as u16,
    );
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.txbufcntl[0],
        (core::ptr::read_volatile::<u8>(&raw const bb_storage.0.block.cb.txbufcntl[0]) as u32
            | 1u32) as u8,
    );
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.txbufcntl[1],
        (core::ptr::read_volatile::<u8>(&raw const bb_storage.0.block.cb.txbufcntl[1]) as u32
            | 1u32) as u8,
    );
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.anchor,
        (core::ptr::read_volatile(&raw const bb_storage.0.block.cb.anchor) as u32 & 0x8000u32
            | 4u32) as u16,
    );
    fm1_ble_col_wr(radio, 0, 5, 0);
    fm1_ble_col_wr(radio, 0, 4, 0);
    fm1_ble_col_wr(radio, 0, 7, 0);
    fm1_ble_col_wr(radio, 0, 0, 0);
    fm1_ble_col_wr(radio, 0, 14, 0);
    a = hw_first_anchor(c);
    k = 0;
    while k < 2 {
        fm1_ble_col_wr(radio, 0, 0, a & 0xffffu32);
        fm1_ble_col_wr(radio, 0, 14, 0x8000u32 | a >> 16);
        k = k.wrapping_add(1);
    }
    fm1_ble_col_wr(radio, 0, 2, 0x6000);
    fm1_ble_col_wr(radio, 0, 8, 0);
    fm1_ble_col_wr(radio, 0, 3, 0);
    core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.evtcount, 0u16);
    cb_window(((*c).win_size as u32).wrapping_mul(1250).wrapping_add(1250));
    core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.wincntl2, 50u16);
    fm1_ble_col_wr(radio, 0, 1, 2u32.wrapping_mul((*c).interval as u32));
    fm1_ble_col_wr(
        radio,
        0,
        15,
        0x8000u32 | 2u32.wrapping_mul((*c).interval as u32) >> 16,
    );
    cb_channels(&raw const (*c).chm as *const u8);
    fm1_ble_col_wr(
        radio,
        0,
        6,
        0x8000u32 | ((*c).hop as u32) << 8 | (*c).hop as u32,
    );
    core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.txahdr[1], 0u16);
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.txahdr[0],
        core::ptr::read_volatile::<u16>(&raw const bb_storage.0.block.cb.txahdr[1]),
    );
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.txdhdr[(core::ptr::read_volatile(
            &raw const bb_storage.0.block.cb.txtog,
        ) as u32
            & 1u32) as usize],
        1u16,
    );
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.txdhdr[(core::ptr::read_volatile(
            &raw const bb_storage.0.block.cb.txtog,
        ) as u32
            & 1u32
            ^ 1u32) as usize],
        5u16,
    );
    sync_peripherals();
    drv.state = HW_CONN as u8;
    drv.master = 1;
    drv.reconfigured = true;
    drv.rx_next = 0;
    drv.rx_sn = 0;
    drv.rx_any = 0;
    drv.rx_seen = drv.rx_any;
    drv.tx_rec[1] = 0;
    drv.tx_rec[0] = drv.tx_rec[1];
    drv.tx_md[1] = 0;
    drv.tx_md[0] = drv.tx_md[1];
    drv.upd = 0;
    drv.win_wide = 1;
    drv.wide_from = 0;
    drv.interval = (*c).interval;
    drv.sca = (*c).sca;
    drv.last_evt = 0xffff;
    ble_hw_stat.connects = ble_hw_stat.connects.wrapping_add(1);
    hwd.conn_t0 = cycles();
    hwd.c3_seen = 0;
    hwd.first_rx = hwd.c3_seen;
    device.stack.central_connected(radio);
}

unsafe fn hw_init_event(radio: &mut Radio, device: &mut Device<impl Handler>) {
    if drv.init_hit != 0 {
        hw_master_setup(radio, device);
        return;
    }
    fm1_ble_col_wr(radio, 0, 6, 0x2100u32 | drv.scan_ch as u32);
    drv.scan_ch = (if drv.scan_ch as u32 >= 39 {
        37u32
    } else {
        (drv.scan_ch as u32).wrapping_add(1)
    }) as u8;
    drv.scan_evts = drv.scan_evts.wrapping_add(1);
    cb_rfprio(
        (if drv.scan_evts.wrapping_rem(6) != 0 {
            26u32
        } else {
            30u32
        }) as u16,
    );
}

pub(super) unsafe fn ble_hw_conn_start(radio: &mut Radio, c: &ble_hw_conn) {
    // The peripheral inherits the DMA addresses set up by advertising.
    if drv.state != HW_ADV as u8 {
        return;
    }
    let mut h0: u16 = 0;
    cb_rfprio(28);
    core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.anchor, 0x8000u16);
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.txtog,
        (core::ptr::read_volatile::<u16>(&raw const bb_storage.0.block.cb.txtog) as i32
            & !2u32 as u16 as i32) as u16,
    );
    core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.rxtog, 0u16);
    core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.bdaddr[0], (*c).aa as u16);
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.bdaddr[1],
        ((*c).aa >> 16) as u16,
    );
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.crcword[0],
        (*c).crc_init as u16,
    );
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.crcword[1],
        ((*c).crc_init >> 16 & 0xffu32) as u16,
    );
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.optcntl,
        (core::ptr::read_volatile::<u16>(&raw const bb_storage.0.block.cb.optcntl) as u32 | 4u32)
            as u16,
    );
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.optcntl,
        (core::ptr::read_volatile::<u16>(&raw const bb_storage.0.block.cb.optcntl) as i32
            & !0x200u32 as u16 as i32) as u16,
    );
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.optcntl,
        (core::ptr::read_volatile::<u16>(&raw const bb_storage.0.block.cb.optcntl) as u32
            | 0xc00u32) as u16,
    );
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.optcntl,
        (core::ptr::read_volatile::<u16>(&raw const bb_storage.0.block.cb.optcntl) as u32
            | 0x1000u32) as u16,
    );
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.intframe,
        (core::ptr::read_volatile(&raw const bb_storage.0.block.cb.intframe) as u32 & !0x30u32
            | 0x10u32) as u16,
    );
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.txbufcntl[0],
        (core::ptr::read_volatile::<u8>(&raw const bb_storage.0.block.cb.txbufcntl[0]) as u32
            | 1u32) as u8,
    );
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.txbufcntl[1],
        (core::ptr::read_volatile::<u8>(&raw const bb_storage.0.block.cb.txbufcntl[1]) as u32
            | 1u32) as u8,
    );
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.anchor,
        (core::ptr::read_volatile(&raw const bb_storage.0.block.cb.anchor) as u32 & 0x8000u32
            | 4u32) as u16,
    );
    fm1_ble_col_wr(radio, 0, 5, 0);
    fm1_ble_col_wr(
        radio,
        0,
        4,
        if (*c).win_offset != 0 {
            0x8000u32 | 2u32.wrapping_mul((*c).win_offset as u32).wrapping_sub(1)
        } else {
            0u32
        },
    );
    fm1_ble_col_wr(radio, 0, 2, 7u32 << 12);
    drv.widening = hw_widening((*c).interval, (*c).sca) as u16;
    cb_widen(drv.widening as u32);
    fm1_ble_col_wr(radio, 0, 8, 0);
    fm1_ble_col_wr(radio, 0, 3, 0);
    core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.evtcount, 0u16);
    cb_window(((*c).win_size as u32).wrapping_mul(1250).wrapping_add(1250));
    core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.wincntl2, 50u16);
    fm1_ble_col_wr(radio, 0, 1, 2u32.wrapping_mul((*c).interval as u32));
    fm1_ble_col_wr(
        radio,
        0,
        15,
        0x8000u32 | 2u32.wrapping_mul((*c).interval as u32) >> 16,
    );
    cb_channels(&raw const (*c).chm as *const u8);
    fm1_ble_col_wr(
        radio,
        0,
        6,
        0x8000u32 | ((*c).hop as u32) << 8 | (*c).hop as u32,
    );
    core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.txahdr[1], 0u16);
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.txahdr[0],
        core::ptr::read_volatile::<u16>(&raw const bb_storage.0.block.cb.txahdr[1]),
    );
    h0 = ((core::ptr::read_volatile(&raw const bb_storage.0.block.cb.txtog) as u32 & 1u32) << 2
        | 1u32) as u16;
    core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.txdhdr[0], h0);
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.txdhdr[1],
        (h0 as u32 ^ 4u32) as u16,
    );
    sync_peripherals();
    drv.state = HW_CONN as u8;
    drv.master = 0;
    drv.reconfigured = true;
    drv.rx_next = 0;
    drv.rx_sn = 0;
    drv.rx_any = 0;
    drv.rx_seen = drv.rx_any;
    drv.tx_rec[1] = 0;
    drv.tx_rec[0] = drv.tx_rec[1];
    drv.tx_md[1] = 0;
    drv.tx_md[0] = drv.tx_md[1];
    drv.upd = 0;
    drv.win_wide = 1;
    drv.wide_from = 0;
    drv.interval = (*c).interval;
    drv.sca = (*c).sca;
    drv.last_evt = 0xffff;
    ble_hw_stat.connects = ble_hw_stat.connects.wrapping_add(1);
    hwd.conn_t0 = cycles();
    hwd.c3_seen = 0;
    hwd.first_rx = hwd.c3_seen;
}

pub(super) unsafe fn ble_hw_conn_stop(radio: &mut Radio) {
    ble_hw_adv_stop(radio);
}

pub(super) unsafe fn ble_hw_conn_update(radio: &mut Radio, u: &ble_hw_conn_upd) {
    if drv.state != HW_CONN as u8 {
        return;
    }
    drv.u = *u;
    drv.upd_instant = (*u).instant;
    drv.upd = (drv.upd as i32 | UPD_CONN as i32) as u8;
    fm1_ble_col_wr(radio, 0, 5, (*u).instant as u32);
    cb_rfprio(30);
}

pub(super) unsafe fn ble_hw_chmap_update(radio: &mut Radio, chm: &[u8; 5], instant: u16) {
    if drv.state != HW_CONN as u8 {
        return;
    }
    drv.chm = *chm;
    drv.chm_instant = instant;
    drv.upd = (drv.upd as i32 | UPD_CHM as i32) as u8;
    fm1_ble_col_wr(radio, 0, 5, instant as u32);
    cb_rfprio(30);
}

unsafe fn hw_tx_read() -> u32 {
    return core::ptr::read_volatile(&raw const bb_storage.0.block.cb.txtog) as u32 & 1u32
        | (core::ptr::read_volatile(&raw const bb_storage.0.block.cb.txbufcntl[0]) as u32 & 1u32)
            << 1
        | (core::ptr::read_volatile(&raw const bb_storage.0.block.cb.txbufcntl[1]) as u32 & 1u32)
            << 2;
}

// A handler can return any slice. Only accept a complete link header and
// exactly the number of payload bytes it declares, at most 255.
fn tx_parts(pdu: &[u8]) -> Option<(u8, u8, &[u8])> {
    let (&[header, len], payload) = pdu.split_first_chunk::<2>()?;
    (payload.len() == usize::from(len)).then_some((header, len, payload))
}

unsafe fn hw_tx_empty(radio: &mut Radio, device: &mut Device<impl Handler>, b: u32) {
    if drv.tx_rec[b as usize] != 0 {
        drv.tx_rec[b as usize] = 0;
        ble_hw_stat.acked = ble_hw_stat.acked.wrapping_add(1);
        device.stack.tx_acked(radio);
        if drv.reconfigured {
            return;
        }
    }
    // A handler can stop or restart the radio while constructing a packet.
    // Lend it CPU storage and check the slot still belongs to this connection
    // before touching any DMA memory or control registers.
    let packet = device.stack.transmit(radio, &mut device.packet);
    if drv.reconfigured {
        return;
    }
    // A missing or malformed packet must clear the pending frame request.
    let Some((header, len, payload)) = packet.and_then(tx_parts) else {
        core::ptr::write_volatile(
            &raw mut bb_storage.0.block.cb.intframe,
            (core::ptr::read_volatile::<u16>(&raw const bb_storage.0.block.cb.intframe) as i32
                & !0x40u32 as u16 as i32) as u16,
        );
        return;
    };
    // The hardware reads the payload from offset 20 of the 276-byte slot.
    // It gets the header from txdhdr and owns the slot once we clear bit 0.
    let slot = &raw mut bb_storage.0.block.tx[b as usize].buf;
    // The handler has no access to the private DMA slots. The validated
    // payload fits in the 256 bytes available after the slot prefix.
    core::ptr::copy_nonoverlapping(payload.as_ptr(), slot.cast::<u8>().add(20), payload.len());
    let md = (header >> 4) & 1;
    core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.txahdr[b as usize], 0u16);
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.txdhdr[b as usize],
        (core::ptr::read_volatile(&raw const bb_storage.0.block.cb.txdhdr[b as usize]) as u32
            & 4u32
            | (len as u32) << 8
            | (md as u32) << 3
            | header as u32 & 3u32) as u16,
    );
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.intframe,
        (core::ptr::read_volatile(&raw const bb_storage.0.block.cb.intframe) as u32 & !0x40u32
            | (md as u32) << 6) as u16,
    );
    fm1_ble_compiler_barrier();
    sync_peripherals();
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.txbufcntl[b as usize],
        (core::ptr::read_volatile::<u8>(&raw const bb_storage.0.block.cb.txbufcntl[b as usize])
            as i32
            & !1u32 as u8 as i32) as u8,
    );
    drv.tx_rec[b as usize] = 1;
    drv.tx_md[b as usize] = md;
    drv.tx_at[b as usize] = drv.last_evt;
    ble_hw_stat.tx = ble_hw_stat.tx.wrapping_add(1);
}

unsafe fn hw_tx_held(radio: &mut Radio, device: &mut Device<impl Handler>, b: u32) {
    if drv.tx_rec[b as usize] == 0 {
        return;
    }
    if drv.tx_md[b as usize] == 0 && device.stack.tx_pending(radio) && !drv.reconfigured {
        drv.tx_md[b as usize] = 1;
        core::ptr::write_volatile(
            &raw mut bb_storage.0.block.cb.txdhdr[b as usize],
            (core::ptr::read_volatile(&raw const bb_storage.0.block.cb.txdhdr[b as usize]) as u32
                | 8u32) as u16,
        );
    }
}

unsafe fn hw_tx_service(radio: &mut Radio, device: &mut Device<impl Handler>) {
    let mut s1: u32 = 0;
    let mut s2: u32 = 0;
    let mut s: u32 = 0;
    let mut t: u32 = 0;
    let mut k: u32 = 0;
    if drv.state as i32 != HW_CONN as i32 {
        return;
    }
    s1 = hw_tx_read();
    s2 = hw_tx_read();
    s = if (s1 ^ s2) & 1u32 != 0 { s2 } else { s1 };
    t = s & 1u32;
    k = 0;
    while k < 2 && !drv.reconfigured {
        let b: u32 = t ^ k;
        if s >> 1u32.wrapping_add(b) & 1u32 != 0 {
            hw_tx_empty(radio, device, b);
        } else {
            hw_tx_held(radio, device, b);
        }
        k = k.wrapping_add(1);
    }
}

unsafe fn hw_any(mut p: *const u8, mut n: u32) -> i32 {
    loop {
        let fresh83 = n;
        n = n.wrapping_sub(1);
        if !(fresh83 != 0) {
            break;
        }
        let fresh84 = p;
        p = p.offset(1);
        if *fresh84 != 0 {
            return 1;
        }
    }
    return 0;
}

unsafe fn hw_adv_parse(b: u32, o: *mut hw_adv_pdu) -> i32 {
    let p: *mut u8 = (&raw mut (*(&raw mut bb_storage.0.block.rx as *mut RxBuffer)
        .offset(b as isize))
    .buf as *mut u8)
        .offset(20);
    let adva = (&raw const drv.adv.adv)
        .cast::<u8>()
        .add(2)
        .cast::<[u8; 6]>()
        .read();
    let mut t: u8 = (core::ptr::read_volatile(&raw const bb_storage.0.block.cb.rxahdr[b as usize])
        as u32
        & 0xfu32) as u8;
    let n: u8 = (core::ptr::read_volatile(&raw const bb_storage.0.block.cb.rxdhdr[b as usize])
        as i32
        >> 8) as u8;
    if hw_any(p, 6) != 0 && p.add(6).cast::<[u8; 6]>().read() == adva {
        (*o).pdu = p.offset(-2isize);
        (*o).layout = 1;
        if t as u32 != 3 && t as u32 != 5 {
            t = (if n as u32 == 12 {
                3u32
            } else if n as u32 == 34 {
                5u32
            } else if hw_any(p.offset(12), 22) != 0 {
                5u32
            } else {
                3u32
            }) as u8;
            *(*o).pdu =
                (t as u32 | 0x40u32 | ((drv.adv.adv[0] as i32 >> 6) as u32 & 1u32) << 7) as u8;
        } else {
            *(*o).pdu =
                core::ptr::read_volatile(&raw const bb_storage.0.block.cb.rxahdr[b as usize]) as u8;
        }
        (*o).type_0 = t;
        (*o).len = (if t as u32 == 3 { 12u32 } else { 34u32 }) as u8;
        *(*o).pdu.offset(1) = (*o).len;
        return 1;
    }
    t = (*p as u32 & 0xfu32) as u8;
    if (t as u32 == 3 && *p.offset(1) as u32 == 12 || t as u32 == 5 && *p.offset(1) as u32 == 34)
        && hw_any(p.offset(2), 6) != 0
        && p.add(8).cast::<[u8; 6]>().read() == adva
    {
        (*o).pdu = p;
        (*o).layout = 2;
        (*o).type_0 = t;
        (*o).len = *p.offset(1);
        return 1;
    }
    return 0;
}

unsafe fn hw_adv_find(found: *mut u8) -> i32 {
    let mut o: hw_adv_pdu = hw_adv_pdu {
        pdu: core::ptr::null_mut::<u8>(),
        type_0: 0,
        len: 0,
        layout: 0,
    };
    let n: u32 = drv.rx_next as u32 & 1u32;
    let prev: u32 =
        core::ptr::read_volatile(&raw const bb_storage.0.block.cb.rxtog) as u32 & 1u32 ^ 1u32;
    if hw_adv_parse(prev, &raw mut o) != 0 {
        *found = BDF_TOG_PREV as u8;
        return prev as i32;
    }
    if core::ptr::read_volatile(&raw const bb_storage.0.block.cb.rxbufcntl[n as usize]) as u32
        & 1u32
        != 0
    {
        *found = BDF_CNTL as u8;
        return n as i32;
    }
    if core::ptr::read_volatile(&raw const bb_storage.0.block.cb.rxbufcntl[(n ^ 1u32) as usize])
        as u32
        & 1u32
        != 0
    {
        *found = BDF_CNTL_OTHER as u8;
        return (n ^ 1u32) as i32;
    }
    if hw_adv_parse(prev ^ 1u32, &raw mut o) != 0 {
        *found = BDF_TOG_CUR as u8;
        return (prev ^ 1u32) as i32;
    }
    *found = BDF_NONE as u8;
    return -1i32;
}

unsafe fn hw_rx_adv(radio: &mut Radio, device: &mut Device<impl Handler>, b: u32, found: u8) {
    let mut o: hw_adv_pdu = hw_adv_pdu {
        pdu: core::ptr::null_mut::<u8>(),
        type_0: 0,
        len: 0,
        layout: 0,
    };
    let ah: u16 = core::ptr::read_volatile(&raw const bb_storage.0.block.cb.rxahdr[b as usize]);
    let st: u16 = core::ptr::read_volatile(&raw const bb_storage.0.block.cb.rxstat[b as usize]);
    let s: u8 = (st as u32 & 0xfu32) as u8;
    let ok: i32 = hw_adv_parse(b, &raw mut o);
    // A CONNECT_IND is exactly two header bytes and 34 payload bytes.
    // Keep a snapshot before handing the slot back to the radio.
    let valid = ok != 0 && s <= 1 && o.type_0 == 5 && o.len == 34;
    if valid {
        core::ptr::copy_nonoverlapping(o.pdu, device.packet.as_mut_ptr(), 36);
        fm1_ble_compiler_barrier();
    }
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.rxbufcntl[b as usize],
        (core::ptr::read_volatile::<u8>(&raw const bb_storage.0.block.cb.rxbufcntl[b as usize])
            as i32
            & !1u32 as u8 as i32) as u8,
    );
    drv.rx_next = (b ^ 1u32) as u8;
    if !valid {
        hw_rx_wipe(b);
        return;
    }
    core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.rxstat[b as usize], 0u16);
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.rxdhdr[b as usize],
        core::ptr::read_volatile::<u16>(&raw const bb_storage.0.block.cb.rxstat[b as usize]),
    );
    core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.rxahdr[b as usize],
        core::ptr::read_volatile::<u16>(&raw const bb_storage.0.block.cb.rxdhdr[b as usize]),
    );
    if !device.stack.connection_request(radio, &device.packet[..36]) && !drv.reconfigured {
        hw_adv_program(radio);
    }
}

unsafe fn hw_rx_adv_isr(radio: &mut Radio, device: &mut Device<impl Handler>, t0: u32) {
    let mut f: u8 = 0;
    let mut k: u32 = 0;
    let mut w: u32 = 0;
    let mut b: i32 = hw_adv_find(&raw mut f);
    let _ = core::ptr::read_volatile(
        &raw const bb_storage.0.block.cb.rxbufcntl[(drv.rx_next as u32 & 1u32) as usize],
    ) as u32
        & 1u32
        == 0;
    while b < 0 && {
        w = elapsed_us(t0);
        w < 600
    } {
        b = hw_adv_find(&raw mut f);
    }
    if b < 0 {
        return;
    }
    while f as i32 >= BDF_TOG_PREV as i32
        && core::ptr::read_volatile(&raw const bb_storage.0.block.cb.rxbufcntl[b as usize]) as u32
            & 1u32
            == 0
        && elapsed_us(t0) < 400
    {}
    if w != 0 {
        let mut o: hw_adv_pdu = hw_adv_pdu {
            pdu: core::ptr::null_mut::<u8>(),
            type_0: 0,
            len: 0,
            layout: 0,
        };
        if hw_adv_parse(b as u32, &raw mut o) != 0 {
        } else {
        };
    }
    k = 0;
    while k < 2 && b >= 0 && drv.state as i32 == HW_ADV as i32 && !drv.reconfigured {
        hw_rx_adv(radio, device, b as u32, f);
        if drv.reconfigured || drv.state as i32 != HW_ADV as i32 {
            return;
        }
        b = hw_adv_find(&raw mut f);
        k = k.wrapping_add(1);
    }
}

unsafe fn hw_rx_adv_late(radio: &mut Radio, device: &mut Device<impl Handler>) {
    let mut o: hw_adv_pdu = hw_adv_pdu {
        pdu: core::ptr::null_mut::<u8>(),
        type_0: 0,
        len: 0,
        layout: 0,
    };
    let mut f: u8 = 0;
    let mut k: u32 = 0;
    let mut b: i32 = hw_adv_find(&raw mut f);
    if b < 0 {
        return;
    }
    if hw_adv_parse(b as u32, &raw mut o) != 0 {
    } else {
    };
    k = 0;
    while k < 2 && b >= 0 && drv.state as i32 == HW_ADV as i32 && !drv.reconfigured {
        hw_rx_adv(radio, device, b as u32, f);
        if drv.reconfigured || drv.state as i32 != HW_ADV as i32 {
            return;
        }
        b = hw_adv_find(&raw mut f);
        k = k.wrapping_add(1);
    }
}

unsafe fn hw_rx_service(radio: &mut Radio, device: &mut Device<impl Handler>) {
    if drv.state as i32 == HW_ADV as i32 {
        fm1_ble_compiler_barrier();
        hw_rx_adv_late(radio, device);
        return;
    }
    while drv.state as i32 == HW_CONN as i32
        && core::ptr::read_volatile(
            &raw const bb_storage.0.block.cb.rxbufcntl[drv.rx_next as usize],
        ) as u32
            & 1u32
            != 0
    {
        let b: u32 = drv.rx_next as u32;
        let mut dh: u16 = 0;
        let mut st: u16 = 0;
        fm1_ble_compiler_barrier();
        dh = core::ptr::read_volatile(&raw const bb_storage.0.block.cb.rxdhdr[b as usize]);
        st = core::ptr::read_volatile(&raw const bb_storage.0.block.cb.rxstat[b as usize]);
        let _ = core::ptr::read_volatile(&raw const bb_storage.0.block.cb.rxtog) as u32 & 1u32 != b;
        drv.rx_next = (drv.rx_next as u32 ^ 1u32) as u8;
        if st as u32 & 0xfu32 == 1 {
            drv.rx_any = 1;
            drv.rx_seen = drv.rx_any;
        }
        if hwd.first_rx == 0 {
            hwd.first_rx = 1;
        }
        if st as u32 & 0xfu32 != 1 {
            ble_hw_stat.rx_error = ble_hw_stat.rx_error.wrapping_add(1);
        } else if (dh as i32 >> 3) as u32 & 1u32 != drv.rx_sn as u32 {
            ble_hw_stat.rx_repeat = ble_hw_stat.rx_repeat.wrapping_add(1);
        } else {
            let pdu: *mut u8 = (&raw mut (*(&raw mut bb_storage.0.block.rx as *mut RxBuffer)
                .offset(b as isize))
            .buf as *mut u8)
                .offset(20u32.wrapping_sub(2) as isize);
            drv.rx_sn = (drv.rx_sn as u32 ^ 1u32) as u8;
            ble_hw_stat.rx = ble_hw_stat.rx.wrapping_add(1);

            *pdu = (dh as u32 & 0x1fu32) as u8;
            *pdu.offset(1) = (dh as i32 >> 8) as u8;
            if *pdu.offset(1) as i32 != 0 || *pdu as u32 & 3u32 != 1 {
                // The completed slot has 284 bytes, including an 18-byte
                // prefix. Copy at most 257 bytes before entering the stack:
                // a disconnect can immediately restart scanning and wipe
                // both DMA slots, even before this call returns.
                let n = usize::from(*pdu.add(1)) + 2;
                core::ptr::copy_nonoverlapping(pdu, device.packet.as_mut_ptr(), n);
                device
                    .stack
                    .receive(radio, &device.packet[..n], &mut device.plaintext);
            }
            if drv.reconfigured {
                return;
            }
        }
        core::ptr::write_volatile(
            &raw mut bb_storage.0.block.cb.rxbufcntl[b as usize],
            (core::ptr::read_volatile::<u8>(&raw const bb_storage.0.block.cb.rxbufcntl[b as usize])
                as i32
                & !1u32 as u8 as i32) as u8,
        );
    }
}

unsafe fn hw_instants(radio: &mut Radio, counter: u16) {
    if drv.upd as i32 & UPD_CHM as i32 != 0
        && (drv.chm_instant as i32 - counter as i32) as i16 as i32 <= 1
    {
        if ((drv.chm_instant as i32 - counter as i32) as i16 as i32) < 1 {
            ble_hw_stat.late_instant = ble_hw_stat.late_instant.wrapping_add(1);
        }
        cb_channels(&raw mut drv.chm as *const u8);
        drv.upd = (drv.upd as i32 & !(UPD_CHM as i32) as u8 as i32) as u8;
    }
    if drv.upd as i32 & UPD_CONN as i32 != 0
        && (drv.upd_instant as i32 - counter as i32) as i16 as i32 <= 1
    {
        let u: *const ble_hw_conn_upd = &raw mut drv.u;
        let mut w: u32 = 0;
        if ((drv.upd_instant as i32 - counter as i32) as i16 as i32) < 1 {
            ble_hw_stat.late_instant = ble_hw_stat.late_instant.wrapping_add(1);
        }
        if drv.master != 0 {
            fm1_ble_col_wr(
                radio,
                0,
                4,
                if (*u).win_offset != 0 {
                    0x8000u32 | 2u32.wrapping_mul((*u).win_offset as u32)
                } else {
                    0u32
                },
            );
            cb_window(((*u).win_size as u32).wrapping_mul(1250).wrapping_add(625));
            core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.wincntl2, 50u16);
            fm1_ble_col_wr(radio, 0, 2, 0x6000);
            fm1_ble_col_wr(radio, 0, 1, 2u32.wrapping_mul((*u).interval as u32));
            fm1_ble_col_wr(
                radio,
                0,
                15,
                0x8000u32 | 2u32.wrapping_mul((*u).interval as u32) >> 16,
            );
            drv.interval = (*u).interval;
            drv.win_wide = 1;
            drv.wide_from = (drv.upd_instant as u32).wrapping_add(2) as u16;
            drv.upd = (drv.upd as i32 & !(UPD_CONN as i32) as u8 as i32) as u8;
            return;
        }
        w = hw_widening((*u).interval, drv.sca);
        cb_window(
            ((*u).win_size as u32)
                .wrapping_mul(1250)
                .wrapping_add(625)
                .wrapping_add(w),
        );
        core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.wincntl2, 50u16);
        fm1_ble_col_wr(radio, 0, 2, 7u32 << 12);
        cb_widen(w);
        drv.widening = w as u16;
        fm1_ble_col_wr(
            radio,
            0,
            4,
            if (*u).win_offset != 0 {
                0x8000u32 | 2u32.wrapping_mul((*u).win_offset as u32).wrapping_sub(1)
            } else {
                0u32
            },
        );
        fm1_ble_col_wr(radio, 0, 1, 2u32.wrapping_mul((*u).interval as u32));
        fm1_ble_col_wr(
            radio,
            0,
            15,
            0x8000u32 | 2u32.wrapping_mul((*u).interval as u32) >> 16,
        );
        drv.interval = (*u).interval;
        drv.win_wide = 1;
        drv.wide_from = drv.upd_instant;
        drv.upd = (drv.upd as i32 & !(UPD_CONN as i32) as u8 as i32) as u8;
    }
}

unsafe fn hw_event_service(radio: &mut Radio, device: &mut Device<impl Handler>) {
    let mut c3: u16 = 0;
    let mut counter: u16 = 0;
    let mut rx_ok: u8 = 0;
    if drv.state as i32 != HW_CONN as i32 {
        return;
    }
    c3 = fm1_ble_col_rd(radio, 0, 3) as u16;
    if c3 == 0 {
        if hwd.c3_seen == 0 {
            hwd.c3_seen = 1;
        }
        return;
    }
    counter = (c3 as u32).wrapping_sub(1) as u16;
    if counter as i32 == drv.last_evt as i32 {
        return;
    }

    drv.last_evt = counter;
    ble_hw_stat.events = ble_hw_stat.events.wrapping_add(1);
    rx_ok = drv.rx_seen;
    drv.rx_seen = 0;
    hw_instants(radio, counter);
    if drv.master != 0 {
        if drv.win_wide != 0
            && rx_ok != 0
            && (counter as i32 - drv.wide_from as i32) as i16 as i32 >= 0
            && drv.upd == 0
        {
            cb_window(0);
            core::ptr::write_volatile(&raw mut bb_storage.0.block.cb.wincntl2, 30u16);
            fm1_ble_col_wr(radio, 0, 4, 0);
            cb_rfprio(28);
            drv.win_wide = 0;
        }
        device.stack.event_end(radio, counter, rx_ok != 0);
        return;
    }
    if drv.win_wide != 0
        && rx_ok != 0
        && (counter as i32 - drv.wide_from as i32) as i16 as i32 >= 0
        && drv.upd == 0
    {
        cb_window(2u32.wrapping_mul(drv.widening as u32).wrapping_add(50));
        fm1_ble_col_wr(radio, 0, 4, 0);
        cb_rfprio(28);
        drv.win_wide = 0;
    }
    device.stack.event_end(radio, counter, rx_ok != 0);
}

unsafe fn hw_isr_end(t0: u32) {
    let d: u32 = cycles().wrapping_sub(t0);
    if d > ble_hw_stat.isr_max_ticks {
        ble_hw_stat.isr_max_ticks = d;
    }
}

pub(crate) unsafe fn ble_wl82_rx_irq() {
    // SAFETY: Both vectors run at the same priority on CPU0. Foreground
    // code masks them before borrowing the device, and neither can nest.
    unsafe { dispatch(true) }
}

pub(super) unsafe fn hw_rx_irq(radio: &mut Radio, device: &mut Device<impl Handler>) {
    drv.reconfigured = false;
    let t0: u32 = cycles();
    let conn: u8 = (drv.state as i32 == HW_CONN as i32) as u8;
    hwd.isr_t0 = t0;
    core::ptr::write_volatile(
        &raw mut fm1_ble_bc.irqs,
        core::ptr::read_volatile::<u32>(&raw const fm1_ble_bc.irqs).wrapping_add(1),
    );
    fm1_ble_rx_ack(radio, 0);
    if drv.state as i32 == HW_SCAN as i32 {
        fm1_ble_compiler_barrier();
        hw_rx_scan(radio, device);
        hw_isr_end(t0);
        return;
    }
    if drv.state as i32 == HW_INIT as i32 {
        fm1_ble_compiler_barrier();
        hw_rx_init();
        hw_isr_end(t0);
        return;
    }
    if drv.state as i32 == HW_ADV as i32 {
        fm1_ble_compiler_barrier();
        hw_rx_adv_isr(radio, device, t0);
        hw_isr_end(t0);
        return;
    }
    if drv.state as i32 != HW_OFF as i32
        && core::ptr::read_volatile(
            &raw const bb_storage.0.block.cb.rxbufcntl[drv.rx_next as usize],
        ) as u32
            & 1u32
            == 0
    {
        let _ = core::ptr::read_volatile(
            &raw const bb_storage.0.block.cb.rxbufcntl[(drv.rx_next as u32 ^ 1u32) as usize],
        ) as u32
            & 1u32
            != 0;
    }
    hw_rx_service(radio, device);
    if conn != 0 && !drv.reconfigured {
        hw_tx_service(radio, device);
    }
    hw_isr_end(t0);
}

pub(crate) unsafe fn ble_wl82_event_irq() {
    // SAFETY: Both vectors run at the same priority on CPU0. Foreground
    // code masks them before borrowing the device, and neither can nest.
    unsafe { dispatch(false) }
}

pub(super) unsafe fn hw_event_irq(radio: &mut Radio, device: &mut Device<impl Handler>) {
    drv.reconfigured = false;
    let t0: u32 = cycles();
    hwd.isr_t0 = t0;
    core::ptr::write_volatile(
        &raw mut fm1_ble_bc.irqs,
        core::ptr::read_volatile::<u32>(&raw const fm1_ble_bc.irqs).wrapping_add(1),
    );
    fm1_ble_event_ack(radio, 0);

    if drv.state as i32 == HW_SCAN as i32 {
        if fm1_ble_rx_pending(radio, 0) != 0 {
            fm1_ble_rx_ack(radio, 0);
            fm1_ble_compiler_barrier();
            hw_rx_scan(radio, device);
        }
        if !drv.reconfigured {
            hw_scan_event(radio);
        }
        fm1_ble_event_tail(radio, 0);
        hw_isr_end(t0);
        return;
    }
    if drv.state as i32 == HW_INIT as i32 {
        if fm1_ble_rx_pending(radio, 0) != 0 {
            fm1_ble_rx_ack(radio, 0);
            fm1_ble_compiler_barrier();
            hw_rx_init();
        }
        hw_init_event(radio, device);
        fm1_ble_event_tail(radio, 0);
        hw_isr_end(t0);
        return;
    }
    if fm1_ble_rx_pending(radio, 0) != 0 {
        fm1_ble_rx_ack(radio, 0);
        hw_rx_service(radio, device);
    } else if drv.state as i32 == HW_ADV as i32 {
        hw_rx_adv_late(radio, device);
    } else if drv.state as i32 != HW_OFF as i32
        && core::ptr::read_volatile(
            &raw const bb_storage.0.block.cb.rxbufcntl[drv.rx_next as usize],
        ) as u32
            & 1u32
            != 0
    {
        hw_rx_service(radio, device);
    }
    hw_event_service(radio, device);
    fm1_ble_event_tail(radio, 0);
    hw_isr_end(t0);
}

pub(super) unsafe fn ble_hw_wl82_attach() {
    fm1_ble_irq_attach(2);
    fm1_ble_irqs_hold(1);
}

pub(super) unsafe fn ble_hw_wl82_start(radio: &mut Radio, t: *const ble_rf_trims) {
    let p: *mut u8 = &raw mut bb_storage.0.block.sw as *mut u8;
    let mut i: u32 = 0;
    hwd.base = cycles();
    hwd.us = 0;
    fm1_ble_step(FM1_BLE_STEP_RF_INIT);
    rfs_rf_up(
        &mut radio.clock,
        &raw const (*t).x106 as *const u8,
        &raw const (*t).x107 as *const u8,
        &raw const (*t).x108 as *const u8,
        &raw const (*t).x187 as *const u8,
    );
    fm1_ble_step(FM1_BLE_STEP_BB_INIT);
    i = 0;
    while i < (size_of::<[u16; 8]>() as u32).wrapping_div(2) {
        core::ptr::write_volatile(&raw mut bb_storage.0.block.inst[i as usize], 0u16);
        i = i.wrapping_add(1);
    }
    i = 0;
    while i < (size_of::<ble_bb>() as u32).wrapping_sub(size_of::<[u16; 8]>() as u32) {
        *p.offset(i as isize) = 0;
        i = i.wrapping_add(1);
    }
    rfs_le_ble(
        radio,
        &raw mut bb_storage.0.block as usize as u32,
        size_of::<ble_bb>() as u32,
    );
    drv.state = HW_OFF as u8;
}

#[test]
fn transmit_requires_a_complete_header_and_exact_payload() {
    assert_eq!(tx_parts(&[]), None);
    assert_eq!(tx_parts(&[1]), None);
    assert_eq!(tx_parts(&[1, 1]), None);
    assert_eq!(tx_parts(&[1, 0, 7]), None);
    assert_eq!(tx_parts(&[1, 0]), Some((1, 0, &[][..])));
    let full = [0xff; 257];
    assert_eq!(tx_parts(&full), Some((0xff, 255, &full[2..])));
}

#[test]
fn radio_clock_carries_submicrosecond_cycles_across_both_wraps() {
    // The first 23 cycles straddle TIMER4 wrap. The next cycle must
    // complete a microsecond even when the software counter wraps too.
    let base = u32::MAX - 11;
    let (start, us) = advance_clock(base, u32::MAX, 11);
    assert_eq!((start, us), (base, u32::MAX));
    let (start, us) = advance_clock(start, us, 12);
    assert_eq!((start, us), (12, 0));
    assert_eq!(advance_clock(start, us, 71), (60, 2));
}

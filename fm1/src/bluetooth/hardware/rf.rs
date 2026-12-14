// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Radio initialization and execution of the packed V15 program.

#![allow(unsafe_op_in_unsafe_fn)]

use super::calibration::{
    fm1_rf_cal_on, fm1_rf_cal_reg, fm1_rf_cal_scan, fm1_rf_cal_win, fm1_rfc, fm1_rfc_before_187,
    fm1_rfc_cal_att, fm1_rfc_is187, fm1_rfc_lut, fm1_rfc_scan_rc, fm1_rfc_scanned, fm1_rfc_trimmed,
    fm1_rfc_x187,
};
use super::registers::{fm1_delay_us, fm1_ticks};
use super::tables::{ble_rf_addr, ble_rf_fields, ble_rf_prog};
use super::{restore_interrupts, save_interrupts};
pub(super) const FM1_BLE_STEP_ADV_STARTED: u32 = 10;

#[derive(Copy, Clone)]
#[repr(C)]
pub(super) struct RadioTrace {
    pub(super) now: u32,
    pub(super) irqs: u32,
    pub(super) prev: u32,
    pub(super) prev_irqs: u32,
    pub(super) op: u32,
    pub(super) gop: u32,
    pub(super) addr: u32,
    pub(super) prev_op: u32,
    pub(super) prev_gop: u32,
    pub(super) prev_addr: u32,
    pub(super) stop: u32,
    pub(super) prev_stop: u32,
}
pub(super) const FM1_BLE_STEP_ADV_PROG: u32 = 9;
pub(super) const FM1_BLE_STEP_LINK_OPEN: u32 = 8;
pub(super) const FM1_BLE_STEP_LINK_STOP: u32 = 7;

#[derive(Copy, Clone)]
#[repr(C)]
pub(super) struct ble_rf_trims {
    pub(super) x106: [u8; 2],
    pub(super) x107: [u8; 7],
    pub(super) x108: [u8; 20],
    pub(super) x187: [u8; 68],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub(super) struct fm1_ble_rf_stat {
    pub(super) ops: u32,
    pub(super) bbp_timeouts: u32,
    pub(super) spi_timeouts: u32,
    pub(super) lut_words: u32,
    pub(super) trims: u32,
    pub(super) skipped: u32,
    pub(super) delay_us: u32,
    pub(super) sections: u32,
    pub(super) scan_result: u32,
    pub(super) group_op: u32,
    pub(super) ran: u8,
    pub(super) scan_found: u8,
    pub(super) scan_band: u8,
    pub(super) scan_steps: u8,
    pub(super) bad_op: u8,
    pub(super) burst: u8,
    pub(super) section: u8,
}
const FM1_BLE_STEP_SET_OFF: u32 = 13;
const FM1_BLE_STEP_RUNNING: u32 = 12;
const FM1_BLE_STEP_IRQS_ON: u32 = 11;
const FM1_BLE_STEP_ENABLE: u32 = 6;
const FM1_BLE_STEP_STARTED: u32 = 5;
pub(super) const FM1_BLE_STEP_BB_INIT: u32 = 4;
pub(super) const FM1_BLE_STEP_RF_INIT: u32 = 3;
const FM1_BLE_STEP_STACK_INIT: u32 = 2;
const FM1_BLE_STEP_SET_ON: u32 = 1;
const FM1_BLE_STEP_NONE: u32 = 0;

pub(super) static mut fm1_ble_bc: RadioTrace = RadioTrace {
    now: 0,
    irqs: 0,
    prev: 0,
    prev_irqs: 0,
    op: 0,
    gop: 0,
    addr: 0,
    prev_op: 0,
    prev_gop: 0,
    prev_addr: 0,
    stop: 0,
    prev_stop: 0,
};

static mut fm1_ble_step_at: [u32; 16] = [0; 16];

#[inline(always)]
pub(super) unsafe fn fm1_ble_step(step: u32) {
    core::ptr::write_volatile(
        &raw mut fm1_ble_bc.now,
        0xb1000000u32
            | (step & 0xffu32) << 16
            | core::ptr::read_volatile(&raw const fm1_ble_bc.now) & 0xffffu32,
    );
    if fm1_ble_step_at[(step & 15u32) as usize] == 0 {
        fm1_ble_step_at[(step & 15u32) as usize] =
            1u32.wrapping_add(fm1_ticks().wrapping_div(1000u32.wrapping_mul(24)));
    }
}

pub(super) static mut fm1_ble_rf_stat: fm1_ble_rf_stat = fm1_ble_rf_stat {
    ops: 0,
    bbp_timeouts: 0,
    spi_timeouts: 0,
    lut_words: 0,
    trims: 0,
    skipped: 0,
    delay_us: 0,
    sections: 0,
    scan_result: 0,
    group_op: 0,
    ran: 0,
    scan_found: 0,
    scan_band: 0,
    scan_steps: 0,
    bad_op: 0,
    burst: 0,
    section: 0,
};

pub(super) unsafe fn fm1_ble_rf_section(g: u32) {
    core::ptr::write_volatile(&raw mut fm1_ble_rf_stat.section, g as u8);
    fm1_ble_rf_stat.group_op = fm1_ble_rf_stat.ops;
    core::ptr::write_volatile(
        &raw mut fm1_ble_bc.now,
        core::ptr::read_volatile(&raw const fm1_ble_bc.now) & 0xffff0000u32
            | (fm1_ble_rf_stat.ops >> 8 & 0xffu32) << 8
            | g & 0xffu32,
    );
    fm1_ble_rf_stat.sections = fm1_ble_rf_stat.sections | 1u32 << (g & 31u32);
}

pub(super) unsafe fn fm1_bbp(reg: u32, data: u32, rd: u32) -> u32 {
    let c: u32 = 0x80000u32 | rd << 16 | reg << 8 | data;
    let mut i: u32 = 0;
    core::ptr::write_volatile(
        &raw mut fm1_ble_bc.addr,
        0xbb0000u32 | (reg & 0xffu32) << 8 | data & 0xffu32,
    );
    core::ptr::write_volatile(0x3101cu32 as *mut u32, c);
    core::ptr::write_volatile(0x3101cu32 as *mut u32, c | 1u32 << 17);
    i = 0;
    while i < 1000 && core::ptr::read_volatile(0x3101cu32 as *mut u32) & 1u32 << 17 != 0 {
        i = i.wrapping_add(1);
    }
    if i == 1000 {
        fm1_ble_rf_stat.bbp_timeouts = fm1_ble_rf_stat.bbp_timeouts.wrapping_add(1);
    }
    return core::ptr::read_volatile(0x3101cu32 as *mut u32) & 0xffu32;
}

pub(super) unsafe fn fm1_bbp_win_wr(w: u32, entry: u32, v: u32) {
    fm1_bbp(0xc9u32.wrapping_add(4u32.wrapping_mul(w)), entry, 0);
    fm1_bbp(0xcau32.wrapping_add(4u32.wrapping_mul(w)), v & 0xffu32, 0);
    fm1_bbp(0xc8u32.wrapping_add(4u32.wrapping_mul(w)), 1, 0);
}

pub(super) unsafe fn fm1_bbp_win_rd(w: u32, entry: u32) -> u32 {
    fm1_bbp(0xc9u32.wrapping_add(4u32.wrapping_mul(w)), entry, 0);
    fm1_bbp(0xc8u32.wrapping_add(4u32.wrapping_mul(w)), 2, 0);
    return fm1_bbp(0xcbu32.wrapping_add(4u32.wrapping_mul(w)), 0, 1);
}

unsafe fn fm1_rfspi(addr: u32, cmd: u32, data: u32) {
    let mut i: u32 = 0;
    core::ptr::write_volatile(
        &raw mut fm1_ble_bc.addr,
        0x5b0000u32 | (cmd & 0xfu32) << 8 | addr & 0xffu32,
    );
    i = 0;
    while i < 1000 && core::ptr::read_volatile(0x14028u32 as *mut u32) >> 20 & 7u32 != 0 {
        core::ptr::write_volatile(0x14034u32 as *mut u32, 0u32);
        i = i.wrapping_add(1);
    }
    if i == 1000 {
        fm1_ble_rf_stat.spi_timeouts = fm1_ble_rf_stat.spi_timeouts.wrapping_add(1);
    }
    core::ptr::write_volatile(0x1402cu32 as *mut u32, data);
    core::ptr::write_volatile(
        0x14028u32 as *mut u32,
        0x10000u32 | (addr & 0xffu32) << 8 | cmd & 0xfu32,
    );
    i = 0;
    while i < 5 {
        let fresh29 = 0x14028u32 as *mut u32;
        core::ptr::write_volatile(
            fresh29,
            core::ptr::read_volatile::<u32>(fresh29 as *const u32) | 0x10u32,
        );
        i = i.wrapping_add(1);
    }
    i = 0;
    while i < 5 {
        let fresh30 = 0x14028u32 as *mut u32;
        core::ptr::write_volatile(
            fresh30,
            core::ptr::read_volatile::<u32>(fresh30 as *const u32) & !0x10u32,
        );
        i = i.wrapping_add(1);
    }
}

unsafe fn fm1_ble_vco_scan(fine0: u32) {
    let mut lo: u32 = 0;
    let mut hi: u32 = 64u32.wrapping_sub(1);
    let mut b: u32 = 0;
    let mut r: u32 = 0;
    let mut i: u32 = 0;
    core::ptr::write_volatile(0x1193cu32 as *mut u32, fine0);
    fm1_ble_rf_stat.scan_found = 0;
    fm1_ble_rf_stat.scan_steps = 0;
    while lo <= hi {
        b = lo.wrapping_add(hi).wrapping_div(2);
        core::ptr::write_volatile(
            0x11938u32 as *mut u32,
            core::ptr::read_volatile(0x11938u32 as *mut u32) & !(0x7fu32 << 19) | b << 19,
        );
        let fresh62 = 0x11938u32 as *mut u32;
        core::ptr::write_volatile(
            fresh62,
            core::ptr::read_volatile::<u32>(fresh62 as *const u32) & !(1u32 << 16),
        );
        let fresh63 = 0x11938u32 as *mut u32;
        core::ptr::write_volatile(
            fresh63,
            core::ptr::read_volatile::<u32>(fresh63 as *const u32) & !(1u32 << 18),
        );
        let fresh64 = 0x11934u32 as *mut u32;
        core::ptr::write_volatile(
            fresh64,
            core::ptr::read_volatile::<u32>(fresh64 as *const u32) & !(1u32 << 24),
        );
        fm1_delay_us(2);
        let fresh65 = 0x11938u32 as *mut u32;
        core::ptr::write_volatile(
            fresh65,
            core::ptr::read_volatile::<u32>(fresh65 as *const u32) | 1u32 << 16,
        );
        fm1_delay_us(2);
        let fresh66 = 0x11934u32 as *mut u32;
        core::ptr::write_volatile(
            fresh66,
            core::ptr::read_volatile::<u32>(fresh66 as *const u32) | 1u32 << 24,
        );
        let fresh67 = 0x11938u32 as *mut u32;
        core::ptr::write_volatile(
            fresh67,
            core::ptr::read_volatile::<u32>(fresh67 as *const u32) | 1u32 << 18,
        );
        fm1_delay_us(50);
        let fresh68 = 0x11968u32 as *mut u32;
        core::ptr::write_volatile(
            fresh68,
            core::ptr::read_volatile::<u32>(fresh68 as *const u32) | 1u32 << 28,
        );
        i = 0;
        while i < 8 {
            core::ptr::write_volatile(0x11978u32 as *mut u32, 1u32);
            i = i.wrapping_add(1);
        }
        core::ptr::write_volatile(0x11978u32 as *mut u32, 0u32);
        r = core::ptr::read_volatile(0x11978u32 as *mut u32);
        fm1_ble_rf_stat.scan_steps = fm1_ble_rf_stat.scan_steps.wrapping_add(1);
        fm1_ble_rf_stat.scan_result = r;
        fm1_ble_rf_stat.scan_band = b as u8;
        if r & 1u32 << 17 != 0 {
            lo = b.wrapping_add(1);
        } else if r & 1u32 << 18 != 0 {
            if b == 0 {
                break;
            }
            hi = b.wrapping_sub(1);
        } else {
            fm1_ble_rf_stat.scan_found = 1;
            break;
        }
    }
}

unsafe fn fm1_rf_field(v: u32, f: u32, rec: *const *const u8) -> u32 {
    let d: *const u8 =
        (&raw const ble_rf_fields as *const u8).offset(4u32.wrapping_mul(f) as isize);
    let x: u32 = *(*rec.offset((*d as u32 & 3u32) as isize)).offset(*d.offset(1) as isize) as u32;
    let s: u32 = *d.offset(2) as u32;
    let w: u32 = *d.offset(3) as u32 & 0x7fu32;
    let mut m: u32 = 0;
    if *d.offset(3) as u32 & 0x80u32 != 0 {
        return if x != 0 { x } else { v };
    }
    m = (1u32 << w).wrapping_sub(1) << s;
    return v & !m | x << s & m;
}

unsafe fn fm1_rf_u32(p: *const u8) -> u32 {
    return (*p as i32 | (*p.offset(1) as i32) << 8) as u32
        | (*p.offset(2) as u32) << 16
        | (*p.offset(3) as u32) << 24;
}

#[cfg_attr(fm1, unsafe(link_section = ".data.fm1_rf_burst"))]
#[inline(never)]
unsafe fn fm1_rf_burst_run(a: *const u32, v: *const u32, n: u32) {
    let mut i: u32 = 0;
    i = 0;
    while i < n {
        core::ptr::write_volatile(&raw mut fm1_ble_bc.gop, i.wrapping_add(1));
        core::ptr::write_volatile(&raw mut fm1_ble_bc.addr, *a.offset(i as isize));
        core::ptr::write_volatile(
            *a.offset(i as isize) as usize as *mut u32,
            *v.offset(i as isize),
        );
        i = i.wrapping_add(1);
    }
}

unsafe fn fm1_ble_rf_burst(pc: u32, end: u32, rec: *const *const u8) -> u32 {
    let p: *const u8 = &raw const ble_rf_prog as *const u8;
    let mut a: [u32; 32] = [0; 32];
    let mut v: [u32; 32] = [0; 32];
    let mut n: u32 = 0;
    let mut ops: u32 = 0;
    let mut trims: u32 = 0;
    let mut q: u32 = pc;
    let mut i: u32 = 0;
    let mut ie: u32 = 0;
    let run: Option<unsafe fn(*const u32, *const u32, u32)> = Some(fm1_rf_burst_run);
    let mut trim: [u8; 8] = [0; 8];
    let mut nt: u8 = 0;
    while q < end && *p.offset(q as isize) as u32 != 0x90 {
        if (*p.offset(q as isize) as u32) < 0x80 {
            if n == 32
                || q.wrapping_add(5) > end
                || ble_rf_addr[*p.offset(q as isize) as usize] == 0x11900
            {
                return pc;
            }
            a[n as usize] = ble_rf_addr[*p.offset(q as isize) as usize];
            v[n as usize] = fm1_rf_u32(p.offset(q as isize).offset(1));
            i = 0;
            while i < nt as u32 {
                v[n as usize] = fm1_rf_field(v[n as usize], trim[i as usize] as u32, rec);
                i = i.wrapping_add(1);
            }
            n = n.wrapping_add(1);
            nt = 0;
            q = q.wrapping_add(5);
        } else if *p.offset(q as isize) as u32 == 0x8b
            && q.wrapping_add(3) <= end
            && (nt as usize) < size_of::<[u8; 8]>()
            && (*p.offset(q.wrapping_add(1) as isize) as u32) < 52
        {
            let fresh69 = nt;
            nt = nt.wrapping_add(1);
            trim[fresh69 as usize] = *p.offset(q.wrapping_add(1) as isize);
            trims = trims.wrapping_add(1);
            q = q.wrapping_add(3);
        } else {
            return pc;
        }
        ops = ops.wrapping_add(1);
    }
    if nt != 0 {
        return pc;
    }
    core::ptr::write_volatile(&raw mut fm1_ble_bc.op, fm1_ble_rf_stat.ops.wrapping_add(1));
    ie = save_interrupts();
    core::ptr::read_volatile(&raw const run).expect("non-null function pointer")(
        &raw mut a as *mut u32,
        &raw mut v as *mut u32,
        n,
    );
    restore_interrupts(ie);
    fm1_ble_rf_stat.ops = fm1_ble_rf_stat.ops.wrapping_add(ops);
    fm1_ble_rf_stat.trims = fm1_ble_rf_stat.trims.wrapping_add(trims);
    fm1_ble_rf_stat.burst = n as u8;
    return q;
}

unsafe fn fm1_ble_rf_tick() {
    fm1_ble_rf_stat.ops = fm1_ble_rf_stat.ops.wrapping_add(1);
    core::ptr::write_volatile(&raw mut fm1_ble_bc.op, fm1_ble_rf_stat.ops);
    core::ptr::write_volatile(
        &raw mut fm1_ble_bc.gop,
        fm1_ble_rf_stat.ops.wrapping_sub(fm1_ble_rf_stat.group_op),
    );
}

unsafe fn fm1_ble_rf_lut2(p: *const u8) -> u32 {
    let n: u32 = (*p.offset(4) as u32).wrapping_add(1);
    let na: u32 = *p.offset(5) as u32;
    let mut wa: u32 = 0;
    let mut wb: u32 = 0;
    let mut i: u32 = 0;
    let da: *const u8 = p.offset(7);
    let db: *const u8 = da.offset(4u32.wrapping_mul(na) as isize);
    let ix: *const u8 = db.offset(4u32.wrapping_mul(*p.offset(6) as u32) as isize);
    i = 0;
    while i < n {
        if i != 0 {
            fm1_ble_rf_tick();
        }
        wa = wa.wrapping_add(fm1_rf_u32(da.offset(
            4u32.wrapping_mul(*ix.offset(2u32.wrapping_mul(i) as isize) as u32) as isize,
        )));
        fm1_rfspi(
            (*p.offset(3) as u32).wrapping_add(i),
            *p.offset(1) as u32,
            fm1_rfc_lut(
                (*p.offset(3) as u32).wrapping_add(i),
                *p.offset(1) as u32,
                wa,
            ),
        );
        fm1_ble_rf_tick();
        wb = wb.wrapping_add(fm1_rf_u32(db.offset(
            4u32.wrapping_mul(*ix.offset(2u32.wrapping_mul(i).wrapping_add(1) as isize) as u32)
                as isize,
        )));
        fm1_rfspi(
            (*p.offset(3) as u32).wrapping_add(i),
            *p.offset(2) as u32,
            fm1_rfc_lut(
                (*p.offset(3) as u32).wrapping_add(i),
                *p.offset(2) as u32,
                wb,
            ),
        );
        i = i.wrapping_add(1);
    }
    fm1_ble_rf_stat.lut_words = fm1_ble_rf_stat.lut_words.wrapping_add(2u32.wrapping_mul(n));
    return ix.offset(2u32.wrapping_mul(n) as isize).offset_from(p) as u32;
}

unsafe fn fm1_ble_rf_wwg(p: *const u8) -> u32 {
    let n: u32 = *p.offset(2) as u32;
    let r: u32 = *p.offset(3u32.wrapping_add(n) as isize) as u32;
    let mut k: u32 = 0;
    let mut j: u32 = 0;
    let mut v: *const u8 = p.offset(4).offset(n as isize);
    k = 0;
    while k < r {
        j = 0;
        while j < n {
            if k | j != 0 {
                fm1_ble_rf_tick();
            }
            let fresh70 = v;
            v = v.offset(1);
            fm1_bbp_win_wr(
                *p.offset(1) as u32 & 3u32,
                *p.offset(3u32.wrapping_add(j) as isize) as u32,
                *fresh70 as u32,
            );
            j = j.wrapping_add(1);
        }
        k = k.wrapping_add(1);
    }
    return v.offset_from(p) as u32;
}

unsafe fn fm1_ble_rf_exec(mut pc: u32, end: u32, rec: *const *const u8, depth: i32) {
    let p: *const u8 = &raw const ble_rf_prog as *const u8;
    let mut trim: [u8; 8] = [0; 8];
    let mut rmw: u8 = 0;
    let mut nt: u8 = 0;
    let mut last: u32 = 0;
    let mut v: u32 = 0;
    let mut a: u32 = 0;
    let mut i: u32 = 0;
    let mut n: u32 = 0;
    while pc < end {
        let op: u32 = *p.offset(pc as isize) as u32;
        fm1_ble_rf_tick();
        if op < 0x80 {
            a = ble_rf_addr[op as usize];
            v = fm1_rf_u32(p.offset(pc as isize).offset(1));
            core::ptr::write_volatile(&raw mut fm1_ble_bc.addr, a);
            if a == 0x11900 {
                v = v & !(1u32 << 14)
                    | core::ptr::read_volatile(a as usize as *mut u32) & 1u32 << 14;
            }
            if fm1_rf_cal_on != 0 && fm1_rfc_is187(&raw mut trim as *mut u8, nt as u32) != 0 {
                fm1_rfc_before_187();
                i = 0;
                while i < nt as u32 {
                    if ble_rf_fields[4u32.wrapping_mul(trim[i as usize] as u32) as usize] as u32
                        & 3u32
                        != 3
                    {
                        v = fm1_rf_field(v, trim[i as usize] as u32, rec);
                    }
                    i = i.wrapping_add(1);
                }
                v = fm1_rf_cal_reg(a, v, &raw mut fm1_rfc_x187 as *const u8);
            } else {
                i = 0;
                while i < nt as u32 {
                    v = fm1_rf_field(v, trim[i as usize] as u32, rec);
                    i = i.wrapping_add(1);
                }
            }
            if fm1_rf_cal_on != 0
                && fm1_rfc_scanned != 0
                && a == 0x11938u32 as *mut u32 as usize as u32
            {
                v = v & !(0x7fu32 << 19) | (fm1_rfc.bank121 as u32) << 19;
            }
            core::ptr::write_volatile(a as usize as *mut u32, v);
            rmw = 0;
            nt = rmw;
            pc = pc.wrapping_add(5);
        } else if op & 0xfcu32 == 0x80 {
            v = if rmw != 0 {
                last
            } else {
                *p.offset(pc.wrapping_add(2) as isize) as u32
            };
            if fm1_rf_cal_on != 0 && fm1_rfc_is187(&raw mut trim as *mut u8, nt as u32) != 0 {
                fm1_rfc_before_187();
                i = 0;
                while i < nt as u32 {
                    if ble_rf_fields[4u32.wrapping_mul(trim[i as usize] as u32) as usize] as u32
                        & 3u32
                        != 3
                    {
                        v = fm1_rf_field(v, trim[i as usize] as u32, rec);
                    }
                    i = i.wrapping_add(1);
                }
                v = fm1_rf_cal_win(
                    op & 3u32,
                    *p.offset(pc.wrapping_add(1) as isize) as u32,
                    v,
                    &raw mut fm1_rfc_x187 as *const u8,
                );
            } else {
                i = 0;
                while i < nt as u32 {
                    v = fm1_rf_field(v, trim[i as usize] as u32, rec);
                    i = i.wrapping_add(1);
                }
            }
            fm1_bbp_win_wr(op & 3u32, *p.offset(pc.wrapping_add(1) as isize) as u32, v);
            rmw = 0;
            nt = rmw;
            pc = pc.wrapping_add(3);
        } else if op & 0xfcu32 == 0x84 {
            last = fm1_bbp_win_rd(op & 3u32, *p.offset(pc.wrapping_add(1) as isize) as u32);
            pc = pc.wrapping_add(2);
        } else if op == 0x88 {
            fm1_bbp(
                *p.offset(pc.wrapping_add(1) as isize) as u32,
                *p.offset(pc.wrapping_add(2) as isize) as u32,
                0,
            );
            pc = pc.wrapping_add(3);
        } else if op == 0x89 {
            last = fm1_bbp(*p.offset(pc.wrapping_add(1) as isize) as u32, 0, 1);
            pc = pc.wrapping_add(2);
        } else if op == 0x8a {
            n = *p.offset(pc.wrapping_add(3) as isize) as u32;
            i = 0;
            while i < n {
                fm1_rfspi(
                    (*p.offset(pc.wrapping_add(2) as isize) as u32).wrapping_add(i),
                    *p.offset(pc.wrapping_add(1) as isize) as u32,
                    fm1_rfc_lut(
                        (*p.offset(pc.wrapping_add(2) as isize) as u32).wrapping_add(i),
                        *p.offset(pc.wrapping_add(1) as isize) as u32,
                        fm1_rf_u32(
                            p.offset(pc as isize)
                                .offset(4)
                                .offset(4u32.wrapping_mul(i) as isize),
                        ),
                    ),
                );
                i = i.wrapping_add(1);
            }
            fm1_ble_rf_stat.lut_words = fm1_ble_rf_stat.lut_words.wrapping_add(n);
            pc = pc.wrapping_add(4u32.wrapping_add(4u32.wrapping_mul(n)));
        } else if op == 0x8b {
            if (nt as usize) < size_of::<[u8; 8]>()
                && (*p.offset(pc.wrapping_add(1) as isize) as u32) < 52
            {
                let fresh71 = nt;
                nt = nt.wrapping_add(1);
                trim[fresh71 as usize] = *p.offset(pc.wrapping_add(1) as isize);
            } else {
                fm1_ble_rf_stat.bad_op = op as u8;
            }
            rmw = (rmw as u32 | *p.offset(pc.wrapping_add(2) as isize) as u32 & 1u32) as u8;
            fm1_ble_rf_stat.trims = fm1_ble_rf_stat.trims.wrapping_add(1);
            pc = pc.wrapping_add(3);
        } else if op == 0x8c {
            n = (*p.offset(pc.wrapping_add(1) as isize) as i32
                | (*p.offset(pc.wrapping_add(2) as isize) as i32) << 8) as u32;
            fm1_delay_us(n);
            fm1_ble_rf_stat.delay_us = fm1_ble_rf_stat.delay_us.wrapping_add(n);
            pc = pc.wrapping_add(3);
        } else if op == 0x8d {
            if fm1_rf_cal_on != 0 {
                fm1_rfc_scan_rc = fm1_rf_cal_scan(&raw mut fm1_rfc);
                fm1_rfc_scanned = 1;
            } else {
                fm1_ble_vco_scan(fm1_rf_u32(p.offset(pc as isize).offset(1)));
            }
            pc = pc.wrapping_add(5);
        } else if op == 0x8e {
            a = (*p.offset(pc.wrapping_add(1) as isize) as i32
                | (*p.offset(pc.wrapping_add(2) as isize) as i32) << 8) as u32;
            n = (*p.offset(pc.wrapping_add(3) as isize) as i32
                | (*p.offset(pc.wrapping_add(4) as isize) as i32) << 8) as u32;
            if depth == 0 && a.wrapping_add(n) <= size_of::<[u8; 5795]>() as u32 {
                fm1_ble_rf_exec(a, a.wrapping_add(n), rec, 1);
            } else {
                fm1_ble_rf_stat.bad_op = op as u8;
            }
            pc = pc.wrapping_add(5);
        } else if op == 0x8f {
            fm1_ble_rf_stat.skipped = fm1_ble_rf_stat.skipped.wrapping_add(
                (*p.offset(pc.wrapping_add(1) as isize) as i32
                    | (*p.offset(pc.wrapping_add(2) as isize) as i32) << 8) as u32,
            );
            pc = pc.wrapping_add(3);
        } else if op == 0x91 {
            pc = pc.wrapping_add(fm1_ble_rf_lut2(p.offset(pc as isize)));
        } else if op == 0x92 {
            pc = pc.wrapping_add(fm1_ble_rf_wwg(p.offset(pc as isize)));
            rmw = 0;
            nt = rmw;
        } else if op == 0x90 {
            fm1_ble_rf_section(*p.offset(pc.wrapping_add(1) as isize) as u32);
            pc = pc.wrapping_add(2);
            if (*p.offset(pc.wrapping_sub(1) as isize) as u32) < 32
                && 1u32 << 5 >> *p.offset(pc.wrapping_sub(1) as isize) as i32 & 1u32 != 0
            {
                pc = fm1_ble_rf_burst(pc, end, rec);
            }
        } else {
            if op != 0xff {
                fm1_ble_rf_stat.bad_op = op as u8;
            }
            return;
        }
    }
}

pub(super) unsafe fn fm1_ble_rf_run(
    x106: *const u8,
    x107: *const u8,
    x108: *const u8,
    x187: *const u8,
) {
    let rec: [*const u8; 4] = [x106, x107, x108, x187];
    fm1_ble_rf_exec(
        0,
        size_of::<[u8; 5795]>() as u32,
        &raw const rec as *const *const u8,
        0,
    );
    if fm1_rf_cal_on != 0 && fm1_rfc_trimmed != 0 {
        fm1_rfc_cal_att(0);
    }
    fm1_ble_rf_stat.ran = 1;
}

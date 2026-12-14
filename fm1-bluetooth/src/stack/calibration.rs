// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Radio calibration and trim records from felucca-bsp's fm1_rf_cal.h.

use super::registers::{fm1_delay_us, fm1_ticks};
use super::rf::{fm1_bbp, fm1_bbp_win_rd, fm1_bbp_win_wr, fm1_ble_rf_stat};
use super::tables::ble_rf_fields;
const FM1_RF_CAL_E_RXDC: i32 = -5;
const FM1_RF_CAL_E_TXIQ: i32 = -4;
const FM1_RF_CAL_E_TXLO: i32 = -3;
const FM1_RF_CAL_E_FILTER: i32 = -2;
const FM1_RF_CAL_E_MIDBANK: i32 = -1;
const FM1_RF_CAL_OK: i32 = 0;

#[derive(Copy, Clone)]
#[repr(C)]
pub(super) struct fm1_rf_cal {
    limit: [u8; 48],
    top: u8,
    mid: u8,
    mid_found: u8,
    pub(super) bank121: u8,
    flt: [u8; 3],
    txlo_i: u8,
    txlo_q: u8,
    abort: u8,
    rx_dc: [[u16; 2]; 4],
    tx: [i32; 6],
    us_scan: u32,
    us_filter: u32,
    us_txlo: u32,
    us_txiq: u32,
    us_rxdc: u32,
    us_total: u32,
    to_filter: u32,
    to_dem: u32,
    bbp_timeouts: u32,
    dem_reads: u32,
    err: i32,
}
const FM1_RFC_F_RXC: u32 = 5;
const FM1_RFC_F_TXC: u32 = 4;
const FM1_RFC_F_T: u32 = 3;
const FM1_RFC_F_R: u32 = 2;
const FM1_RFC_F_RX: u32 = 1;
const FM1_RFC_F_A: u32 = 0;
const FM1_RFC_TX_QDC: u32 = 5;
const FM1_RFC_TX_IDC: u32 = 4;
const FM1_RFC_TX_QP: u32 = 3;
const FM1_RFC_TX_QG: u32 = 2;
const FM1_RFC_TX_IP: u32 = 1;
const FM1_RFC_TX_IG: u32 = 0;

unsafe fn fm1_rfc_rmw(a: u32, mask: u32, v: u32) {
    core::ptr::write_volatile(
        a as usize as *mut u32,
        core::ptr::read_volatile(a as usize as *mut u32) & !mask | v & mask,
    );
}

unsafe fn fm1_rfc_bit(a: u32, bit: u32, on: u32) {
    fm1_rfc_rmw(a, 1u32 << bit, (on & 1u32) << bit);
}

unsafe fn fm1_rfc_us_since(t0: u32) -> u32 {
    return fm1_ticks().wrapping_sub(t0).wrapping_div(24);
}

unsafe fn fm1_rfc_u32(p: *const u8) -> u32 {
    return (*p as i32 | (*p.offset(1) as i32) << 8) as u32
        | (*p.offset(2) as u32) << 16
        | (*p.offset(3) as u32) << 24;
}

unsafe fn fm1_rfc_put32(p: *mut u8, v: u32) {
    *p = v as u8;
    *p.offset(1) = (v >> 8) as u8;
    *p.offset(2) = (v >> 16) as u8;
    *p.offset(3) = (v >> 24) as u8;
}

unsafe fn fm1_rfc_sext10(mut v: u32) -> i32 {
    v = v & 0x3ffu32;
    return if v & 0x200u32 != 0 {
        v as i32 - 0x400i32
    } else {
        v as i32
    };
}

unsafe fn fm1_rfc_get(sel: u32) -> u32 {
    let mut i: u32 = 0;
    core::ptr::write_volatile(
        0x11968usize as *mut u32,
        core::ptr::read_volatile(0x11968usize as *mut u32) & 0xfffffffu32 | sel << 28,
    );
    i = 0;
    while i < 8 {
        core::ptr::write_volatile(0x11978usize as *mut u32, 1u32);
        i = i.wrapping_add(1);
    }
    core::ptr::write_volatile(0x11978usize as *mut u32, 0u32);
    return core::ptr::read_volatile(0x11978usize as *mut u32);
}

static mut fm1_rfc_en_tab: [u16; 29] = [
    ((0u32 >> 2i32) << 8i32 | (23i32 << 3i32) as u32 | FM1_RFC_F_A) as u16,
    ((0x4u32 >> 2i32) << 8i32 | (15i32 << 3i32) as u32 | FM1_RFC_F_RX) as u16,
    ((0xcu32 >> 2i32) << 8i32 | (4i32 << 3i32) as u32 | FM1_RFC_F_R) as u16,
    ((0xcu32 >> 2i32) << 8i32 | (5i32 << 3i32) as u32 | FM1_RFC_F_R) as u16,
    ((0xcu32 >> 2i32) << 8i32 | (20i32 << 3i32) as u32 | FM1_RFC_F_R) as u16,
    ((0x10u32 >> 2i32) << 8i32 | (12i32 << 3i32) as u32 | FM1_RFC_F_A) as u16,
    ((0x10u32 >> 2i32) << 8i32 | (27i32 << 3i32) as u32 | FM1_RFC_F_A) as u16,
    ((0x14u32 >> 2i32) << 8i32 | (11i32 << 3i32) as u32 | FM1_RFC_F_A) as u16,
    ((0x14u32 >> 2i32) << 8i32 | (18i32 << 3i32) as u32 | FM1_RFC_F_A) as u16,
    ((0x18u32 >> 2i32) << 8i32 | (0i32 << 3i32) as u32 | FM1_RFC_F_A) as u16,
    ((0x18u32 >> 2i32) << 8i32 | (1i32 << 3i32) as u32 | FM1_RFC_F_A) as u16,
    ((0x14u32 >> 2i32) << 8i32 | (26i32 << 3i32) as u32 | FM1_RFC_F_A) as u16,
    ((0x8u32 >> 2i32) << 8i32 | (6i32 << 3i32) as u32 | FM1_RFC_F_T) as u16,
    ((0x18u32 >> 2i32) << 8i32 | (19i32 << 3i32) as u32 | FM1_RFC_F_T) as u16,
    ((0x1cu32 >> 2i32) << 8i32 | (0i32 << 3i32) as u32 | FM1_RFC_F_T) as u16,
    ((0x1cu32 >> 2i32) << 8i32 | (4i32 << 3i32) as u32 | FM1_RFC_F_T) as u16,
    ((0x20u32 >> 2i32) << 8i32 | (9i32 << 3i32) as u32 | FM1_RFC_F_T) as u16,
    ((0x24u32 >> 2i32) << 8i32 | (5i32 << 3i32) as u32 | FM1_RFC_F_T) as u16,
    ((0x24u32 >> 2i32) << 8i32 | (7i32 << 3i32) as u32 | FM1_RFC_F_T) as u16,
    ((0x24u32 >> 2i32) << 8i32 | (8i32 << 3i32) as u32 | FM1_RFC_F_T) as u16,
    ((0x24u32 >> 2i32) << 8i32 | (27i32 << 3i32) as u32 | FM1_RFC_F_T) as u16,
    ((0x28u32 >> 2i32) << 8i32 | (12i32 << 3i32) as u32 | FM1_RFC_F_T) as u16,
    ((0x28u32 >> 2i32) << 8i32 | (26i32 << 3i32) as u32 | FM1_RFC_F_T) as u16,
    ((0x38u32 >> 2i32) << 8i32 | (26i32 << 3i32) as u32 | FM1_RFC_F_R) as u16,
    ((0x38u32 >> 2i32) << 8i32 | (27i32 << 3i32) as u32 | FM1_RFC_F_T) as u16,
    ((0x10u32 >> 2i32) << 8i32 | (13i32 << 3i32) as u32 | FM1_RFC_F_TXC) as u16,
    ((0x2cu32 >> 2i32) << 8i32 | (14i32 << 3i32) as u32 | FM1_RFC_F_TXC) as u16,
    ((0x2cu32 >> 2i32) << 8i32 | (11i32 << 3i32) as u32 | FM1_RFC_F_RXC) as u16,
    ((0x8u32 >> 2i32) << 8i32 | (29i32 << 3i32) as u32 | FM1_RFC_F_RXC) as u16,
];

unsafe fn fm1_rfc_en_set(mode: u32) {
    let rx: u32 = (mode == 0 || mode > 5) as u32;
    let tx: u32 = (mode == 1) as u32;
    let txc: u32 = (mode == 2) as u32;
    let rxc: u32 = (mode == 3) as u32;
    let rxdc: u32 = (mode == 4) as u32;
    let mut i: u32 = 0;
    let mut e: u32 = 0;
    let mut f: [u32; 6] = [0; 6];
    f[FM1_RFC_F_A as usize] = rxc | rx | txc | rxdc;
    f[FM1_RFC_F_RX as usize] = rx;
    f[FM1_RFC_F_R as usize] = rxc | rx | rxdc;
    f[FM1_RFC_F_T as usize] = rxc | tx | txc;
    f[FM1_RFC_F_TXC as usize] = txc;
    f[FM1_RFC_F_RXC as usize] = rxc;
    i = 0;
    while i < (size_of::<[u16; 29]>() as u32).wrapping_div(size_of::<u16>() as u32) {
        e = fm1_rfc_en_tab[i as usize] as u32;
        fm1_rfc_bit(
            0x11900u32.wrapping_add(4u32.wrapping_mul(e >> 8)),
            e >> 3 & 31u32,
            f[(e & 7u32) as usize],
        );
        i = i.wrapping_add(1);
    }
}

static mut fm1_rfc_vga: [[u8; 4]; 42] = [
    [1, 0, 0x10, 0],
    [1, 0, 0x11, 0],
    [1, 0, 0x12, 0],
    [1, 0, 0x13, 0],
    [1, 0, 0x14, 0],
    [1, 0, 0x15, 0],
    [1, 0, 0x20, 1],
    [1, 0, 0x21, 1],
    [1, 0, 0x22, 1],
    [1, 0, 0x23, 1],
    [1, 0, 0x24, 1],
    [1, 0, 0x25, 1],
    [1, 1, 0x20, 2],
    [1, 1, 0x21, 2],
    [1, 1, 0x22, 2],
    [1, 1, 0x23, 2],
    [1, 1, 0x24, 2],
    [1, 1, 0x25, 2],
    [2, 1, 0x20, 3],
    [2, 1, 0x21, 3],
    [2, 1, 0x22, 3],
    [2, 1, 0x23, 3],
    [2, 1, 0x24, 3],
    [2, 1, 0x25, 3],
    [2, 1, 0x40, 4],
    [2, 1, 0x41, 4],
    [2, 1, 0x42, 4],
    [2, 1, 0x43, 4],
    [2, 1, 0x44, 4],
    [2, 1, 0x45, 4],
    [2, 2, 0x40, 5],
    [2, 2, 0x41, 5],
    [2, 2, 0x42, 5],
    [2, 2, 0x43, 5],
    [2, 2, 0x44, 5],
    [2, 2, 0x45, 5],
    [4, 2, 0x40, 6],
    [4, 2, 0x41, 6],
    [4, 2, 0x42, 6],
    [4, 2, 0x43, 6],
    [4, 2, 0x44, 6],
    [4, 2, 0x45, 6],
];

unsafe fn fm1_rfc_vga_gain(g: u32) {
    let v: *const u8 = &raw const *(&raw const fm1_rfc_vga as *const [u8; 4])
        .offset((if g < 42 { g } else { 41u32 }) as isize) as *const u8;
    fm1_rfc_bit(0x11910, 22, *v as u32);
    fm1_rfc_bit(0x11910, 23, (*v as i32 >> 1) as u32);
    fm1_rfc_bit(0x11910, 24, (*v as i32 >> 2) as u32);
    fm1_rfc_bit(0x11910, 25, *v.offset(1) as u32);
    fm1_rfc_bit(0x11910, 26, (*v.offset(1) as i32 >> 1) as u32);
    fm1_rfc_rmw(0x11914, 7u32 << 15, (*v.offset(2) as u32) << 15);
    fm1_rfc_bit(0x11914, 12, (*v.offset(2) as i32 >> 4) as u32);
    fm1_rfc_bit(0x11914, 13, (*v.offset(2) as i32 >> 5) as u32);
    fm1_rfc_bit(0x11914, 14, (*v.offset(2) as i32 >> 6) as u32);
    fm1_rfc_rmw(0x11914, 7u32 << 5, (*v.offset(3) as u32) << 5);
}

unsafe fn fm1_rfc_hp_open() {
    fm1_rfc_rmw(0x11914, 7, 1);
    let fresh31 = 0x11914usize as *mut u32;
    core::ptr::write_volatile(
        fresh31,
        core::ptr::read_volatile::<u32>(fresh31 as *const u32) | 1u32 << 3,
    );
    let fresh32 = 0x11914usize as *mut u32;
    core::ptr::write_volatile(
        fresh32,
        core::ptr::read_volatile::<u32>(fresh32 as *const u32) | 1u32 << 4,
    );
}

unsafe fn fm1_rfc_hp_close() {
    let fresh33 = 0x11914usize as *mut u32;
    core::ptr::write_volatile(
        fresh33,
        core::ptr::read_volatile::<u32>(fresh33 as *const u32) & !7u32,
    );
    let fresh34 = 0x11914usize as *mut u32;
    core::ptr::write_volatile(
        fresh34,
        core::ptr::read_volatile::<u32>(fresh34 as *const u32) & !(1u32 << 3),
    );
    let fresh35 = 0x11914usize as *mut u32;
    core::ptr::write_volatile(
        fresh35,
        core::ptr::read_volatile::<u32>(fresh35 as *const u32) & !(1u32 << 4),
    );
}

pub(super) unsafe fn fm1_rfc_cal_att(t: u32) {
    let fresh36 = 0x11920usize as *mut u32;
    core::ptr::write_volatile(
        fresh36,
        core::ptr::read_volatile::<u32>(fresh36 as *const u32) & !(1u32 << 20),
    );
    let fresh37 = 0x11920usize as *mut u32;
    core::ptr::write_volatile(
        fresh37,
        core::ptr::read_volatile::<u32>(fresh37 as *const u32) | 1u32 << 21,
    );
    if t == 1 {
        let fresh38 = 0x11920usize as *mut u32;
        core::ptr::write_volatile(
            fresh38,
            core::ptr::read_volatile::<u32>(fresh38 as *const u32) & !(1u32 << 22),
        );
        let fresh39 = 0x11920usize as *mut u32;
        core::ptr::write_volatile(
            fresh39,
            core::ptr::read_volatile::<u32>(fresh39 as *const u32) | 1u32 << 23,
        );
    } else {
        let fresh40 = 0x11920usize as *mut u32;
        core::ptr::write_volatile(
            fresh40,
            core::ptr::read_volatile::<u32>(fresh40 as *const u32) | 1u32 << 22,
        );
        let fresh41 = 0x11920usize as *mut u32;
        core::ptr::write_volatile(
            fresh41,
            core::ptr::read_volatile::<u32>(fresh41 as *const u32) & !(1u32 << 23),
        );
    }
    fm1_rfc_rmw(0x11924, 7u32 << 28, 5u32 << 28);
    let fresh42 = 0x11928usize as *mut u32;
    core::ptr::write_volatile(
        fresh42,
        core::ptr::read_volatile::<u32>(fresh42 as *const u32) | 3u32 << 13,
    );
    fm1_rfc_rmw(
        0x11928,
        3u32 << 27,
        (if t == 1 { 3u32 } else { 1u32 }) << 27,
    );
    fm1_rfc_rmw(0x11910, 0xfu32 << 8, 9u32 << 8);
}

unsafe fn fm1_rfc_fbds(fbds: u32) {
    fm1_rfc_rmw(0x1193c, 0xffu32 << 5, fbds << 5);
}

unsafe fn fm1_rfc_cap(cap: u32) {
    fm1_rfc_rmw(0x11938, 0x7fu32 << 19, (cap & 0x7fu32) << 19);
}

unsafe fn fm1_rfc_rn_en() {
    let fresh43 = 0x11938usize as *mut u32;
    core::ptr::write_volatile(
        fresh43,
        core::ptr::read_volatile::<u32>(fresh43 as *const u32) & !(1u32 << 16),
    );
    let fresh44 = 0x11938usize as *mut u32;
    core::ptr::write_volatile(
        fresh44,
        core::ptr::read_volatile::<u32>(fresh44 as *const u32) & !(1u32 << 18),
    );
    let fresh45 = 0x11934usize as *mut u32;
    core::ptr::write_volatile(
        fresh45,
        core::ptr::read_volatile::<u32>(fresh45 as *const u32) & !(1u32 << 24),
    );
    fm1_delay_us(5);
    let fresh46 = 0x11938usize as *mut u32;
    core::ptr::write_volatile(
        fresh46,
        core::ptr::read_volatile::<u32>(fresh46 as *const u32) | 1u32 << 16,
    );
    fm1_delay_us(5);
    let fresh47 = 0x11934usize as *mut u32;
    core::ptr::write_volatile(
        fresh47,
        core::ptr::read_volatile::<u32>(fresh47 as *const u32) | 1u32 << 24,
    );
    let fresh48 = 0x11938usize as *mut u32;
    core::ptr::write_volatile(
        fresh48,
        core::ptr::read_volatile::<u32>(fresh48 as *const u32) | 1u32 << 18,
    );
    fm1_delay_us(100);
}

unsafe fn fm1_rfc_vc_res() -> u32 {
    let r: u32 = fm1_rfc_get(1);
    return r >> 18 & 1u32 | r >> 16 & 2u32;
}

unsafe fn fm1_rfc_vc_det(on: u32) {
    fm1_rfc_bit(0x11940, 24, on);
}

unsafe fn fm1_rfc_midbank(c: *mut fm1_rf_cal) -> u32 {
    let mut mid: u32 = 0;
    let mut m: u32 = 0;
    let mut l: u32 = 0;
    let mut h: u32 = 0;
    fm1_rfc_fbds(73);
    mid = 7;
    while mid < 120 {
        fm1_rfc_cap(mid);
        fm1_rfc_rn_en();
        m = fm1_rfc_vc_res();
        fm1_rfc_cap(mid.wrapping_sub(7));
        fm1_rfc_rn_en();
        l = fm1_rfc_vc_res();
        fm1_rfc_cap(mid.wrapping_add(8));
        fm1_rfc_rn_en();
        h = fm1_rfc_vc_res();
        if h != m || l != m {
            (*c).mid = mid as u8;
            (*c).mid_found = 1;
            return mid | 15u32;
        }
        mid = mid.wrapping_add(16);
    }
    (*c).mid = 0;
    (*c).mid_found = 0;
    return 63;
}

unsafe fn fm1_rf_cal_bank(c: *const fm1_rf_cal, fbds: u32) -> u32 {
    let mut i: u32 = 0;
    let f: u32 = fbds & 0xffu32;
    i = 1;
    while i < 48 {
        if (*c).limit[i as usize] as u32 > f {
            return ((*c).limit[47] as u32).wrapping_sub(i.wrapping_sub(1)) as u8 as u32;
        }
        i = i.wrapping_add(1);
    }
    return ((*c).limit[47] as u32).wrapping_sub(47) as u8 as u32;
}

pub(super) unsafe fn fm1_rf_cal_scan(c: *mut fm1_rf_cal) -> i32 {
    let t0: u32 = fm1_ticks();
    let mut top: u32 = 0;
    let mut prev_h: u32 = 73;
    let mut lo: u32 = 73;
    let mut cur_lo: u32 = 0;
    let mut h: u32 = 0;
    let mut f: u32 = 0;
    let mut r: u32 = 0;
    let mut i: u32 = 0;
    fm1_rfc_vc_det(1);
    top = fm1_rfc_midbank(c);
    (*c).top = top as u8;
    (*c).limit[47] = top as u8;
    i = 0;
    while i < 47 {
        fm1_rfc_cap(top.wrapping_sub(i) & 0xffu32);
        cur_lo = lo;
        f = cur_lo;
        loop {
            fm1_rfc_fbds(f);
            fm1_rfc_rn_en();
            r = fm1_rfc_vc_res();
            if r == 1 {
                h = f;
                break;
            } else {
                if r == 2 {
                    cur_lo = f;
                }
                if f.wrapping_add(1) > 171 {
                    h = 171;
                    break;
                } else {
                    f = f.wrapping_add(1);
                }
            }
        }
        (*c).limit[i as usize] = prev_h.wrapping_add(cur_lo).wrapping_sub(3).wrapping_div(2) as u8;
        prev_h = h;
        lo = cur_lo;
        i = i.wrapping_add(1);
    }
    fm1_rfc_fbds(121);
    (*c).bank121 = fm1_rf_cal_bank(c, 121) as u8;
    fm1_rfc_cap((*c).bank121 as u32);
    fm1_rfc_vc_det(0);
    (*c).us_scan = fm1_rfc_us_since(t0);
    return if (*c).mid_found != 0 {
        FM1_RF_CAL_OK
    } else {
        FM1_RF_CAL_E_MIDBANK
    };
}

unsafe fn fm1_rfc_phy_rst() {
    core::ptr::write_volatile(0x31004usize as *mut u32, 12u32);
    fm1_bbp(0x16, 0, 0);
    fm1_bbp(0x15, 0x31, 0);
    fm1_bbp(0x15, 0x30, 0);
    fm1_bbp(0x19, 0, 0);
}

unsafe fn fm1_rfc_loop_test() {
    fm1_rfc_phy_rst();
    core::ptr::write_volatile(0x31004usize as *mut u32, 12u32);
    fm1_bbp(0x19, 0x18, 0);
}

unsafe fn fm1_rfc_cca_for_trim() {
    fm1_bbp_win_wr(0, 0x40, fm1_bbp_win_rd(0, 0x40) & 0x7fu32);
    fm1_bbp_win_wr(0, 0x41, fm1_bbp_win_rd(0, 0x41) & 0x7fu32);
    fm1_bbp_win_wr(0, 0x28, 0);
    fm1_bbp_win_wr(0, 0x27, 5);
    fm1_bbp(0x4, fm1_bbp(0x4, 0, 1) & !0x18u32, 0);
}

unsafe fn fm1_rfc_dem(c: *mut fm1_rf_cal, sel: u32) -> i32 {
    let mut t0: u32 = 0;
    let mut a: u32 = 0;
    let mut b: u32 = 0;
    let mut hi: u32 = 0;
    let mut mid: u32 = 0;
    let mut i: i32 = 0;
    let mut q: i32 = 0;
    (*c).dem_reads = (*c).dem_reads.wrapping_add(1);
    fm1_bbp_win_wr(3, 0x15, 1);
    fm1_bbp_win_wr(3, 0x16, 1);
    fm1_bbp_win_wr(3, 0x15, 3);
    fm1_bbp_win_wr(3, 0x16, 3);
    t0 = fm1_ticks();
    while fm1_bbp_win_rd(3, 0x8d) & 3u32 != 0 {
        if fm1_ticks().wrapping_sub(t0) > 5000u32.wrapping_mul(24) {
            (*c).to_dem = (*c).to_dem.wrapping_add(1);
            (*c).abort = 1;
            return 0;
        }
    }
    if sel == 1 || sel == 2 {
        a = if sel == 1 { 0x81u32 } else { 0x8au32 };
        hi = fm1_bbp_win_rd(3, a);
        mid = fm1_bbp_win_rd(3, a.wrapping_add(1));
        b = fm1_bbp_win_rd(3, a.wrapping_add(2));
        return (hi << 24 | mid << 16 | b << 8) as i32 / 256i32;
    }
    a = if sel == 0 || sel == 3 {
        0x81u32
    } else {
        0x87u32
    };
    b = if sel == 0 || sel == 3 {
        0x84u32
    } else {
        0x8au32
    };
    hi = fm1_bbp_win_rd(3, a);
    i = (hi << 8 | fm1_bbp_win_rd(3, a.wrapping_add(1))) as i16 as i32;
    hi = fm1_bbp_win_rd(3, b);
    q = (hi << 8 | fm1_bbp_win_rd(3, b.wrapping_add(1))) as i16 as i32;
    return ((i * i) as u32).wrapping_add((q * q) as u32) as i32;
}

unsafe fn fm1_rfc_adc_peak() -> u32 {
    let mut p: u32 = 0;
    fm1_bbp_win_wr(3, 0x17, 0x82);
    fm1_delay_us(1000);
    p = fm1_bbp_win_rd(3, 0x80);
    fm1_bbp_win_wr(3, 0x17, 2);
    return p;
}

unsafe fn fm1_rfc_adc_pp_tune() -> u32 {
    let mut g: u32 = 0;
    let mut p: u32 = 0;
    fm1_rfc_vga_gain(0);
    fm1_rfc_adc_peak();
    p = fm1_rfc_adc_peak();
    while p <= 47 && g <= 35 {
        g = g.wrapping_add(1);
        fm1_rfc_vga_gain(g);
        fm1_rfc_adc_peak();
        p = fm1_rfc_adc_peak();
    }
    fm1_rfc_vga_gain(g);
    return g;
}

unsafe fn fm1_rfc_txlo_i(v: u32) {
    fm1_rfc_rmw(0x1191c, 0x7fu32 << 8, (v & 0x7fu32) << 8);
}

unsafe fn fm1_rfc_txlo_q(v: u32) {
    fm1_rfc_rmw(0x11920, 0x7f, v & 0x7fu32);
}

unsafe fn fm1_rfc_anl_rxdc(shift: u32, sbit: u32, dc: i32) -> u32 {
    let d: i16 = dc as i16;
    if d as i32 >= 0 {
        fm1_rfc_rmw(0x11908, 0x1ffu32 << shift, (d as u32) << shift);
        let fresh49 = 0x11908usize as *mut u32;
        core::ptr::write_volatile(
            fresh49,
            core::ptr::read_volatile::<u32>(fresh49 as *const u32) | 1u32 << sbit,
        );
        return (d as i32 | 0x200i32) as u16 as u32;
    }
    fm1_rfc_rmw(0x11908, 0x1ffu32 << shift, (-(d as i32) as u32) << shift);
    let fresh50 = 0x11908usize as *mut u32;
    core::ptr::write_volatile(
        fresh50,
        core::ptr::read_volatile::<u32>(fresh50 as *const u32) & !(1u32 << sbit),
    );
    return -(d as i32) as u16 as u32;
}

unsafe fn fm1_rfc_tx_set(c: *mut fm1_rf_cal, k: u32, v: i32) {
    let e: u32 = if k < 4 { 0x61u32 } else { 0x62u32 };
    let s: u32 = 2u32.wrapping_mul(k & 3u32);
    let u: u32 = v as u32;
    let mut r: u32 = 0;
    fm1_bbp_win_wr(2, 0x4u32.wrapping_add(k), u >> 2 & 0xffu32);
    r = fm1_bbp_win_rd(2, e);
    fm1_bbp_win_wr(2, e, r & !(3u32 << s) | (u & 3u32) << s);
    (*c).tx[k as usize] = v;
}

unsafe fn fm1_rfc_rx_tune(c: *mut fm1_rf_cal) -> i32 {
    static mut code: [u16; 3] = [0x1fc, 0x122, 0xa0];
    let mut k: u32 = 0;
    let mut t0: u32 = 0;
    let mut r6: u32 = 0;
    let mut r10: u32 = 0;
    let mut r20: u32 = 0;
    fm1_rfc_rmw(0x11904, 0xfu32 << 8, 8u32 << 8);
    let fresh51 = 0x11950usize as *mut u32;
    core::ptr::write_volatile(
        fresh51,
        core::ptr::read_volatile::<u32>(fresh51 as *const u32) | 1u32 << 27,
    );
    k = 0;
    while k < 3 {
        fm1_rfc_rmw(0x11968, 0x3fe, code[k as usize] as u32);
        fm1_rfc_rmw(0x11968, 0x7fu32 << 11, 15u32 << 11);
        let fresh52 = 0x11968usize as *mut u32;
        core::ptr::write_volatile(
            fresh52,
            core::ptr::read_volatile::<u32>(fresh52 as *const u32) & !(0x1fu32 << 18),
        );
        let fresh53 = 0x11968usize as *mut u32;
        core::ptr::write_volatile(
            fresh53,
            core::ptr::read_volatile::<u32>(fresh53 as *const u32) & !(1u32 << 23),
        );
        let fresh54 = 0x11968usize as *mut u32;
        core::ptr::write_volatile(
            fresh54,
            core::ptr::read_volatile::<u32>(fresh54 as *const u32) | 1u32,
        );
        t0 = fm1_ticks();
        while fm1_rfc_get(1) & 0x20u32 == 0 {
            if fm1_ticks().wrapping_sub(t0) > 5000u32.wrapping_mul(24) {
                (*c).to_filter = (*c).to_filter.wrapping_add(1);
                let fresh55 = 0x11968usize as *mut u32;
                core::ptr::write_volatile(
                    fresh55,
                    core::ptr::read_volatile::<u32>(fresh55 as *const u32) & !1u32,
                );
                let fresh56 = 0x11950usize as *mut u32;
                core::ptr::write_volatile(
                    fresh56,
                    core::ptr::read_volatile::<u32>(fresh56 as *const u32) & !(1u32 << 27),
                );
                return FM1_RF_CAL_E_FILTER;
            }
        }
        (*c).flt[k as usize] = (fm1_rfc_get(1) >> 8) as u8;
        let fresh57 = 0x11968usize as *mut u32;
        core::ptr::write_volatile(
            fresh57,
            core::ptr::read_volatile::<u32>(fresh57 as *const u32) & !1u32,
        );
        k = k.wrapping_add(1);
    }
    r6 = (*c).flt[0] as u32;
    r10 = (*c).flt[1] as u32;
    r20 = (*c).flt[2] as u32;
    let fresh58 = 0x11950usize as *mut u32;
    core::ptr::write_volatile(
        fresh58,
        core::ptr::read_volatile::<u32>(fresh58 as *const u32) & !(1u32 << 27),
    );
    fm1_rfc_rmw(0x11920, 0xffu32 << 10, r10 << 10);
    fm1_rfc_rmw(0x11910, 0xffu32 << 14, r10 << 14);
    let fresh59 = 0x1195cusize as *mut u32;
    core::ptr::write_volatile(
        fresh59,
        core::ptr::read_volatile::<u32>(fresh59 as *const u32) | 0xffu32,
    );
    fm1_rfc_rmw(0x1195c, 0xffu32 << 8, r6 << 8);
    fm1_rfc_rmw(0x1195c, 0xffu32 << 16, r10 << 16);
    fm1_rfc_rmw(0x1195c, 0xffu32 << 24, r20 << 24);
    let fresh60 = 0x11960usize as *mut u32;
    core::ptr::write_volatile(
        fresh60,
        core::ptr::read_volatile::<u32>(fresh60 as *const u32) | 0xffu32,
    );
    fm1_rfc_rmw(0x11960, 0xffu32 << 8, r6 << 8);
    fm1_rfc_rmw(0x11960, 0xffu32 << 16, r10 << 16);
    fm1_rfc_rmw(0x11960, 0xffu32 << 24, r20 << 24);
    return FM1_RF_CAL_OK;
}

unsafe fn fm1_rfc_txlo_search(c: *mut fm1_rf_cal, set: Option<unsafe fn(u32)>) -> i32 {
    let mut best: i32 = 0;
    let mut m: i32 = 0;
    let mut i: u32 = 0;
    let mut b: u32 = 64;
    set.expect("non-null function pointer")(64u32);
    best = fm1_rfc_dem(c, 0);
    i = 0;
    while i < 128 && (*c).abort == 0 {
        set.expect("non-null function pointer")(i);
        m = fm1_rfc_dem(c, 0);
        if m < best {
            best = m;
            b = i;
        }
        i = i.wrapping_add(1);
    }
    if (*c).abort != 0 {
        return -1i32;
    }
    set.expect("non-null function pointer")(b);
    return b as i32;
}

unsafe fn fm1_rfc_tx_neutral(c: *mut fm1_rf_cal) {
    fm1_rfc_tx_set(c, FM1_RFC_TX_IG, 1023);
    fm1_rfc_tx_set(c, FM1_RFC_TX_QG, 1023);
    fm1_rfc_tx_set(c, FM1_RFC_TX_IP, 0);
    fm1_rfc_tx_set(c, FM1_RFC_TX_QP, 0);
    fm1_rfc_tx_set(c, FM1_RFC_TX_IDC, 0);
    fm1_rfc_tx_set(c, FM1_RFC_TX_QDC, 0);
}

unsafe fn fm1_rfc_txiq_tune(c: *mut fm1_rf_cal) -> i32 {
    let t0: u32 = fm1_ticks();
    let mut r: i32 = 0;
    fm1_rfc_phy_rst();
    fm1_bbp_win_wr(0, 0x15, 0);
    fm1_bbp_win_wr(0, 0x14, 0);
    fm1_rfc_cca_for_trim();
    fm1_rfc_loop_test();
    fm1_bbp_win_wr(2, 0, 3);
    fm1_bbp_win_wr(2, 0x5f, 16);
    fm1_bbp_win_wr(2, 0x1, 20);
    fm1_bbp_win_wr(2, 0x2, 0);
    fm1_bbp_win_wr(2, 0x3, 0);
    fm1_bbp_win_wr(3, 0, 62);
    fm1_bbp_win_wr(3, 0x13, 30);
    fm1_bbp_win_wr(3, 0x14, 56);
    fm1_bbp_win_wr(3, 0x14, 52);
    fm1_rfc_tx_neutral(c);
    fm1_rfc_txlo_i(64);
    fm1_rfc_txlo_q(64);
    fm1_rfc_adc_pp_tune();
    (*c).abort = 0;
    r = fm1_rfc_txlo_search(c, Some(fm1_rfc_txlo_i));
    if r >= 0 {
        (*c).txlo_i = r as u8;
        r = fm1_rfc_txlo_search(c, Some(fm1_rfc_txlo_q));
        (*c).txlo_q = r as u8;
    }
    (*c).us_txlo = fm1_rfc_us_since(t0);
    if r < 0 {
        fm1_rfc_txlo_i(64);
        fm1_rfc_txlo_q(64);
        (*c).txlo_q = 64;
        (*c).txlo_i = (*c).txlo_q;
        return FM1_RF_CAL_E_TXLO;
    }
    return FM1_RF_CAL_OK;
}

unsafe fn fm1_rfc_rxdc_tune(c: *mut fm1_rf_cal) -> i32 {
    static mut gs: [[u8; 3]; 4] = [[0, 0, 127], [1, 0, 127], [1, 3, 69], [1, 9, 14]];
    let t0: u32 = fm1_ticks();
    let mut g: u32 = 0;
    let mut j: u32 = 0;
    let mut bi: i32 = 0;
    let mut bq: i32 = 0;
    let mut s: i32 = 0;
    let mut m: i32 = 0;
    fm1_rfc_phy_rst();
    fm1_bbp_win_wr(0, 0x15, 0);
    fm1_bbp_win_wr(0, 0x14, 0);
    fm1_rfc_cca_for_trim();
    fm1_rfc_loop_test();
    fm1_bbp_win_wr(2, 0, 3);
    fm1_bbp_win_wr(2, 0x5f, 16);
    fm1_bbp_win_wr(3, 0, 62);
    fm1_bbp_win_wr(3, 0x1b, 56);
    fm1_bbp_win_wr(3, 0x8, 0xc0);
    fm1_bbp_win_wr(3, 0x13, 0);
    fm1_bbp_win_wr(3, 0x14, 56);
    fm1_bbp_win_wr(3, 0x14, 52);
    fm1_rfc_vga_gain(40);
    (*c).abort = 0;
    g = 0;
    while g < 4 && (*c).abort == 0 {
        fm1_rfc_rmw(0x1190c, 3u32 << 6, (gs[g as usize][0] as u32) << 6);
        fm1_rfc_rmw(0x11910, 0xfu32 << 8, (gs[g as usize][1] as u32) << 8);
        fm1_rfc_rmw(0x11910, 0x7f, gs[g as usize][2] as u32);
        fm1_rfc_anl_rxdc(7, 16, 0);
        fm1_rfc_anl_rxdc(17, 26, 0);
        bq = 0;
        bi = bq;
        s = 256;
        j = 0;
        while j < 12 && (*c).abort == 0 {
            m = fm1_rfc_dem(c, 1);
            if (*c).abort != 0 {
                break;
            }
            if m > 0 && bi > -510i32 {
                bi -= s;
            } else if m < 0 && bi < 510 {
                bi += s;
            }
            fm1_rfc_anl_rxdc(7, 16, bi);
            m = fm1_rfc_dem(c, 2);
            if m > 0 && bq > -510i32 {
                bq -= s;
            } else if m < 0 && bq < 510 {
                bq += s;
            }
            fm1_rfc_anl_rxdc(17, 26, bq);
            s = if s > 1 { s >> 1 } else { 1i32 };
            j = j.wrapping_add(1);
        }
        if (*c).abort != 0 {
            break;
        }
        (*c).rx_dc[g as usize][0] = fm1_rfc_anl_rxdc(7, 16, bi) as u16;
        (*c).rx_dc[g as usize][1] = fm1_rfc_anl_rxdc(17, 26, bq) as u16;
        g = g.wrapping_add(1);
    }
    (*c).us_rxdc = fm1_rfc_us_since(t0);
    if (*c).abort != 0 {
        fm1_rfc_anl_rxdc(7, 16, 0);
        fm1_rfc_anl_rxdc(17, 26, 0);
        while g < 4 {
            (*c).rx_dc[g as usize][1] = 0x200;
            (*c).rx_dc[g as usize][0] = (*c).rx_dc[g as usize][1];
            g = g.wrapping_add(1);
        }
        return FM1_RF_CAL_E_RXDC;
    }
    return FM1_RF_CAL_OK;
}

unsafe fn fm1_rfc_crc16(p: *const u8, n: u32) -> u32 {
    let mut crc: u32 = 0;
    let mut i: u32 = 0;
    let mut b: u32 = 0;
    i = 0;
    while i < n {
        crc ^= (*p.offset(i as isize) as u32) << 8;
        b = 0;
        while b < 8 {
            crc = if crc & 0x8000u32 != 0 {
                (crc << 1 ^ 0x1021u32) & 0xffffu32
            } else {
                crc << 1 & 0xffffu32
            };
            b = b.wrapping_add(1);
        }
        i = i.wrapping_add(1);
    }
    return crc;
}

unsafe fn fm1_rfc_record(c: *const fm1_rf_cal, x187: *mut u8) {
    let mut k: u32 = 0;
    let mut r: u32 = 0;
    let mut mag: u32 = 0;
    k = 0;
    while k < 68 {
        *x187.offset(k as isize) = 0;
        k = k.wrapping_add(1);
    }
    k = 0;
    while k < 6 {
        r = (*c).tx[k as usize] as u32 & 0x3ffu32;
        fm1_rfc_put32(
            x187.offset(4u32.wrapping_mul(k) as isize),
            if k == FM1_RFC_TX_IG || k == FM1_RFC_TX_QG {
                r
            } else {
                fm1_rfc_sext10(r) as u32
            },
        );
        k = k.wrapping_add(1);
    }
    *x187.offset(24) = (core::ptr::read_volatile(0x1191cusize as *mut u32) >> 8 & 0x7fu32) as u8;
    *x187.offset(25) = (core::ptr::read_volatile(0x11920usize as *mut u32) & 0x7fu32) as u8;
    *x187.offset(26) = 255;
    *x187.offset(27) = 255;
    r = core::ptr::read_volatile(0x11908usize as *mut u32);
    mag = r >> 7 & 0x1ffu32;
    fm1_rfc_put32(
        x187.offset(32),
        if r & 1u32 << 16 != 0 {
            mag
        } else {
            0u32.wrapping_sub(mag)
        },
    );
    mag = r >> 17 & 0x1ffu32;
    fm1_rfc_put32(
        x187.offset(36),
        if r & 1u32 << 26 != 0 {
            mag
        } else {
            0u32.wrapping_sub(mag)
        },
    );
    fm1_rfc_put32(
        x187.offset(40),
        core::ptr::read_volatile(0x1195cusize as *mut u32),
    );
    fm1_rfc_put32(
        x187.offset(44),
        core::ptr::read_volatile(0x11960usize as *mut u32),
    );
    k = 0;
    while k < 8 {
        *x187.offset(48u32.wrapping_add(2u32.wrapping_mul(k)) as isize) =
            (*c).rx_dc[(k >> 1) as usize][(k & 1u32) as usize] as u8;
        *x187.offset(49u32.wrapping_add(2u32.wrapping_mul(k)) as isize) =
            ((*c).rx_dc[(k >> 1) as usize][(k & 1u32) as usize] as i32 >> 8) as u8;
        k = k.wrapping_add(1);
    }
    r = fm1_rfc_crc16(x187 as *const u8, 64);
    *x187.offset(64) = r as u8;
    *x187.offset(65) = (r >> 8) as u8;
}

unsafe fn fm1_rf_cal_trim(c: *mut fm1_rf_cal, x187: *mut u8) -> i32 {
    let t0: u32 = fm1_ticks();
    let mut t: u32 = 0;
    let bbp0: u32 = fm1_ble_rf_stat.bbp_timeouts;
    let mut g: u32 = 0;
    let mut r: i32 = 0;
    (*c).err = FM1_RF_CAL_OK;
    (*c).dem_reads = 0;
    (*c).abort = 0;
    (*c).txlo_q = 64;
    (*c).txlo_i = (*c).txlo_q;
    g = 0;
    while g < 4 {
        (*c).rx_dc[g as usize][1] = 0x200;
        (*c).rx_dc[g as usize][0] = (*c).rx_dc[g as usize][1];
        g = g.wrapping_add(1);
    }
    (*c).tx[FM1_RFC_TX_QG as usize] = 1023;
    (*c).tx[FM1_RFC_TX_IG as usize] = (*c).tx[FM1_RFC_TX_QG as usize];
    (*c).tx[FM1_RFC_TX_QDC as usize] = 0;
    (*c).tx[FM1_RFC_TX_IDC as usize] = (*c).tx[FM1_RFC_TX_QDC as usize];
    (*c).tx[FM1_RFC_TX_QP as usize] = (*c).tx[FM1_RFC_TX_IDC as usize];
    (*c).tx[FM1_RFC_TX_IP as usize] = (*c).tx[FM1_RFC_TX_QP as usize];
    (*c).us_txiq = 0;
    t = fm1_ticks();
    r = fm1_rfc_rx_tune(c);
    (*c).us_filter = fm1_rfc_us_since(t);
    if r != 0 && (*c).err == 0 {
        (*c).err = r;
    }
    fm1_rfc_en_set(2);
    fm1_rfc_cal_att(1);
    r = fm1_rfc_txiq_tune(c);
    if r != 0 && (*c).err == 0 {
        (*c).err = r;
    }
    fm1_rfc_hp_close();
    fm1_rfc_en_set(0);
    let fresh61 = 0x11904usize as *mut u32;
    core::ptr::write_volatile(
        fresh61,
        core::ptr::read_volatile::<u32>(fresh61 as *const u32) & !(1u32 << 15),
    );
    r = fm1_rfc_rxdc_tune(c);
    if r != 0 && (*c).err == 0 {
        (*c).err = r;
    }
    fm1_rfc_hp_open();
    fm1_rfc_en_set(3);
    fm1_rfc_cal_att(0);
    fm1_rfc_record(c, x187);
    (*c).bbp_timeouts = fm1_ble_rf_stat.bbp_timeouts.wrapping_sub(bbp0);
    (*c).us_total = fm1_rfc_us_since(t0);
    return (*c).err;
}

unsafe fn fm1_rfc_anl_field(mut v: u32, shift: u32, sbit: u32, dc: i32) -> u32 {
    let d: i16 = dc as i16;
    v = v & !(0x1ffu32 << shift);
    if d as i32 >= 0 {
        return v | (d as u32 & 0x1ffu32) << shift | 1u32 << sbit;
    }
    return (v | (-(d as i32) as u32 & 0x1ffu32) << shift) & !(1u32 << sbit);
}

pub(super) unsafe fn fm1_rf_cal_reg(addr: u32, mut v: u32, x187: *const u8) -> u32 {
    let bw2: u32 = *x187.offset(42) as u32;
    match addr {
        71964 => {
            return v & !(0x7fu32 << 8) | (*x187.offset(24) as u32 & 0x7fu32) << 8;
        }
        71968 => {
            return v & !(0x7fu32 | 0xffu32 << 10) | *x187.offset(25) as u32 & 0x7fu32 | bw2 << 10;
        }
        71952 => {
            return v & !(0xffu32 << 14) | bw2 << 14;
        }
        71944 => {
            v = fm1_rfc_anl_field(v, 7, 16, fm1_rfc_u32(x187.offset(32)) as i32);
            return fm1_rfc_anl_field(v, 17, 26, fm1_rfc_u32(x187.offset(36)) as i32);
        }
        72028 => return fm1_rfc_u32(x187.offset(40)),
        72032 => return fm1_rfc_u32(x187.offset(44)),
        _ => return v,
    };
}

pub(super) unsafe fn fm1_rf_cal_win(w: u32, entry: u32, mut v: u32, x187: *const u8) -> u32 {
    let mut k: u32 = 0;
    if w == 2 {
        if entry >= 0x4 && entry <= 0x9 {
            return fm1_rfc_u32(x187.offset(4u32.wrapping_mul(entry.wrapping_sub(4)) as isize))
                >> 2
                & 0xffu32;
        }
        if entry == 0x61 {
            v = 0;
            k = 0;
            while k < 4 {
                v = v
                    | ((fm1_rfc_u32(x187.offset(4u32.wrapping_mul(k) as isize)) & 3u32)
                        << 2u32.wrapping_mul(k));
                k = k.wrapping_add(1);
            }
            return v;
        }
        if entry == 0x62 {
            return v & !0xfu32
                | fm1_rfc_u32(x187.offset(16)) & 3u32
                | (fm1_rfc_u32(x187.offset(20)) & 3u32) << 2;
        }
    } else if w == 3 {
        if entry == 0x9 {
            return *x187.offset(26) as u32;
        }
        if entry == 0xb {
            return *x187.offset(27) as u32;
        }
        if entry == 0xa {
            return *x187.offset(28) as u32;
        }
        if entry == 0xc {
            return *x187.offset(29) as u32;
        }
    }
    return v;
}

unsafe fn fm1_rf_cal_rfd_w0(entry: u32, w0: u32, x187: *const u8) -> u32 {
    let mut g: u32 = 0;
    let mut i: u32 = 0;
    let mut q: u32 = 0;
    if entry < 128 || entry > 223 {
        return w0;
    }
    g = if entry < 133 {
        0u32
    } else if entry < 180 {
        1u32
    } else if entry < 186 {
        2u32
    } else {
        3u32
    };
    i = *x187.offset(48u32.wrapping_add(4u32.wrapping_mul(g)) as isize) as u32
        | (*x187.offset(49u32.wrapping_add(4u32.wrapping_mul(g)) as isize) as u32) << 8;
    q = *x187.offset(50u32.wrapping_add(4u32.wrapping_mul(g)) as isize) as u32
        | (*x187.offset(51u32.wrapping_add(4u32.wrapping_mul(g)) as isize) as u32) << 8;
    return w0 & 0xfffu32 | (i & 0x3ffu32) << 12 | q << 22;
}

unsafe fn fm1_rf_cal_rfd_w1(c: *const fm1_rf_cal, entry: u32, w1: u32) -> u32 {
    if entry >= 128 {
        return w1;
    }
    return w1 & !(0x7fu32 << 9) | fm1_rf_cal_bank(c, w1 >> 21 & 0xffu32) << 9;
}

pub(super) unsafe fn fm1_rf_cal_bt_trims(x187: *const u8, w2fc08: *mut u32, w2fc10: *mut u32) {
    let k1: u32 = fm1_rfc_u32(x187) >> 3 & 0xffu32;
    let k2: u32 = fm1_rfc_u32(x187.offset(8)) >> 3 & 0xffu32;
    let k3: i32 = (fm1_rfc_u32(x187.offset(4)) as i32 + fm1_rfc_u32(x187.offset(12)) as i32) / 8i32;
    let ofsi: i32 = fm1_rfc_u32(x187.offset(16)) as i32 / 4i32;
    let ofsq: i32 = fm1_rfc_u32(x187.offset(20)) as i32 / 4i32;
    let mut v: u32 = *w2fc10;
    v = v & !0xffu32 | k1;
    v = v & !0xff00u32 | k2 << 8;
    v = v & !0xff0000u32 | (0u32.wrapping_sub(k3 as u32 & 0xffu32) & 0xffu32) << 16;
    *w2fc10 = v;
    v = *w2fc08;
    v = v & !0x3ffu32 | ofsi as u32 & 0x3ffu32;
    v = v & !(0x3ffu32 << 10) | (ofsq as u32 & 0x3ffu32) << 10;
    *w2fc08 = v;
}

pub(super) static mut fm1_rf_cal_on: u8 = 0;

pub(super) static mut fm1_rfc: fm1_rf_cal = fm1_rf_cal {
    limit: [0; 48],
    top: 0,
    mid: 0,
    mid_found: 0,
    bank121: 0,
    flt: [0; 3],
    txlo_i: 0,
    txlo_q: 0,
    abort: 0,
    rx_dc: [[0; 2]; 4],
    tx: [0; 6],
    us_scan: 0,
    us_filter: 0,
    us_txlo: 0,
    us_txiq: 0,
    us_rxdc: 0,
    us_total: 0,
    to_filter: 0,
    to_dem: 0,
    bbp_timeouts: 0,
    dem_reads: 0,
    err: 0,
};

pub(super) static mut fm1_rfc_x187: [u8; 68] = [0; 68];

pub(super) static mut fm1_rfc_trimmed: u8 = 0;

pub(super) static mut fm1_rfc_scanned: u8 = 0;

pub(super) static mut fm1_rfc_scan_rc: i32 = 0;

pub(super) static mut fm1_rfc_trim_rc: i32 = 0;

pub(super) unsafe fn fm1_rfc_is187(trim: *const u8, nt: u32) -> i32 {
    let mut i: u32 = 0;
    i = 0;
    while i < nt {
        if ble_rf_fields[4u32.wrapping_mul(*trim.offset(i as isize) as u32) as usize] as u32 & 3u32
            == 3
        {
            return 1;
        }
        i = i.wrapping_add(1);
    }
    return 0;
}

pub(super) unsafe fn fm1_rfc_before_187() {
    if fm1_rf_cal_on != 0 && fm1_rfc_trimmed == 0 {
        fm1_rfc_trimmed = 1;
        fm1_rfc_trim_rc = fm1_rf_cal_trim(&raw mut fm1_rfc, &raw mut fm1_rfc_x187 as *mut u8);
    }
}

pub(super) unsafe fn fm1_rfc_lut(entry: u32, cmd: u32, w: u32) -> u32 {
    if fm1_rf_cal_on == 0 {
        return w;
    }
    if cmd == 0xd && entry < 128 && fm1_rfc_scanned != 0 {
        return fm1_rf_cal_rfd_w1(&raw mut fm1_rfc, entry, w);
    }
    if cmd == 0xe && entry >= 128 && entry < 224 && fm1_rfc_trimmed != 0 {
        return fm1_rf_cal_rfd_w0(entry, w, &raw mut fm1_rfc_x187 as *const u8);
    }
    return w;
}

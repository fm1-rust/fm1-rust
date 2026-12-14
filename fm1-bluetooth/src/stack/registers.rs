// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! WL82 clocks, interrupt vectors, and baseband register access.

use super::baseband::{ble_pll_storage, ble_pll_storage_Inner};
use super::calibration::{fm1_rf_cal_bt_trims, fm1_rf_cal_on, fm1_rfc_trimmed, fm1_rfc_x187};
use super::rf::{fm1_ble_rf_run, fm1_ble_rf_section};
use super::tables::ble_rf_agc;
use crate::platform::{isr_ble_event, isr_ble_rx, sync_peripherals};
pub(super) const FM1_IRQ_BLE_EVENT: u32 = 45;
pub(super) const FM1_IRQ_BLE_RX: u32 = 29;
const RFS_LE_BR: u32 = 4;
const RFS_LE_BLE: u32 = 2;
const RFS_RF: u32 = 1;

unsafe fn fm1_irq_attach(n: u32, entry: *const u8, prio: u32) {
    let sh: u32 = (n & 7u32).wrapping_mul(4);
    core::ptr::write_volatile(
        (0x1c7fe00u32 as *mut u32).offset(n as isize),
        entry as usize as u32,
    );
    core::ptr::write_volatile(
        0x1eef100u32.wrapping_add(4u32.wrapping_mul(n >> 3)) as *mut u32,
        core::ptr::read_volatile(0x1eef100u32.wrapping_add(4u32.wrapping_mul(n >> 3)) as *mut u32)
            & !(0xfu32 << sh)
            | ((prio & 7u32) << 1 | 1u32) << sh,
    );
}

#[inline]
pub(super) unsafe fn fm1_ticks() -> u32 {
    return core::ptr::read_volatile(0x10804u32 as *mut u32);
}

#[inline]
pub(super) unsafe fn fm1_delay_us(us: u32) {
    let start: u32 = core::ptr::read_volatile(0x10804u32 as *mut u32);
    let span: u32 = us.wrapping_mul(24);
    while core::ptr::read_volatile(0x10804u32 as *mut u32).wrapping_sub(start) < span {}
}

#[inline(always)]
pub(super) unsafe fn fm1_ble_col_wr(link: u32, col: u32, data: u32) {
    core::ptr::write_volatile(0x28020u32 as *mut u32, data & 0xffffu32);
    sync_peripherals();
    core::ptr::write_volatile(0x2801cu32 as *mut u32, col << 10 | link << 4 | 5u32);
}

#[inline(always)]
pub(super) unsafe fn fm1_ble_col_rd(link: u32, col: u32) -> u32 {
    core::ptr::write_volatile(0x2801cu32 as *mut u32, col << 10 | link << 4 | 2u32);
    sync_peripherals();
    return core::ptr::read_volatile(0x28024u32 as *mut u32) & 0xffffu32;
}

pub(super) unsafe fn fm1_ble_link_stop(link: u32, max_us: u32) -> u32 {
    let mut t0: u32 = 0;
    let mut d: u32 = 0;
    let span: u32 = max_us.wrapping_mul(24);
    let mut polls: u32 = max_us.wrapping_mul(64).wrapping_add(1);
    fm1_ble_col_wr(link, 14, 0);
    let fresh21 = 0x28028u32 as *mut u32;
    core::ptr::write_volatile(
        fresh21,
        core::ptr::read_volatile::<u32>(fresh21 as *const u32) & !(0x101u32 << link),
    );
    let fresh22 = 0x2804cu32 as *mut u32;
    core::ptr::write_volatile(
        fresh22,
        core::ptr::read_volatile::<u32>(fresh22 as *const u32) & !(0x101u32 << link),
    );
    core::ptr::write_volatile(0x2802cu32 as *mut u32, 0x101u32 << link);
    t0 = fm1_ticks();
    while core::ptr::read_volatile(0x28038u32 as *mut u32) & 2u32 != 0
        && {
            d = fm1_ticks().wrapping_sub(t0);
            d < span
        }
        && {
            polls = polls.wrapping_sub(1);
            polls != 0
        }
    {}
    if polls == 0 {
        d = span;
    }
    core::ptr::write_volatile(0x2802cu32 as *mut u32, 0x101u32 << link);
    return d.wrapping_div(24);
}

pub(super) unsafe fn fm1_ble_link_irqs_on(link: u32) {
    core::ptr::write_volatile(0x2802cu32 as *mut u32, 0x1u32 << link);
    core::ptr::write_volatile(0x2802cu32 as *mut u32, 0x101u32 << link);
    core::ptr::write_volatile(0x2804cu32 as *mut u32, 0x100u32 << link);
    core::ptr::write_volatile(
        0x28028u32 as *mut u32,
        core::ptr::read_volatile(0x28028u32 as *mut u32) | 0x1u32 << link,
    );
    core::ptr::write_volatile(
        0x28028u32 as *mut u32,
        core::ptr::read_volatile(0x28028u32 as *mut u32) | 0x101u32 << link,
    );
    core::ptr::write_volatile(0x2804cu32 as *mut u32, 0x101u32 << link);
}

#[inline(always)]
pub(super) unsafe fn fm1_ble_rx_pending(link: u32) -> i32 {
    return (core::ptr::read_volatile(0x28028u32 as *mut u32)
        & core::ptr::read_volatile(0x28030u32 as *mut u32)
        & 0x100u32 << link
        != 0) as i32;
}

#[inline(always)]
pub(super) unsafe fn fm1_ble_rx_ack(link: u32) {
    core::ptr::write_volatile(0x2802cu32 as *mut u32, 0x100u32 << link);
}

#[inline(always)]
pub(super) unsafe fn fm1_ble_event_ack(link: u32) {
    core::ptr::write_volatile(0x2802cu32 as *mut u32, 1u32 << link);
}

pub(super) unsafe fn fm1_ble_event_tail(link: u32) {
    if core::ptr::read_volatile(0x2804cu32 as *mut u32)
        & core::ptr::read_volatile(0x28050u32 as *mut u32)
        & 1u32 << link
        != 0
    {
        let fresh72 = 0x2804cu32 as *mut u32;
        core::ptr::write_volatile(
            fresh72,
            core::ptr::read_volatile::<u32>(fresh72 as *const u32) | 0x100u32 << link,
        );
    }
    if core::ptr::read_volatile(0x28038u32 as *mut u32) & 0x80u32 != 0 {
        core::ptr::write_volatile(0x28038u32 as *mut u32, 0x40u32);
    }
}

#[inline(always)]
pub(super) unsafe fn fm1_ble_rng32() -> u32 {
    return core::ptr::read_volatile(0x13b00u32 as *mut u32)
        ^ core::ptr::read_volatile(0x13b04u32 as *mut u32).wrapping_mul(0x9e3779b9);
}

#[cfg_attr(fm1, unsafe(link_section = ".fm1_stage"))]
static mut pll_storage: ble_pll_storage =
    ble_pll_storage(ble_pll_storage_Inner { words: [0; 243] });

unsafe fn fm1_ble_rf_init(x106: *const u8, x107: *const u8, x108: *const u8, x187: *const u8) {
    let mut i: u32 = 0;
    fm1_ble_rf_run(x106, x107, x108, x187);
    fm1_ble_rf_section(14);
    let fresh73 = 0x10010u32 as *mut u32;
    core::ptr::write_volatile(
        fresh73,
        core::ptr::read_volatile::<u32>(fresh73 as *const u32) & !(3u32 << 14),
    );
    fm1_delay_us(100);
    let fresh74 = 0x14000u32 as *mut u32;
    core::ptr::write_volatile(
        fresh74,
        core::ptr::read_volatile::<u32>(fresh74 as *const u32) | 1u32 << 7,
    );
    fm1_delay_us(100);
    core::ptr::write_volatile(
        0x14000u32 as *mut u32,
        core::ptr::read_volatile(0x14000u32 as *mut u32) & !(0x1fu32 << 16) | 0xcu32 << 16,
    );
    fm1_delay_us(100);
    let fresh75 = 0x14000u32 as *mut u32;
    core::ptr::write_volatile(
        fresh75,
        core::ptr::read_volatile::<u32>(fresh75 as *const u32) | 1u32,
    );
    fm1_delay_us(100);
    let fresh76 = 0x2fc40u32 as *mut u32;
    core::ptr::write_volatile(
        fresh76,
        core::ptr::read_volatile::<u32>(fresh76 as *const u32) | 1u32 << 10,
    );
    core::ptr::write_volatile(0x20000u32 as *mut u32, 0xc0000000u32);
    core::ptr::write_volatile(0x2fc40u32 as *mut u32, 0xffffu32);
    core::ptr::write_volatile(0x2fc40u32 as *mut u32, 0xfcfdu32);
    core::ptr::write_volatile(0x2fc78u32 as *mut u32, 0xfu32);
    core::ptr::write_volatile(0x2fc78u32 as *mut u32, 0x3ffu32);
    i = 0;
    while i < 81 {
        pll_storage.0.words[3u32.wrapping_mul(i) as usize] = i | i << 8;
        pll_storage.0.words[3u32.wrapping_mul(i).wrapping_add(1) as usize] = 0;
        pll_storage.0.words[3u32.wrapping_mul(i).wrapping_add(2) as usize] = 0;
        i = i.wrapping_add(1);
    }
    core::ptr::write_volatile(
        0x2fc88u32 as *mut u32,
        &raw mut pll_storage.0.words as *mut u32 as usize as u32,
    );
    core::ptr::write_volatile(0x2fd98u32 as *mut u32, 0u32);
    i = 0;
    while i < 128 {
        core::ptr::write_volatile(0x2fd9cu32 as *mut u32, ble_rf_agc[i as usize]);
        i = i.wrapping_add(1);
    }
    core::ptr::write_volatile(0x2fc20u32 as *mut u32, 0u32);
    core::ptr::write_volatile(0x2fd80u32 as *mut u32, 0xf0000u32);
    core::ptr::write_volatile(
        0x2fd84u32.wrapping_add(4u32.wrapping_mul(0)) as *mut u32,
        0x1872bf14u32,
    );
    core::ptr::write_volatile(
        0x2fd84u32.wrapping_add(4u32.wrapping_mul(1)) as *mut u32,
        0x1872bf55u32,
    );
    core::ptr::write_volatile(
        0x2fd84u32.wrapping_add(4u32.wrapping_mul(2)) as *mut u32,
        0x1872bf00u32,
    );
    core::ptr::write_volatile(
        0x2fd84u32.wrapping_add(4u32.wrapping_mul(3)) as *mut u32,
        0u32,
    );
    core::ptr::write_volatile(
        0x2fd84u32.wrapping_add(4u32.wrapping_mul(4)) as *mut u32,
        0u32,
    );
    core::ptr::write_volatile(0x2fd80u32 as *mut u32, 0xf0001u32);
    let fresh77 = 0x2fc7cu32 as *mut u32;
    core::ptr::write_volatile(
        fresh77,
        core::ptr::read_volatile::<u32>(fresh77 as *const u32) | 1u32,
    );
    core::ptr::write_volatile(0x2fc48u32 as *mut u32, 0xb9u32);
    core::ptr::write_volatile(0x2fc00u32 as *mut u32, 0xffd144u32);
    core::ptr::write_volatile(0x2fc04u32 as *mut u32, 0x4e143cdfu32);
    let mut c08: u32 = 0x3100000;
    let mut c10: u32 = 0x80008080;
    if fm1_rf_cal_on != 0 && fm1_rfc_trimmed != 0 {
        fm1_rf_cal_bt_trims(
            &raw mut fm1_rfc_x187 as *const u8,
            &raw mut c08,
            &raw mut c10,
        );
    }
    core::ptr::write_volatile(0x2fc08u32 as *mut u32, c08);
    core::ptr::write_volatile(0x2fc0cu32 as *mut u32, 0x80808080u32);
    core::ptr::write_volatile(0x2fc10u32 as *mut u32, c10);
    core::ptr::write_volatile(0x2fc14u32 as *mut u32, 0x80u32);
    core::ptr::write_volatile(0x2fc18u32 as *mut u32, 0u32);
    core::ptr::write_volatile(0x2fc1cu32 as *mut u32, 0u32);
    core::ptr::write_volatile(0x2fc20u32 as *mut u32, 0x36555537u32);
    core::ptr::write_volatile(0x2fc24u32 as *mut u32, 0x34041u32);
    core::ptr::write_volatile(0x2fc28u32 as *mut u32, 0x5c000u32);
    core::ptr::write_volatile(0x2fc98u32 as *mut u32, 0x2360236u32);
    core::ptr::write_volatile(0x2fc9cu32 as *mut u32, 0x36360008u32);
    core::ptr::write_volatile(0x2fca0u32 as *mut u32, 0x3636u32);
    fm1_ble_rf_section(15);
}

unsafe fn fm1_ble_bb_init(base: u32, size: u32) {
    let fresh78 = 0x2fc80u32 as *mut u32;
    core::ptr::write_volatile(
        fresh78,
        core::ptr::read_volatile::<u32>(fresh78 as *const u32) | 1u32,
    );
    core::ptr::write_volatile(0x28000u32 as *mut u32, 1u32);
    core::ptr::write_volatile(0x28034u32 as *mut u32, 0xa01u32);
    core::ptr::write_volatile(0x2fc84u32 as *mut u32, base);
    core::ptr::write_volatile(0x2fcbcu32 as *mut u32, base.wrapping_add(size));
    let fresh79 = 0x28000u32 as *mut u32;
    core::ptr::write_volatile(
        fresh79,
        core::ptr::read_volatile::<u32>(fresh79 as *const u32) | 0x2000u32,
    );
    let fresh80 = 0x28000u32 as *mut u32;
    core::ptr::write_volatile(
        fresh80,
        core::ptr::read_volatile::<u32>(fresh80 as *const u32) | 0x4000u32,
    );
    let fresh81 = 0x28000u32 as *mut u32;
    core::ptr::write_volatile(
        fresh81,
        core::ptr::read_volatile::<u32>(fresh81 as *const u32) & !0x10u32,
    );
    core::ptr::write_volatile(
        0x28008u32 as *mut u32,
        core::ptr::read_volatile(0x28008u32 as *mut u32) & !0x3ffu32 | 70u32,
    );
    let fresh82 = 0x28008u32 as *mut u32;
    core::ptr::write_volatile(
        fresh82,
        core::ptr::read_volatile::<u32>(fresh82 as *const u32) | 0xf000u32,
    );
    core::ptr::write_volatile(0x2800cu32 as *mut u32, 70u32);
    core::ptr::write_volatile(0x28010u32 as *mut u32, 62u32 | 62u32 << 8);
    core::ptr::write_volatile(0x28014u32 as *mut u32, 30u32);
    core::ptr::write_volatile(0x28018u32 as *mut u32, 20u32 | 20u32 << 8);
    core::ptr::write_volatile(0x28028u32 as *mut u32, 0u32);
    core::ptr::write_volatile(0x2804cu32 as *mut u32, 0u32);
}

pub(super) unsafe fn fm1_ble_irqs_hold(hold: i32) {
    static mut irq: [u8; 2] = [FM1_IRQ_BLE_EVENT as u8, FM1_IRQ_BLE_RX as u8];
    let mut i: u32 = 0;
    i = 0;
    while i < 2 {
        let bit: u32 = 1u32 << (irq[i as usize] as u32 & 7u32).wrapping_mul(4);
        if hold != 0 {
            let fresh85 = 0x1eef100u32
                .wrapping_add(4u32.wrapping_mul((irq[i as usize] as i32 >> 3) as u32))
                as *mut u32;
            core::ptr::write_volatile(
                fresh85,
                core::ptr::read_volatile::<u32>(fresh85 as *const u32) & !bit,
            );
        } else {
            let fresh86 = 0x1eef100u32
                .wrapping_add(4u32.wrapping_mul((irq[i as usize] as i32 >> 3) as u32))
                as *mut u32;
            core::ptr::write_volatile(
                fresh86,
                core::ptr::read_volatile::<u32>(fresh86 as *const u32) | bit,
            );
        }
        i = i.wrapping_add(1);
    }
}

pub(super) unsafe fn fm1_ble_irq_attach(prio: u32) {
    fm1_irq_attach(FM1_IRQ_BLE_EVENT, &raw const isr_ble_event, prio);
    fm1_irq_attach(FM1_IRQ_BLE_RX, &raw const isr_ble_rx, prio);
}

static mut rfs: u8 = 0;

pub(super) unsafe fn rfs_rf_up(
    x106: *const u8,
    x107: *const u8,
    x108: *const u8,
    x187: *const u8,
) -> i32 {
    if rfs as i32 & RFS_RF as i32 != 0 {
        return 0;
    }
    fm1_ble_rf_init(x106, x107, x108, x187);
    rfs = (rfs as i32 | RFS_RF as i32) as u8;
    return 1;
}

pub(super) unsafe fn rfs_le_ble(base: u32, size: u32) {
    fm1_ble_bb_init(base, size);
    rfs = (rfs as i32 | RFS_LE_BLE as i32) as u8;
}

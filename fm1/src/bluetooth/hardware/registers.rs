// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! WL82 clocks, interrupt vectors, and baseband register access.

#![allow(unsafe_op_in_unsafe_fn)]

use super::baseband::{ble_pll_storage, ble_pll_storage_Inner};
use super::calibration::{TrimRecord, fm1_rf_cal_on, fm1_rfc_trimmed};
use super::rf::{fm1_ble_rf_run, fm1_ble_rf_section};
use super::tables::ble_rf_agc;
use super::{Radio, isr_ble_event, isr_ble_rx, sync_peripherals};
use crate::time::{Timers, cycles, wait_cycles};
pub(super) const FM1_IRQ_BLE_EVENT: u32 = wl82_pac::Interrupt::BLE_EVENT as u32;
pub(super) const FM1_IRQ_BLE_RX: u32 = wl82_pac::Interrupt::BLE_RX as u32;
const RFS_LE_BLE: u8 = 2;
const RFS_RF: u8 = 1;

fn vector_slot(n: u32) -> *mut u32 {
    // The reserved vector table is outside Rust allocations. As in RTICX,
    // compute the address without requiring an in-bounds pointer offset.
    const VECTORS: *mut u32 = core::ptr::without_provenance_mut(0x01c7_fe00);
    VECTORS.wrapping_add(n as usize)
}

unsafe fn fm1_irq_attach(n: u32, entry: *const u8, prio: u32) {
    let sh: u32 = (n & 7u32).wrapping_mul(4);
    core::ptr::write_volatile(vector_slot(n), entry as usize as u32);
    core::ptr::write_volatile(
        0x1eef100u32.wrapping_add(4u32.wrapping_mul(n >> 3)) as *mut u32,
        core::ptr::read_volatile(0x1eef100u32.wrapping_add(4u32.wrapping_mul(n >> 3)) as *mut u32)
            & !(0xfu32 << sh)
            | ((prio & 7u32) << 1 | 1u32) << sh,
    );
}

pub(super) const CYCLES_PER_US: u32 = Timers::CRYSTAL_HZ / 1_000_000;

// The radio uses the free-running crystal counter even when the panel
// changes the TIMER5 interrupt rate. Subtract before rounding so a wrap
// between samples still yields the correct elapsed time.
pub(super) fn elapsed_us(start: u32) -> u32 {
    cycles().wrapping_sub(start) / CYCLES_PER_US
}

pub(super) fn delay_us(us: u32) {
    wait_cycles(us.wrapping_mul(CYCLES_PER_US));
}

// COLCMD addresses a 16-bit cell of the baseband link table. The operation
// occupies the low nibble, the link starts at bit 4, and the column at bit 10.
const COL_WRITE: u32 = 5;
const COL_READ: u32 = 2;

const fn column_command(link: u32, col: u32, operation: u32) -> u32 {
    (col << 10) | (link << 4) | operation
}

#[inline(always)]
pub(super) unsafe fn fm1_ble_col_wr(radio: &mut Radio, link: u32, col: u32, data: u32) {
    let bb = &radio.baseband;
    // SAFETY: The driver selects a valid link and column. Write only the
    // low halfword and make it visible before issuing the write command.
    unsafe {
        bb.coldata().write_with_zero(|w| w.bits(data & 0xffff));
        sync_peripherals();
        bb.colcmd()
            .write_with_zero(|w| w.bits(column_command(link, col, COL_WRITE)));
    }
}

#[inline(always)]
pub(super) unsafe fn fm1_ble_col_rd(radio: &mut Radio, link: u32, col: u32) -> u32 {
    let bb = &radio.baseband;
    // SAFETY: The driver selects a valid cell. Complete the command before
    // sampling COLRES so we cannot read the result of the previous command.
    unsafe {
        bb.colcmd()
            .write_with_zero(|w| w.bits(column_command(link, col, COL_READ)));
    }
    sync_peripherals();
    u32::from(bb.colres().read().data().bits())
}

// The primary interrupt group uses one bit per link for events and
// another eight bits higher for received packets. The second group
// pairs each enable with an acknowledge bit at the same spacing.
const fn event_irq(link: u32) -> u32 {
    1 << link
}

const fn rx_irq(link: u32) -> u32 {
    0x100 << link
}

pub(super) unsafe fn fm1_ble_link_stop(radio: &mut Radio, link: u32, max_us: u32) -> u32 {
    let mask = event_irq(link) | rx_irq(link);
    // SAFETY: Column 14 stops the selected link. Mask only its two sources
    // in each group and acknowledge them with a direct write to IACK.
    unsafe { fm1_ble_col_wr(radio, link, 14, 0) };
    let bb = &radio.baseband;
    // SAFETY: This driver owns both enable registers and the link.
    unsafe {
        bb.ien().modify(|r, w| w.bits(r.bits() & !mask));
        bb.g2en().modify(|r, w| w.bits(r.bits() & !mask));
        bb.iack().write_with_zero(|w| w.bits(mask));
    }

    // TIMER4 runs at 24 MHz. Bound the poll count as well as the elapsed
    // time so a stalled timer cannot block the radio indefinitely.
    let span = max_us.wrapping_mul(CYCLES_PER_US);
    let mut polls = max_us.wrapping_mul(64).wrapping_add(1);
    let mut elapsed = 0;
    let start = cycles();
    while bb.stat().read().busy().bit_is_set() {
        elapsed = cycles().wrapping_sub(start);
        if elapsed >= span {
            break;
        }
        polls = polls.wrapping_sub(1);
        if polls == 0 {
            break;
        }
    }
    if polls == 0 {
        elapsed = span;
    }
    // SAFETY: Clear any late interrupts with just the same two W1C bits.
    unsafe { bb.iack().write_with_zero(|w| w.bits(mask)) };
    elapsed / CYCLES_PER_US
}

pub(super) unsafe fn fm1_ble_link_irqs_on(radio: &mut Radio, link: u32) {
    let bb = &radio.baseband;
    let event = event_irq(link);
    let rx = rx_irq(link);
    let both = event | rx;
    // SAFETY: The driver uses one active link. Preserve the staged enable
    // sequence and the two distinct write-one-to-clear acknowledgements.
    unsafe {
        bb.iack().write_with_zero(|w| w.bits(event));
        bb.iack().write_with_zero(|w| w.bits(both));
        bb.g2en().write_with_zero(|w| w.bits(rx));
        bb.ien().modify(|r, w| w.bits(r.bits() | event));
        bb.ien().modify(|r, w| w.bits(r.bits() | both));
        bb.g2en().write_with_zero(|w| w.bits(both));
    }
}

#[inline(always)]
pub(super) unsafe fn fm1_ble_rx_pending(radio: &mut Radio, link: u32) -> i32 {
    let bb = &radio.baseband;
    let enabled = bb.ien().read().bits();
    let pending = bb.ipnd().read().bits();
    i32::from(enabled & pending & rx_irq(link) != 0)
}

#[inline(always)]
pub(super) unsafe fn fm1_ble_rx_ack(radio: &mut Radio, link: u32) {
    let bb = &radio.baseband;
    // SAFETY: IACK clears only the source selected by the written one bit.
    unsafe { bb.iack().write_with_zero(|w| w.bits(rx_irq(link))) };
}

#[inline(always)]
pub(super) unsafe fn fm1_ble_event_ack(radio: &mut Radio, link: u32) {
    let bb = &radio.baseband;
    // SAFETY: Acknowledge just the event and leave a pending RX intact.
    unsafe { bb.iack().write_with_zero(|w| w.bits(event_irq(link))) };
}

pub(super) unsafe fn fm1_ble_event_tail(radio: &mut Radio, link: u32) {
    let bb = &radio.baseband;
    let enabled = bb.g2en().read().bits();
    let pending = bb.g2pnd().read().bits();
    if enabled & pending & event_irq(link) != 0 {
        // SAFETY: Preserve the enables while acknowledging this link
        // in the upper bank of the second interrupt group.
        unsafe { bb.g2en().modify(|r, w| w.bits(r.bits() | rx_irq(link))) };
    }
    if bb.stat().read().flag().bit_is_set() {
        // SAFETY: STAT mixes status and command bits. Write only the
        // command at bit 6, never the status bits read above.
        unsafe { bb.stat().write_with_zero(|w| w.bits(0x40)) };
    }
}

#[inline(always)]
pub(super) fn fm1_ble_rng32(radio: &Radio) -> u32 {
    let first = radio.rng.word0().read().bits();
    let second = radio.rng.word1().read().bits();
    first ^ second.wrapping_mul(0x9e37_79b9)
}

#[cfg_attr(fm1, unsafe(link_section = ".fm1_radio"))]
static mut pll_storage: ble_pll_storage =
    ble_pll_storage(ble_pll_storage_Inner { words: [0; 243] });

unsafe fn fm1_ble_rf_init(
    clock: &mut crate::bluetooth::RfClock,
    x106: *const u8,
    x107: *const u8,
    x108: *const u8,
    x187: *const u8,
) {
    let mut i: u32 = 0;
    // Keep the measured record separate from the script's factory inputs
    // and off the startup stack. Lend it only for this radio initialization.
    static mut MEASURED: TrimRecord = TrimRecord::new();
    // SAFETY: Startup owns the only radio, on CPU0 before CPU1 starts and
    // with both radio vectors masked. No reference survives this call.
    let record = unsafe { &mut *(&raw mut MEASURED) };
    fm1_ble_rf_run(x106, x107, x108, x187, record);
    fm1_ble_rf_section(14);
    clock.select();
    delay_us(100);
    let fresh74 = 0x14000u32 as *mut u32;
    core::ptr::write_volatile(
        fresh74,
        core::ptr::read_volatile::<u32>(fresh74 as *const u32) | 1u32 << 7,
    );
    delay_us(100);
    core::ptr::write_volatile(
        0x14000u32 as *mut u32,
        core::ptr::read_volatile(0x14000u32 as *mut u32) & !(0x1fu32 << 16) | 0xcu32 << 16,
    );
    delay_us(100);
    let fresh75 = 0x14000u32 as *mut u32;
    core::ptr::write_volatile(
        fresh75,
        core::ptr::read_volatile::<u32>(fresh75 as *const u32) | 1u32,
    );
    delay_us(100);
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
        (c08, c10) = record.bluetooth(c08, c10);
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

unsafe fn fm1_ble_bb_init(radio: &mut Radio, base: u32, size: u32) {
    use crate::registers::{read, write};

    let bb = &radio.baseband;
    // The RF gate and DMA window reside outside the baseband register
    // block. Program the window after starting the block and before the
    // remaining CON transitions.
    write(0x2fc80, read(0x2fc80) | 1);
    // SAFETY: The caller owns the idle radio during initialization. Both
    // words are complete WL82 startup values, independent of reset state.
    unsafe {
        bb.con().write_with_zero(|w| w.bits(1));
        bb.t34().write_with_zero(|w| w.bits(0xa01));
    }
    write(0x2fc84, base);
    write(0x2fcbc, base.wrapping_add(size));

    // SAFETY: Keep each hardware transition separate. These are the
    // original WL82 timing values, with both IRQ groups disabled until
    // the driver programs the first link.
    unsafe {
        bb.con().modify(|r, w| w.bits(r.bits() | 0x2000));
        bb.con().modify(|r, w| w.bits(r.bits() | 0x4000));
        bb.con().modify(|r, w| w.bits(r.bits() & !0x10));
        bb.t08().modify(|r, w| w.bits((r.bits() & !0x3ff) | 70));
        bb.t08().modify(|r, w| w.bits(r.bits() | 0xf000));
        bb.t0c().write_with_zero(|w| w.bits(70));
        bb.t10().write_with_zero(|w| w.bits(62 | 62 << 8));
        bb.t14().write_with_zero(|w| w.bits(30));
        bb.t18().write_with_zero(|w| w.bits(20 | 20 << 8));
        bb.ien().write_with_zero(|w| w.bits(0));
        bb.g2en().write_with_zero(|w| w.bits(0));
    }
}

pub(super) unsafe fn fm1_ble_irqs_hold(hold: i32) {
    // Each register packs eight 4-bit IRQ fields. The low bit of each
    // field enables the interrupt. Preserve all priority bits.
    for irq in [FM1_IRQ_BLE_EVENT, FM1_IRQ_BLE_RX] {
        let reg = (0x1eef100 + 4 * (irq >> 3)) as *mut u32;
        let bit = 1u32 << ((irq & 7) * 4);
        let value = core::ptr::read_volatile(reg);
        core::ptr::write_volatile(reg, if hold != 0 { value & !bit } else { value | bit });
    }
}

pub(super) unsafe fn fm1_ble_irq_attach(prio: u32) {
    fm1_irq_attach(FM1_IRQ_BLE_EVENT, &raw const isr_ble_event, prio);
    fm1_irq_attach(FM1_IRQ_BLE_RX, &raw const isr_ble_rx, prio);
}

static mut rfs: u8 = 0;

pub(super) unsafe fn rfs_rf_up(
    clock: &mut crate::bluetooth::RfClock,
    x106: *const u8,
    x107: *const u8,
    x108: *const u8,
    x187: *const u8,
) -> i32 {
    if rfs & RFS_RF != 0 {
        return 0;
    }
    fm1_ble_rf_init(clock, x106, x107, x108, x187);
    rfs |= RFS_RF;
    1
}

pub(super) unsafe fn rfs_le_ble(radio: &mut Radio, base: u32, size: u32) {
    // SAFETY: CPU0 holds the only radio during startup and the DMA
    // window covers the driver's reserved baseband storage.
    unsafe {
        fm1_ble_bb_init(radio, base, size);
        rfs |= RFS_LE_BLE;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ble_vector_addresses() {
        // Exercise both nonzero offsets without touching the hardware.
        assert_eq!(vector_slot(FM1_IRQ_BLE_EVENT).addr(), 0x01c7_feb4);
        assert_eq!(vector_slot(FM1_IRQ_BLE_RX).addr(), 0x01c7_fe74);
    }

    #[test]
    fn baseband_command_and_interrupt_encodings() {
        // The driver starts and stops link 0 through column 14 and
        // reads its event counter from column 3.
        assert_eq!(column_command(0, 14, COL_WRITE), 0x3805);
        assert_eq!(column_command(0, 3, COL_READ), 0x0c02);
        assert_eq!(column_command(1, 3, COL_READ), 0x0c12);
        assert_eq!(event_irq(0), 0x001);
        assert_eq!(rx_irq(0), 0x100);
        assert_eq!(event_irq(1) | rx_irq(1), 0x202);
    }
}

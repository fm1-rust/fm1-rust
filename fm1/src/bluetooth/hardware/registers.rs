// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! WL82 clocks, interrupt vectors, and baseband register access.

#![allow(unsafe_op_in_unsafe_fn)]

use super::rf::{Rf, Trims};
use super::tables::ble_rf_agc;
use super::{Radio, isr_ble_event, isr_ble_rx, sync_peripherals};
use crate::time::{Timers, cycles, wait_cycles};
pub(super) const FM1_IRQ_BLE_EVENT: u32 = wl82_pac::Interrupt::BLE_EVENT as u32;
pub(super) const FM1_IRQ_BLE_RX: u32 = wl82_pac::Interrupt::BLE_RX as u32;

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

// Only this table crosses the DMA boundary. Keep its 81 three-word
// entries contiguous and the alignment padding after the last entry.
#[repr(C, align(32))]
struct PllTable([[u32; 3]; 81]);

const _: () = assert!(align_of::<PllTable>() == 32);

#[cfg_attr(fm1, unsafe(link_section = ".fm1_stage"))]
static mut PLL: PllTable = PllTable([[0; 3]; 81]);

/// Finish the V15 program with the clock switch, PLL table, and AGC load.
/// CPU0 must own the radio, with the radio interrupts and DMA still idle.
pub(super) unsafe fn rfs_rf_up(clock: &mut crate::bluetooth::RfClock, rf: &mut Rf, trims: &Trims) {
    use crate::registers::{read, write};

    if rf.ran() {
        return;
    }
    rf.run(trims);
    rf.section(14);
    clock.select();

    // These are separate transitions. Allow 100 us to settle after each.
    delay_us(100);
    write(0x14000, read(0x14000) | (1 << 7));
    delay_us(100);
    write(0x14000, (read(0x14000) & !(0x1f << 16)) | (0xc << 16));
    delay_us(100);
    write(0x14000, read(0x14000) | 1);
    delay_us(100);
    write(0x2fc40, read(0x2fc40) | (1 << 10));
    write(0x20000, 0xc000_0000);
    write(0x2fc40, 0xffff);
    write(0x2fc40, 0xfcfd);
    write(0x2fc78, 0xf);
    write(0x2fc78, 0x3ff);

    // Each PLL entry occupies three words. Repeat the channel number in
    // the low two bytes of the first word, and clear both remaining words.
    let pll = &raw mut PLL;
    // SAFETY: CPU0 has exclusive access until it publishes the DMA address.
    // No Rust reference survives the handoff to the radio.
    let table = unsafe { &mut (*pll).0 };
    for (channel, entry) in table.iter_mut().enumerate() {
        let channel = channel as u32;
        *entry = [channel | (channel << 8), 0, 0];
    }
    write(0x2fc88, crate::registers::bus_address(pll));

    write(0x2fd98, 0);
    for &gain in &ble_rf_agc {
        write(0x2fd9c, gain);
    }
    write(0x2fc20, 0);
    write(0x2fd80, 0xf0000);
    write(0x2fd84, 0x1872_bf14);
    write(0x2fd88, 0x1872_bf55);
    write(0x2fd8c, 0x1872_bf00);
    write(0x2fd90, 0);
    write(0x2fd94, 0);
    write(0x2fd80, 0xf0001);
    write(0x2fc7c, read(0x2fc7c) | 1);
    write(0x2fc48, 0xb9);
    write(0x2fc00, 0xff_d144);
    write(0x2fc04, 0x4e14_3cdf);

    let (c08, c10) = rf.bluetooth(0x0310_0000, 0x8000_8080);
    write(0x2fc08, c08);
    write(0x2fc0c, 0x8080_8080);
    write(0x2fc10, c10);
    write(0x2fc14, 0x80);
    write(0x2fc18, 0);
    write(0x2fc1c, 0);
    write(0x2fc20, 0x3655_5537);
    write(0x2fc24, 0x34041);
    write(0x2fc28, 0x5c000);
    write(0x2fc98, 0x0236_0236);
    write(0x2fc9c, 0x3636_0008);
    write(0x2fca0, 0x3636);
    rf.section(15);
}

pub(super) unsafe fn rfs_le_ble(radio: &mut Radio, base: u32, size: u32) {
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

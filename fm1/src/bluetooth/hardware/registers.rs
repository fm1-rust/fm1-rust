// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! WL82 clocks, interrupt vectors, and baseband register access.

use super::rf::{Rf, Trims};
use super::tables::ble_rf_agc;
use super::{Radio, sync_peripherals};
use crate::registers::{read, write};
use crate::time::{Timers, cycles, wait_cycles};
use wl82_pac::Interrupt::{self, BLE_EVENT, BLE_RX};

fn vector_slot(irq: Interrupt) -> usize {
    // One aligned word per source in the reserved CPU0 vector table.
    0x01c7_fe00 + 4 * irq as usize
}

// Each CPU0 configuration word packs eight sources. Each four-bit field
// starts with the enable bit, followed by the three priority bits.
fn irq_field(irq: Interrupt) -> (usize, usize) {
    let source = irq as usize;
    (0x01ee_f100 + 4 * (source / 8), 4 * (source % 8))
}

#[cfg(any(fm1, test))]
pub(super) fn irqs_assigned() -> bool {
    [BLE_RX, BLE_EVENT].into_iter().any(|irq| {
        let (word, shift) = irq_field(irq);
        read(word) & (1 << shift) != 0
    })
}

/// # Safety
/// CPU0 must own both unused vectors with interrupts masked. The entries
/// must save interrupted state and return with `rti`, as in ble_entry.S.
pub(super) unsafe fn install_irqs(event: *const u8, rx: *const u8) {
    // Both handlers share radio state and must run at the same priority.
    // The WL82 stores priority 2 directly. RTICX would call this level 3.
    const PRIORITY: u32 = 2;
    const ENABLED: u32 = (PRIORITY << 1) | 1;
    for (irq, entry) in [(BLE_EVENT, event), (BLE_RX, rx)] {
        write(vector_slot(irq), crate::registers::bus_address(entry));
        let (word, shift) = irq_field(irq);
        let others = read(word) & !(0xf << shift);
        write(word, others | (ENABLED << shift));
    }
}

/// Save only the enable bits. Other sources sharing these words can
/// change while the foreground owns the radio.
pub(super) struct IrqMask([bool; 2]);

impl IrqMask {
    pub(super) const MASKED: Self = Self([false; 2]);
    pub(super) const ENABLED: Self = Self([true; 2]);

    /// # Safety
    /// CPU0 must own both vectors. Publish the handler and release all
    /// foreground borrows before enabling either vector.
    pub(super) unsafe fn replace(self) -> Self {
        crate::registers::with_interrupts_masked(|| {
            let mut previous = [false; 2];
            for (index, irq) in [BLE_EVENT, BLE_RX].into_iter().enumerate() {
                let (word, shift) = irq_field(irq);
                let enable = 1 << shift;
                let value = read(word);
                previous[index] = value & enable != 0;
                write(
                    word,
                    (value & !enable) | (u32::from(self.0[index]) << shift),
                );
            }
            Self(previous)
        })
    }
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
    // SAFETY: The caller owns this link and selects a valid column.
    unsafe { write_column(&mut radio.baseband, link, col, data) }
}

unsafe fn write_column(bb: &mut wl82_pac::Baseband, link: u32, col: u32, data: u32) {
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

#[derive(Debug, PartialEq, Eq)]
pub(super) struct StopTimeout {
    pub(super) elapsed_us: u32,
}

// Only a clear BUSY sample confirms idle. Bound both TIMER4 time and
// polling work, even if the crystal counter stalls. The inherited limit
// of 64 polls per microsecond is a fallback, not a timing calibration.
fn wait_idle(
    max_us: u16,
    mut busy: impl FnMut() -> bool,
    mut now: impl FnMut() -> u32,
) -> Result<u32, StopTimeout> {
    // The longest wait is 40 ms. Both products fit in u32, and a
    // wrapping subtraction spans a TIMER4 rollover at 24 MHz.
    let span = u32::from(max_us) * CYCLES_PER_US;
    let mut polls = u32::from(max_us) * 64 + 1;
    let start = now();
    while busy() {
        let elapsed = now().wrapping_sub(start);
        polls -= 1;
        if elapsed >= span || polls == 0 {
            return Err(StopTimeout {
                elapsed_us: elapsed / CYCLES_PER_US,
            });
        }
    }
    Ok(now().wrapping_sub(start) / CYCLES_PER_US)
}

/// # Safety
/// The caller must own link zero and leave its DMA memory untouched on error.
pub(super) unsafe fn stop_link(
    bb: &mut wl82_pac::Baseband,
    max_us: u16,
) -> Result<u32, StopTimeout> {
    let mask = event_irq(0) | rx_irq(0);
    // SAFETY: Column 14 stops the selected link. Mask only its two sources
    // in each group and acknowledge them with a direct write to IACK.
    unsafe { write_column(bb, 0, 14, 0) };
    // SAFETY: This driver owns both enable registers and the link.
    unsafe {
        bb.ien().modify(|r, w| w.bits(r.bits() & !mask));
        bb.g2en().modify(|r, w| w.bits(r.bits() & !mask));
        bb.iack().write_with_zero(|w| w.bits(mask));
    }

    // Publish the stop and masks before trusting the status register.
    sync_peripherals();
    let result = wait_idle(max_us, || bb.stat().read().busy().bit_is_set(), cycles);
    // SAFETY: Clear any late interrupts with just the same two W1C bits.
    unsafe { bb.iack().write_with_zero(|w| w.bits(mask)) };
    sync_peripherals();
    result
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
pub(super) fn fm1_ble_rx_pending(radio: &Radio, link: u32) -> bool {
    let bb = &radio.baseband;
    let enabled = bb.ien().read().bits();
    let pending = bb.ipnd().read().bits();
    enabled & pending & rx_irq(link) != 0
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

#[cfg_attr(fm1, unsafe(link_section = ".fm1_radio"))]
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stop_waits_for_idle_across_timer_wrap() {
        let mut samples = [true, true, false].into_iter();
        let mut ticks = [u32::MAX - 11, 0, 12, 36].into_iter();
        assert_eq!(
            wait_idle(
                200,
                || samples.next().expect("BUSY sample"),
                || ticks.next().expect("timestamp")
            ),
            Ok(2)
        );
        assert_eq!(samples.next(), None);
    }

    #[test]
    fn reopening_an_active_scan_allows_a_window_only_outside_ble_dispatch() {
        use super::super::{Mode, baseband::Stop};

        // BUSY can persist for at least 750 us after stopping a scan.
        let wait = |budget| {
            let mut polls = 0;
            let mut ticks = 0;
            wait_idle(
                budget,
                || {
                    polls += 1;
                    polls <= 750
                },
                || {
                    ticks += CYCLES_PER_US;
                    ticks
                },
            )
        };
        assert_eq!(wait(Stop::Open.budget_us(Mode::Scanning, false)), Ok(751));
        let timeout = Err(StopTimeout { elapsed_us: 200 });
        assert_eq!(wait(Stop::Open.budget_us(Mode::Scanning, true)), timeout);
        assert_eq!(wait(Stop::Open.budget_us(Mode::Off, false)), timeout);
        for (mode, stop) in [
            (Mode::Scanning, Stop::Scanning),
            (Mode::Advertising, Stop::Advertising),
            (Mode::Initiating, Stop::Initiating),
            (Mode::Connected, Stop::Connected),
        ] {
            assert_eq!(
                Stop::Open.budget_us(mode, false),
                stop.budget_us(mode, false)
            );
            assert_eq!(Stop::Open.budget_us(mode, true), 200);
        }
    }

    #[test]
    fn stop_does_not_accept_a_late_completion() {
        let mut samples = [true, true, false].into_iter();
        let mut ticks = [0, 4_799, 4_800].into_iter();
        assert_eq!(
            wait_idle(
                200,
                || samples.next().expect("BUSY sample"),
                || ticks.next().expect("timestamp")
            ),
            Err(StopTimeout { elapsed_us: 200 })
        );
        assert_eq!(samples.next(), Some(false));
    }

    #[test]
    fn frozen_timer_cannot_make_a_busy_link_look_idle() {
        let mut polls = 0;
        let result = wait_idle(
            200,
            || {
                polls += 1;
                true
            },
            || 7,
        );
        assert_eq!(result, Err(StopTimeout { elapsed_us: 0 }));
        assert_eq!(polls, 12_801);
    }

    #[test]
    fn ble_vectors_and_priority_survive_masking() {
        // Sources 45 and 29 both occupy bits 20..23 in different words.
        // Seed disabled priorities and distinct neighboring IRQs.
        const EVENT: usize = 0x01ee_f114;
        const RX: usize = 0x01ee_f10c;
        write(EVENT, 0xabe1_2345);
        write(RX, 0xcd26_7890);
        assert!(!irqs_assigned());

        // SAFETY: The thread-local register fixture records the two
        // synthetic handler addresses without invoking either one.
        unsafe {
            install_irqs(
                core::ptr::without_provenance(0x1000),
                core::ptr::without_provenance(0x2000),
            );
        }
        assert_eq!(read(0x01c7_feb4), 0x1000);
        assert_eq!(read(0x01c7_fe74), 0x2000);
        assert_eq!(read(EVENT), 0xab51_2345);
        assert_eq!(read(RX), 0xcd56_7890);

        // SAFETY: Both simulated sources remain private to this test.
        let outer = unsafe { IrqMask::MASKED.replace() };
        assert!(!irqs_assigned());
        assert_eq!(read(EVENT), 0xab41_2345);
        assert_eq!(read(RX), 0xcd46_7890);
        // SAFETY: The fixture never dispatches the simulated handlers.
        unsafe { outer.replace() };
        assert_eq!(read(EVENT), 0xab51_2345);
        assert_eq!(read(RX), 0xcd56_7890);

        // Either occupied vector alone must block startup.
        write(RX, 0xcd46_7890);
        assert!(irqs_assigned());
        // SAFETY: A nested foreground call must not enable RX or
        // overwrite a neighbor changed while the radio was masked.
        unsafe {
            let saved = IrqMask::MASKED.replace();
            write(EVENT, read(EVENT) ^ 1);
            saved.replace();
        }
        assert_eq!(read(EVENT), 0xab51_2344);
        assert_eq!(read(RX), 0xcd46_7890);
        write(EVENT, 0xab41_2345);
        write(RX, 0xcd56_7890);
        assert!(irqs_assigned());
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

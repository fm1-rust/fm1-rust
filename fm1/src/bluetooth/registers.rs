// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! WL82 Bluetooth modem, interrupt vectors, and baseband register access.

use super::agc::AGC;
use super::{Radio, sync_peripherals};
pub(super) use crate::radio::{CYCLES_PER_US, elapsed_us};
use crate::registers::{read, write};
use crate::time::cycles;
use core::sync::atomic::{Ordering, compiler_fence};
use wl82_pac::Interrupt::{self, BLE_EVENT, BLE_RX};

pub(super) fn compiler_barrier() {
    compiler_fence(Ordering::SeqCst);
}

#[allow(
    clippy::arithmetic_side_effects,
    reason = "All interrupt numbers fit the CPU0 vector table"
)]
fn vector_slot(irq: Interrupt) -> usize {
    // One aligned word per source in the reserved CPU0 vector table.
    0x01c7_fe00 + 4 * irq as usize
}

// Each CPU0 configuration word packs eight sources. Each four-bit field
// starts with the enable bit, followed by the three priority bits.
#[allow(
    clippy::arithmetic_side_effects,
    reason = "All interrupt numbers fit the CPU0 configuration bank"
)]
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

// One CPU0 radio owns one hardware link. The command word places the
// operation in bits 0..3, link zero in bits 4..9, and the column at bit 10.
pub(super) struct Link(wl82_pac::Baseband);

const fn column_command(column: u8, operation: u32) -> u32 {
    ((column as u32) << 10) | operation
}

const COL_WRITE: u32 = 5;
const NEXT_EVENT: u32 = column_command(3, 2);

// Advertising, scanning, and initiating use the same anchor sequence.
// Keep both writes of column zero. Only the second pair starts the link.
// Spelling out the writes avoids a table copy on the pi32v2 IRQ stack.
#[inline(always)]
fn start_anchor(mut write: impl FnMut(u8, u32)) {
    write(7, 0);
    write(0, 0);
    write(14, 0);
    write(0, 0);
    write(14, 0x8000);
}

// IEN pairs event and receive bits eight positions apart. G2EN pairs
// the corresponding enable and acknowledgement bits at the same spacing.
const EVENT: u32 = 1;
const RX: u32 = 1 << 8;
const BOTH: u32 = EVENT | RX;

#[derive(Debug, PartialEq, Eq)]
pub(super) struct StopTimeout {
    pub(super) elapsed_us: u32,
}

// Only a clear BUSY sample confirms idle. Bound both TIMER4 time and
// polling work, even if the crystal counter stalls. The inherited limit
// of 64 polls per microsecond is a fallback, not a timing calibration.
#[allow(
    clippy::arithmetic_side_effects,
    reason = "The u16 budget fits in u32 ticks and the poll count stops at zero"
)]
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

impl Link {
    /// Host replays model SRAM transitions without issuing MMIO commands.
    ///
    /// # Safety
    /// Serialize link access under the replay lock and pass a valid column
    /// and value, as required by the hardware implementation.
    #[cfg(all(test, not(fm1)))]
    pub(super) unsafe fn write_column(&mut self, _: u8, _: u32) {}

    #[cfg(any(fm1, test, kani))]
    pub(super) fn new(bb: wl82_pac::Baseband) -> Self {
        Self(bb)
    }

    /// Write the low halfword of a link table entry.
    ///
    /// # Safety
    /// CPU0 must serialize the command with both handlers and choose a
    /// column and value valid for the current role and DMA state.
    #[inline(always)]
    #[allow(
        clippy::cast_possible_truncation,
        reason = "Each column holds the low 16 bits"
    )]
    #[cfg(any(fm1, not(test)))]
    pub(super) unsafe fn write_column(&mut self, column: u8, data: u32) {
        // SAFETY: The caller owns the selected entry. The PAC writes a
        // 32-bit word with only DATA populated. Order it before COLCMD
        // so the command cannot pick up the preceding entry's data.
        unsafe {
            self.0
                .coldata()
                .write_with_zero(|w| w.data().bits(data as u16));
            sync_peripherals();
            self.0
                .colcmd()
                .write_with_zero(|w| w.bits(column_command(column, COL_WRITE)));
        }
    }

    /// # Safety
    /// Only the active connection's event handler may issue this command.
    pub(super) unsafe fn next_event(&mut self) -> u16 {
        // SAFETY: The handler owns the command port. Column three is
        // the next event number. Complete the read before sampling COLRES.
        unsafe { self.0.colcmd().write_with_zero(|w| w.bits(NEXT_EVENT)) };
        sync_peripherals();
        self.0.colres().read().data().bits()
    }

    /// # Safety
    /// The caller must serialize both vectors and leave the DMA arena
    /// reserved on error. Only an idle baseband permits reuse.
    pub(super) unsafe fn stop(&mut self, max_us: u16) -> Result<u32, StopTimeout> {
        // SAFETY: Zero in column 14 requests a stop for the sole link.
        unsafe { self.write_column(14, 0) };
        let bb = &self.0;
        // SAFETY: Both interrupt sources belong to this link. Mask them
        // in each group and acknowledge just those bits with a direct write.
        unsafe {
            bb.ien().modify(|r, w| w.bits(r.bits() & !BOTH));
            bb.g2en().modify(|r, w| w.bits(r.bits() & !BOTH));
            bb.iack().write_with_zero(|w| w.bits(BOTH));
        }

        // Publish the stop and masks before trusting the status register.
        sync_peripherals();
        let result = wait_idle(max_us, || bb.stat().read().busy().bit_is_set(), cycles);
        // SAFETY: The masks are still in effect. Clear any late interrupts
        // with the same two write-one-to-clear bits, even on timeout.
        unsafe { bb.iack().write_with_zero(|w| w.bits(BOTH)) };
        sync_peripherals();
        result
    }

    /// Arm advertising, scanning, or initiation at the initial anchor.
    ///
    /// # Safety
    /// CPU0 must exclude both handlers, program the role and both DMA
    /// slots on the stopped link, and publish them in role-specific order.
    /// After this call hardware can access the slots.
    pub(super) unsafe fn start_discovery(&mut self) {
        let bb = &self.0;
        // SAFETY: Both vectors belong to this link and cannot dispatch
        // during setup. Preserve the two distinct acknowledgements and
        // the staged enables before starting the schedule.
        unsafe {
            bb.iack().write_with_zero(|w| w.bits(EVENT));
            bb.iack().write_with_zero(|w| w.bits(BOTH));
            bb.g2en().write_with_zero(|w| w.bits(RX));
            bb.ien().modify(|r, w| w.bits(r.bits() | EVENT));
            bb.ien().modify(|r, w| w.bits(r.bits() | BOTH));
            bb.g2en().write_with_zero(|w| w.bits(BOTH));
        }

        start_anchor(|column, data| {
            // SAFETY: Both slots have been published. Only the final
            // column 14 command lets hardware start using them.
            unsafe { self.write_column(column, data) };
        });
    }

    pub(super) fn rx_pending(&self) -> bool {
        let enabled = self.0.ien().read().bits();
        let pending = self.0.ipnd().read().bits();
        enabled & pending & RX != 0
    }

    pub(super) fn ack_rx(&mut self) {
        // SAFETY: This handle owns link zero. IACK clears only the RX
        // source selected by the written one bit.
        unsafe { self.0.iack().write_with_zero(|w| w.bits(RX)) };
    }

    pub(super) fn ack_event(&mut self) {
        // SAFETY: This handle owns link zero. Acknowledge only the
        // event so the handler can still sample a pending RX.
        unsafe { self.0.iack().write_with_zero(|w| w.bits(EVENT)) };
    }

    pub(super) fn finish_event(&mut self) {
        let bb = &self.0;
        let enabled = bb.g2en().read().bits();
        let pending = bb.g2pnd().read().bits();
        if enabled & pending & EVENT != 0 {
            // SAFETY: This link owns the event. Preserve the enables
            // while acknowledging it in the upper bank of group two.
            unsafe { bb.g2en().modify(|r, w| w.bits(r.bits() | RX)) };
        }
        if bb.stat().read().flag().bit_is_set() {
            // SAFETY: STAT mixes status and command bits. Write only
            // the command at bit 6 after observing the flag.
            unsafe { bb.stat().write_with_zero(|w| w.bits(0x40)) };
        }
    }
}

#[inline(always)]
pub(super) fn random_word(radio: &Radio) -> u32 {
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

/// Install the Bluetooth PLL, gain table, and measured modem corrections.
///
/// # Safety
/// CPU0 must own the idle radio with both BLE vectors masked and have
/// exclusive access to `PLL` until its address is published. Keep the table
/// in DMA-accessible SRAM and leave it unchanged while the radio can read it.
pub(super) unsafe fn start_modem(rf: &crate::radio::Rf) {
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
    for (channel, entry) in (0u32..).zip(table) {
        *entry = [channel | (channel << 8), 0, 0];
    }
    // Publish ordinary SRAM writes before the first possible PLL fetch.
    compiler_barrier();
    sync_peripherals();
    write(0x2fc88, crate::registers::bus_address(pll));

    write(0x2fd98, 0);
    for &gain in &AGC {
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
}

/// # Safety
/// CPU0 must own the idle radio after RF setup with both BLE vectors masked.
/// `base` must be the 32-byte-aligned bus address of the cleared `BB.block`
/// and `size` its byte length excluding storage padding. The range must fit
/// without wrapping and remain reserved for radio DMA until reset.
pub(super) unsafe fn start_baseband(radio: &mut Radio, base: u32, size: u32) {
    use crate::registers::{read, write};

    let bb = &radio.link.0;
    // The RF gate and DMA window reside outside the baseband register
    // block. Program the window after starting the block and before the
    // remaining CON transitions.
    // Order the cleared baseband tail before even the first enable.
    compiler_barrier();
    sync_peripherals();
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
    fn bluetooth_modem_settles_and_publishes_the_pll_after_path_selection() {
        use crate::radio::{Rf, Startup, Trace};
        use crate::test_board::RadioEvent::{WaitCycles, Write};

        // Keep all cases in one test so the runner cannot start two
        // concurrent users of the DMA table. None selects reset trims.
        let run = |detector: Option<bool>| {
            // Poison every word before each run so neither reset zeros nor
            // a previous initialization can conceal a skipped store.
            // SAFETY: This test is the only host user of PLL. At this point
            // there are no live table borrows and no DMA or interrupt users.
            unsafe { PLL = PllTable([[u32::MAX; 3]; 81]) };
            let check_pll = |address| {
                assert_eq!(address, crate::registers::bus_address(&raw const PLL));
                // SAFETY: The model calls us synchronously at publication,
                // after the exclusive fill and before any further writes.
                // Copy the initialized entries without borrowing the static.
                let entries = unsafe { PLL.0 };
                for (channel, entry) in (0u8..).zip(entries) {
                    let first = u32::from_le_bytes([channel, channel, 0, 0]);
                    assert_eq!(entry, [first, 0, 0], "PLL channel {channel}");
                }
            };
            let events =
                crate::test_board::record_radio_start(detector == Some(true), check_pll, || {
                    let modem = |rf: &Rf| {
                        // SAFETY: Only this test touches PLL on the host.
                        // The register model has no interrupt or DMA readers.
                        unsafe { start_modem(rf) };
                    };
                    let startup = Startup::new();
                    if let Some(ready) = detector {
                        let calibrated = startup.configure(&mut Trace::default(), modem);
                        assert_eq!(calibrated, Ok(ready));
                    } else {
                        modem(&startup.enable_uncalibrated_path());
                    }
                });

            // At 24 MHz each 100 us wait is 2,400 crystal ticks. Pin the
            // four gaps individually, including the one before modem setup.
            let path = events
                .iter()
                .position(|event| matches!(event, Write(0x10010, _)))
                .expect("RF clock selection");
            let sequence = [
                Write(0x10010, 0x5aa5_3fff),
                WaitCycles(2_400),
                Write(0x14000, 0xa51f_0380),
                WaitCycles(2_400),
                Write(0x14000, 0xa50c_0380),
                WaitCycles(2_400),
                Write(0x14000, 0xa50c_0381),
                WaitCycles(2_400),
                Write(0x2fc40, 0x400),
            ];
            assert_eq!(events[path..].first_chunk(), Some(&sequence));
            assert!(
                events
                    .iter()
                    .any(|event| matches!(event, Write(0x2fc88, _)))
            );
            events
        };

        // Miri checks the unsafe table fill and publication on the short
        // path. Interpreting all the V15 polls exceeds the CI time limit.
        run(None);
        if cfg!(miri) {
            return;
        }

        // Reference traces from start_rf on 849fe51, with wait_cycles
        // requests interleaved with writes. Failed calibration must still
        // finish the path transitions, PLL setup, and modem corrections.
        let crc = crc::Crc::<u32>::new(&crc::CRC_32_ISO_HDLC);
        for (ready, count, expected) in [(true, 44_943, 0x8d1b_b2a6), (false, 135_501, 0xbb6a_a869)]
        {
            let events = run(Some(ready));
            assert_eq!(events.len(), count);

            // Encode each event as two little-endian words. An unaligned
            // address cannot name a WL82 register, so use all ones for a
            // wait. Normalize the independently checked PLL pointer.
            let mut digest = crc.digest();
            for event in events {
                let (address, value) = match event {
                    WaitCycles(span) => (u32::MAX, span),
                    Write(0x2fc88, _) => (0x2fc88, 0),
                    Write(addr, word) => (u32::try_from(addr).expect("WL82 address"), word),
                };
                digest.update(&address.to_le_bytes());
                digest.update(&value.to_le_bytes());
            }
            assert_eq!(digest.finalize(), expected);
        }
    }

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
    fn discovery_writes_the_anchor_twice_before_starting_link_zero() {
        let mut commands = heapless::Vec::<_, 5>::new();
        start_anchor(|column, data| {
            commands
                .push((column_command(column, COL_WRITE), data))
                .expect("five writes");
        });
        assert_eq!(
            commands.as_slice(),
            [(0x1c05, 0), (5, 0), (0x3805, 0), (5, 0), (0x3805, 0x8000)]
        );
    }

    #[test]
    fn baseband_command_and_interrupt_encodings() {
        // The driver starts and stops link 0 through column 14 and
        // reads its event counter from column 3.
        assert_eq!(column_command(14, COL_WRITE), 0x3805);
        assert_eq!(NEXT_EVENT, 0x0c02);
        assert_eq!(EVENT, 0x001);
        assert_eq!(RX, 0x100);
        assert_eq!(BOTH, 0x101);
    }
}

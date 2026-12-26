// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! WL82 double-buffered packet I/O. The radio sees offsets from the base
//! of the shared block. Handlers see only copies in CPU-owned storage.

use super::adapter::{Device, Radio};
use super::baseband::{BB, Baseband, RxBuffer, TxBuffer};
use super::state::{RxOrder, RxOrigin, TxSlot};
use super::{Mode, advertising, compiler_barrier, sync_peripherals};
use crate::bluetooth::Handler;
use crate::registers::ssync;
use core::mem::offset_of;
use core::ptr::{read_volatile, write_volatile};

// Hardware starts each payload 20 bytes into its slot. For received packets
// we reconstruct the two-byte header immediately before the payload.
const PAYLOAD: usize = 20;
const HEADER: usize = 2;

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) struct Report {
    pub(super) header: u16,
    data: u16,
    pub(super) status: u16,
}

impl Report {
    /// # Safety
    /// The serialized CPU0 radio handler must select a live descriptor (0 or 1).
    /// A sample alone does not grant access to payload memory.
    pub(super) unsafe fn read(index: usize) -> Self {
        // SAFETY: The link has two aligned descriptors in permanent SRAM.
        // Only copy the words. The radio can publish them separately.
        unsafe {
            Self {
                header: read_volatile(&raw const BB.block.cb.rxahdr[index]),
                data: read_volatile(&raw const BB.block.cb.rxdhdr[index]),
                status: read_volatile(&raw const BB.block.cb.rxstat[index]),
            }
        }
    }

    pub(super) fn kind(self) -> u8 {
        self.header.to_le_bytes()[0]
    }

    pub(super) fn len(self) -> u8 {
        self.data.to_le_bytes()[1]
    }
}

// The control block holds 16-bit byte offsets, even on a 64-bit test host.
// Derive both offsets from the device-visible layout at compile time.
#[allow(
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    reason = "Both slot offsets are checked during constant evaluation"
)]
const fn payload_offsets(first: usize, stride: usize) -> [u16; 2] {
    let start = first + PAYLOAD;
    assert!(start + stride <= u16::MAX as usize);
    [start as u16, (start + stride) as u16]
}

const RX: [u16; 2] = payload_offsets(
    offset_of!(Baseband, rx) + offset_of!(RxBuffer, buf),
    size_of::<RxBuffer>(),
);
const TX: [u16; 2] = payload_offsets(
    offset_of!(Baseband, tx) + offset_of!(TxBuffer, buf),
    size_of::<TxBuffer>(),
);

// Computing the address does not borrow a slot. The caller must establish
// ownership before accessing its bytes, and must finish before handoff.
fn tx_payload(index: usize) -> *mut u8 {
    (&raw mut BB)
        .cast::<u8>()
        .wrapping_add(usize::from(TX[index]))
}

pub(super) fn rx_pdu(index: usize) -> *mut u8 {
    (&raw mut BB)
        .cast::<u8>()
        .wrapping_add(usize::from(RX[index]))
        .wrapping_sub(HEADER)
}

/// # Safety
/// CPU0 must exclusively own TX slot `index` (0 or 1) until publication.
/// `payload` must be disjoint from the slot. Keep the link stopped or the
/// slot marked empty until the payload and headers are synchronized.
pub(super) unsafe fn write_payload(index: usize, payload: &[u8]) {
    const CAPACITY: usize = size_of::<TxBuffer>() - PAYLOAD;
    assert!(payload.len() <= CAPACITY);
    // SAFETY: The selected slot is free, the bounds check excludes its
    // prefix, and callers supply CPU memory disjoint from both DMA slots.
    unsafe { core::ptr::copy_nonoverlapping(payload.as_ptr(), tx_payload(index), payload.len()) };
}

/// # Safety
/// CPU0 must have confirmed that link zero is idle and must exclude
/// other writers and link restarts while installing both TX offsets.
pub(super) unsafe fn prepare_tx() {
    // SAFETY: Link setup has stopped the radio before reprogramming TX.
    unsafe {
        for (index, offset) in TX.into_iter().enumerate() {
            write_volatile(&raw mut BB.block.cb.txptr[index], offset);
        }
    }
}

/// # Safety
/// CPU0 must own both RX slots and their descriptors exclusively. Keep
/// link zero stopped until both slots are initialized and armed.
pub(super) unsafe fn prepare_rx() {
    // SAFETY: Link setup owns both slots until it enables the new mode.
    // Install both addresses before clearing either ownership flag.
    unsafe {
        for (index, offset) in RX.into_iter().enumerate() {
            write_volatile(&raw mut BB.block.cb.rxptr[index], offset);
        }
        wipe_rx(0);
        wipe_rx(1);
        release_rx(0);
        release_rx(1);
    }
}

/// # Safety
/// CPU0 must be resetting a stopped link or have observed bit 0 set for
/// RX slot `index` (0 or 1) on this link. Finish all copies and cleanup
/// first. The radio may reuse the slot as soon as bit 0 clears.
pub(super) unsafe fn release_rx(index: usize) {
    // Complete CPU reads and publish any header and payload writes before
    // returning the slot. The flag itself is the last store to the slot.
    compiler_barrier();
    ssync();
    sync_peripherals();
    // SAFETY: The stopped link or the set flag excludes DMA reuse through
    // this update. The caller has finished using the slot.
    unsafe {
        let control = &raw mut BB.block.cb.rxbufcntl[index];
        write_volatile(control, read_volatile(control) & !1);
    }
}

/// # Safety
/// CPU0 must own RX slot `index` (0 or 1) and its descriptors through
/// the wipe, either on a stopped link or before releasing a flagged slot.
pub(super) unsafe fn wipe_rx(index: usize) {
    // SAFETY: Link setup or advertising recovery is resetting this slot.
    // Only the first 40 bytes starting at byte 18 of the 284-byte slot
    // are cleared. No reference survives the reset.
    unsafe {
        rx_pdu(index).write_bytes(0, 40);
        write_volatile(&raw mut BB.block.cb.rxahdr[index], 0);
        write_volatile(&raw mut BB.block.cb.rxdhdr[index], 0);
        write_volatile(&raw mut BB.block.cb.rxstat[index], 0);
    }
}

/// # Safety
/// CPU0 must be retiring RX slot `index` (0 or 1). Its headers and
/// status must remain exclusively accessible to CPU0 until the last write.
pub(super) unsafe fn clear_rx_headers(index: usize) {
    // SAFETY: The mode handler is retiring this slot on CPU0. Read each
    // word back before clearing the next, as in the WL82 receive sequence.
    unsafe {
        let status = &raw mut BB.block.cb.rxstat[index];
        let data = &raw mut BB.block.cb.rxdhdr[index];
        write_volatile(status, 0);
        write_volatile(data, read_volatile(status));
        write_volatile(&raw mut BB.block.cb.rxahdr[index], read_volatile(data));
    }
}

/// # Safety
/// The CPU0 handler must own the active link and select slot 0 or 1.
/// A positive result expires at release or any link reconfiguration.
pub(super) unsafe fn rx_ready(index: usize) -> bool {
    // SAFETY: Each slot has one byte of control state. The radio can
    // update it independently of CPU0. Only bit 0 marks a filled slot.
    if unsafe { read_volatile(&raw const BB.block.cb.rxbufcntl[index]) } & 1 == 0 {
        return false;
    }
    // Order subsequent descriptor and payload reads after the handoff.
    ssync();
    compiler_barrier();
    true
}

#[derive(Clone, Copy)]
struct TxSnapshot {
    first: usize,
    empty: [bool; 2],
}

impl TxSnapshot {
    /// # Safety
    /// CPU0 must hold the active connection's TX descriptors against
    /// software updates. The radio can advance the toggle during the read.
    unsafe fn read() -> Self {
        // SAFETY: The connection IRQ samples the toggle followed by both
        // ownership flags. Hardware can switch slots between these reads.
        unsafe {
            Self {
                first: usize::from(read_volatile(&raw const BB.block.cb.txtog) & 1),
                empty: [
                    read_volatile(&raw const BB.block.cb.txbufcntl[0]) & 1 != 0,
                    read_volatile(&raw const BB.block.cb.txbufcntl[1]) & 1 != 0,
                ],
            }
        }
    }

    fn select(self, next: Self) -> Self {
        // A toggle change invalidates the first sample. Otherwise retain
        // its flags even if a flag changed during the second sample.
        if self.first == next.first { self } else { next }
    }
}

// A handler can return any slice. Only accept a complete link header and
// exactly the number of payload bytes it declares, at most 255.
fn tx_parts(pdu: &[u8]) -> Option<(u8, u8, &[u8])> {
    let (&[header, len], payload) = pdu.split_first_chunk::<2>()?;
    (payload.len() == usize::from(len)).then_some((header, len, payload))
}

fn tx_header(previous: u16, header: u8, len: u8) -> u16 {
    // Keep hardware bit 2 and the two LLID bits. The More Data bit moves
    // from bit 4 on the air to bit 3 in the WL82 transmit descriptor.
    let flags = (header & 3) | ((header & 0x10) >> 1);
    (previous & 4) | u16::from_le_bytes([flags, len])
}

/// # Safety
/// The CPU0 handler must own this connection and have observed bit 0
/// set in TX slot `index` (0 or 1). The slot must stay free until CPU0
/// publishes it or a callback reconfigures the link.
unsafe fn fill_tx(radio: &mut Radio, device: &mut Device<impl Handler>, index: usize) {
    if radio.state.tx[index].take_ack() {
        radio.stats.acked = radio.stats.acked.wrapping_add(1);
        device.stack.tx_acked(radio);
        if radio.state.reconfigured {
            return;
        }
    }

    // Both callbacks may restart the radio. Only use the slot if it still
    // belongs to this connection after the handler returns.
    let packet = device.stack.transmit(radio, &mut device.packet);
    if radio.state.reconfigured {
        return;
    }
    let Some((header, len, payload)) = packet.and_then(tx_parts) else {
        // SAFETY: This connection still owns the pending frame request.
        unsafe {
            let frame = &raw mut BB.block.cb.intframe;
            write_volatile(frame, read_volatile(frame) & !0x40);
        }
        return;
    };

    let more = header & 0x10 != 0;
    // SAFETY: The empty slot has 256 bytes after its prefix. The checked
    // payload fits and cannot overlap the private slot. Publish bytes and
    // headers before transferring ownership to hardware by clearing bit 0.
    unsafe {
        write_payload(index, payload);
        write_volatile(&raw mut BB.block.cb.txahdr[index], 0);
        let data = &raw mut BB.block.cb.txdhdr[index];
        write_volatile(data, tx_header(read_volatile(data), header, len));
        let frame = &raw mut BB.block.cb.intframe;
        write_volatile(
            frame,
            (read_volatile(frame) & !0x40) | (u16::from(more) << 6),
        );
        compiler_barrier();
        sync_peripherals();
        let control = &raw mut BB.block.cb.txbufcntl[index];
        write_volatile(control, read_volatile(control) & !1);
    }
    radio.state.tx[index] = if more {
        TxSlot::QueuedMore
    } else {
        TxSlot::Queued
    };
    radio.stats.tx = radio.stats.tx.wrapping_add(1);
}

/// # Safety
/// Call from the non-nesting CPU0 RX handler with the installed device
/// and its unchanged connection. Both TX descriptors must be live, with
/// bit 0 set for CPU-owned slots and the More Data bit writable while queued.
pub(super) unsafe fn transmit(radio: &mut Radio, device: &mut Device<impl Handler>) {
    if radio.state.mode != Mode::Connected {
        return;
    }
    // SAFETY: The CPU0 connection IRQ owns this radio. Take both samples
    // before calling any handler that could change the active mode.
    let slots = unsafe { TxSnapshot::read().select(TxSnapshot::read()) };
    for index in [slots.first, slots.first ^ 1] {
        if radio.state.reconfigured {
            return;
        }
        if slots.empty[index] {
            // SAFETY: This slot is free and belongs to the same connection.
            unsafe { fill_tx(radio, device, index) };
        } else if radio.state.tx[index] == TxSlot::Queued
            && device.stack.tx_pending(radio)
            && !radio.state.reconfigured
        {
            radio.state.tx[index] = TxSlot::QueuedMore;
            // SAFETY: The frame is still queued. Update only its More Data
            // flag and leave the hardware-owned payload untouched.
            unsafe {
                let data = &raw mut BB.block.cb.txdhdr[index];
                write_volatile(data, read_volatile(data) | 8);
            }
        }
    }
}

// Empty continuation packets only advance the sequence number. Deliver
// every other LLID, including control packets with a zero-length payload.
fn rx_packet(header: u16) -> ([u8; 2], Option<usize>) {
    let [flags, len] = header.to_le_bytes();
    let deliver = len != 0 || flags & 3 != 1;
    (
        [flags & 0x1f, len],
        deliver.then_some(HEADER + usize::from(len)),
    )
}

// RXTOG describes ring position. Only the filled flags transfer ownership.
// Bracket the flags with matching toggle samples (Optimist, BLE-HW-FACTS,
// section 8, IRQ 29). Once aligned, follow the software cursor.
// A moving snapshot must not turn into an unbounded loop in the IRQ.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct RxWindow {
    toggle: u8,
    filled: [bool; 2],
}

impl RxWindow {
    fn sample(
        mut toggle: impl FnMut() -> u8,
        mut flags: impl FnMut() -> [bool; 2],
    ) -> Option<Self> {
        let mut before = toggle();
        for _ in 0..2 {
            let filled = flags();
            let after = toggle();
            if before == after {
                return Some(Self {
                    toggle: after,
                    filled,
                });
            }
            before = after;
        }
        // Leave both slots alone. The event IRQ also services RX.
        None
    }

    /// # Safety
    /// CPU0 must hold the connected link against reconfiguration and
    /// release. This snapshot alone does not permit payload access.
    unsafe fn read(_radio: &Radio) -> Option<Self> {
        // SAFETY: Only sample the live, naturally aligned control words
        // in permanent SRAM. The radio may update them between reads.
        let window = unsafe {
            Self::sample(
                || u8::from(read_volatile(&raw const BB.block.cb.rxtog) & 1 != 0),
                || {
                    [
                        read_volatile(&raw const BB.block.cb.rxbufcntl[0]) & 1 != 0,
                        read_volatile(&raw const BB.block.cb.rxbufcntl[1]) & 1 != 0,
                    ]
                },
            )
        }?;
        #[cfg(feature = "bluetooth-trace")]
        super::handoff::observe(_radio, window.toggle, window.filled);
        Some(window)
    }
}

/// Credit each valid connected report on first observation. A duplicate
/// interrupt can see the same slot after the event counter has advanced.
/// Its filled bit then still protects the same report, with no new credit.
///
/// # Safety
/// The serialized CPU0 handler must own the connected link and select
/// slot 0 or 1. A filled descriptor stays stable until release or reset.
unsafe fn observe_rx(radio: &mut Radio, index: usize) -> Option<(u16, u16)> {
    // SAFETY: Acquire this slot independently before reading either word.
    // No release, callback, or link reconfiguration intervenes.
    let (header, status) = unsafe {
        if !rx_ready(index) {
            return None;
        }
        (
            read_volatile(&raw const BB.block.cb.rxdhdr[index]),
            read_volatile(&raw const BB.block.cb.rxstat[index]),
        )
    };
    if valid_connected(header, status) && !radio.state.rx_credited[index] {
        radio.state.rx_credited[index] = true;
        radio.state.rx_seen = true;
    }
    Some((header, status))
}

/// # Safety
/// The serialized connected handler must have acquired slot 0 or 1
/// and finished using it without an intervening release or link reset.
unsafe fn retire_rx(radio: &mut Radio, index: usize) {
    // The next fill is a different reception, even for identical bytes.
    // Keep this event's activity until the scheduler consumes it.
    radio.state.rx_credited[index] = false;
    // SAFETY: The caller owns this filled slot through its final store.
    unsafe { release_rx(index) };
}

/// Acquire one connected descriptor, retiring a late discovery report.
///
/// # Safety
/// The serialized CPU0 handler must own the connected link and choose
/// slot 0 or 1. A filled descriptor stays stable until CPU0 releases
/// the slot. A returned descriptor remains held by the caller.
unsafe fn connected_report(radio: &mut Radio, slot: u8) -> Option<(u8, u16, u16)> {
    let index = usize::from(slot);
    // SAFETY: This is a live slot of the serialized connected link.
    let (header, status) = unsafe { observe_rx(radio, index) }?;
    // Optimist (BLE-HW-FACTS, section 8, IRQ 29) identifies RXSTAT
    // bits 2 and 3 as receive errors. A damaged data header cannot
    // identify discovery. Keep the raw words for the trace only.
    let failed = status & 0x0c != 0;
    // Discovery reports have LLID 0 even with other bits set (e.g.
    // 0x40). Only a slot still awaiting its discovery flag can retire
    // one here. After release, even before the toggle reset, a zero
    // LLID consumes a connected slot as an error.
    if !failed && radio.state.rx_origin[index] == RxOrigin::Inherited && header & 3 == 0 {
        radio.state.rx_origin[index] = RxOrigin::Late;
        // SAFETY: The filled flag protects the diagnostic sample. Release
        // is the last access. Never read the discovery payload here.
        unsafe {
            #[cfg(feature = "bluetooth-trace")]
            super::handoff::record(radio, Some((index, header, status)));
            retire_rx(radio, index);
        }
        return None;
    }
    Some((slot, header, status))
}

// A reserved LLID cannot establish order, advance SN, or authorize
// delivery of payload bytes, even if the status word looks good.
fn valid_connected(header: u16, status: u16) -> bool {
    status & 0xf == 1 && header & 3 != 0
}

/// Find the first connected report while both slots may still hold discovery.
///
/// # Safety
/// The connected CPU0 handler must serialize the link and both RX slots.
/// A filled slot must remain stable until released.
unsafe fn first_connected(radio: &mut Radio) -> Option<(u8, u16, u16)> {
    let next = radio.state.rx_next;
    let expected = usize::from(next);
    // SAFETY: Sample before returning any discovery slot to the radio.
    // A slot absent from this snapshot waits for a later drain.
    let window = unsafe { RxWindow::read(radio) }?;
    let mut reports = [None; 2];
    for slot in [next, next ^ 1] {
        let index = usize::from(slot);
        if window.filled[index] {
            // SAFETY: Acquire each slot independently. Retiring one cannot
            // release the other. No callback runs during selection.
            reports[index] = unsafe { connected_report(radio, slot) };
        }
    }
    let mut order = RxOrder::Ordered;
    let first = if radio.state.rx_order == RxOrder::Initial
        && radio.state.rx_origin[expected] != RxOrigin::Late
    {
        reports[expected]?
    } else if let [Some(a), Some(b)] = reports {
        // After a possible late completion either slot can be first. With
        // both held, the next slot to refill is the oldest. A repeat can
        // have exactly the same SN as its predecessor.
        if window.toggle == 0 { a } else { b }
    } else {
        let report = reports[expected].or(reports[expected ^ 1])?;
        // A lone valid SN 1 cannot start a connection. Keep it filled.
        if valid_connected(report.1, report.2) && report.1 & 8 != 0 {
            return None;
        }
        if window.filled != [true; 2] {
            // Retire this report now. The other slot could still publish
            // an earlier copy or an error from before this reception.
            // After returning a damaged 1, a lone 0 with the toggle
            // back at 0 may precede that error. We can take SN 0, but
            // must not require slot 1 next: 0 may already be reusable.
            order = if radio.state.rx_order == RxOrder::Uncertain
                && next == 0
                && report.0 == 0
                && window.toggle == 0
            {
                RxOrder::NeedPair
            } else {
                RxOrder::Single
            };
        }
        report
    };
    // With the reset toggle, even an error alongside a recognized
    // discovery flag could itself predate handoff. Either slot may
    // still supply the first connected report.
    let slot = usize::from(first.0);
    if first.2 & 0x0c != 0
        && radio.state.rx_origin[slot] == RxOrigin::Inherited
        && window.toggle == 0
        && reports[slot ^ 1].is_none()
    {
        order = RxOrder::Uncertain;
    }
    radio.state.rx_order = order;
    Some(first)
}

/// Select a filled slot without consuming a connected sequence number.
///
/// # Safety
/// The serialized CPU0 handler must own the connected link. Filled slots
/// must remain stable until released or the link is reset.
unsafe fn connected_slot(radio: &mut Radio) -> Option<(u8, u16, u16)> {
    let next = radio.state.rx_next;
    #[cfg(feature = "bluetooth-trace")]
    let origin = radio.state.rx_origin;
    let selected = match radio.state.rx_order {
        // SAFETY: Both slots still belong to this serialized link.
        RxOrder::Initial | RxOrder::Uncertain => unsafe { first_connected(radio) }?,
        RxOrder::Single => {
            // SAFETY: Check the opposite slot without skipping a missing
            // completion. Reacquire its flag before reading its header.
            let window = unsafe { RxWindow::read(radio) }?;
            if !window.filled[usize::from(next)] {
                return None;
            }
            // SAFETY: No callback or release since sampling the flags.
            let report = unsafe { connected_report(radio, next) }?;
            // If the producer points back at this lone slot, its flag
            // could have been delayed. Only a valid SN 0 followed by a
            // valid SN 1 establishes order. After exactly one report,
            // expecting SN 1 proves the first was accepted. An error in
            // either position, like a repeat, leaves the order ambiguous.
            let (_, header, status) = report;
            let consecutive =
                radio.state.rx_sn == 1 && valid_connected(header, status) && header & 8 != 0;
            let uncertain = window.toggle == next && window.filled != [true; 2];
            radio.state.rx_order = if uncertain && !consecutive {
                RxOrder::NeedPair
            } else {
                RxOrder::Ordered
            };
            report
        }
        RxOrder::NeedPair => {
            // SAFETY: Both slots have retired their first report. No
            // callback or release intervenes between sampling and acquire.
            let window = unsafe { RxWindow::read(radio) }?;
            if window.filled == [true; 2] {
                // SAFETY: Acquire the oldest slot by its own filled bit.
                let report = unsafe { connected_report(radio, window.toggle) }?;
                radio.state.rx_order = RxOrder::Ordered;
                report
            } else {
                // If the radio goes quiet, the most recent completion
                // may be the last one we get. Keep its slot filled so a
                // later full pair can still distinguish an older repeat
                // from new data. The other slot is next for the producer.
                let last = window.toggle ^ 1;
                if !window.filled[usize::from(last)] {
                    return None;
                }
                // SAFETY: Recheck ownership before inspecting the header.
                let report = unsafe { connected_report(radio, last) }?;
                let (_, header, status) = report;
                if !valid_connected(header, status)
                    || (header >> 3) & 1 != u16::from(radio.state.rx_sn)
                {
                    return None;
                }
                // At most one earlier report is hidden. If that report
                // was new, this matching SN must repeat the same packet.
                // Otherwise this is the next new packet itself.
                radio.state.rx_order = RxOrder::Accepted;
                report
            }
        }
        RxOrder::Accepted => {
            // SAFETY: receive kept the accepted slot. No second access
            // to its payload is necessary. Wait for the other filled bit.
            let window = unsafe { RxWindow::read(radio) }?;
            if window.filled != [true; 2] {
                return None;
            }
            // SAFETY: Acquire the other slot before releasing either one.
            let report = unsafe { connected_report(radio, next) }?;
            let held = usize::from(next ^ 1);
            radio.state.rx_order = RxOrder::Ordered;
            if window.toggle == next {
                // The other report preceded the one already accepted.
                // Either it was a repeat, or the accepted copy repeated
                // it. Count exactly one repeat across those two reports,
                // or one error if the older report was damaged. After
                // both retire, the producer returns to this same slot.
                if valid_connected(report.1, report.2) {
                    radio.stats.rx_repeat = radio.stats.rx_repeat.wrapping_add(1);
                } else {
                    radio.stats.rx_error = radio.stats.rx_error.wrapping_add(1);
                }
                // SAFETY: Both acquired flags are still set. No reads or
                // callbacks follow either release on this path.
                unsafe {
                    retire_rx(radio, usize::from(next));
                    retire_rx(radio, held);
                }
                return None;
            }
            // SAFETY: The accepted slot was older. Release just that slot.
            // The other flag still protects the report returned below.
            unsafe { retire_rx(radio, held) };
            report
        }
        RxOrder::Ordered => {
            // Once aligned, a delayed flag can hide a retransmission. Taking
            // the other slot first would make the repeat look new after SN
            // wraps. A recognized discovery report leaves the cursor alone.
            #[cfg(feature = "bluetooth-trace")]
            // SAFETY: Both IRQs are serialized. Only sample the control
            // words for diagnostics. Even an unstable sample cannot
            // change the cursor or replace the ownership check below.
            let _ = unsafe { RxWindow::read(radio) };
            // SAFETY: Only the next slot can be consumed on this link.
            let report = unsafe { connected_report(radio, next) }?;
            let index = usize::from(next);
            if radio.state.rx_origin[index] == RxOrigin::Inherited && report.2 & 0x0c != 0 {
                // Either role can inherit a discovery error without
                // having seen it. Advancing past that slot may skip a
                // repeat. Recover order from the next complete pair.
                radio.state.rx_order = RxOrder::NeedPair;
            }
            report
        }
    };

    let index = usize::from(selected.0);
    radio.state.rx_origin[index] = RxOrigin::Connected;
    #[cfg(feature = "bluetooth-trace")]
    if origin[index] != RxOrigin::Connected {
        // SAFETY: Selection retained this acquired slot and ran no callbacks.
        unsafe { super::handoff::record(radio, Some((index, selected.1, selected.2))) };
    }
    Some(selected)
}

/// # Safety
/// Call from a serialized CPU0 BLE handler with the installed device and
/// both RX slots configured for the current mode. Connected slots with
/// bit 0 set must remain CPU-owned until release or link reset. Advertising
/// requires the late receive conditions of [`advertising::receive_late`].
pub(super) unsafe fn receive(radio: &mut Radio, device: &mut Device<impl Handler>) {
    if radio.state.mode == Mode::Advertising {
        compiler_barrier();
        // SAFETY: The CPU0 receive or event IRQ owns the advertising slots.
        unsafe { advertising::receive_late(radio, device) };
        return;
    }
    while radio.state.mode == Mode::Connected {
        // SAFETY: Both vectors serialize on CPU0. No callback or release
        // intervenes between slot selection and the CPU-owned packet copy.
        let Some((slot, header, status)) = (unsafe { connected_slot(radio) }) else {
            break;
        };
        let index = usize::from(slot);
        radio.state.rx_next = slot ^ 1;
        let valid = valid_connected(header, status);
        if !valid {
            radio.stats.rx_error = radio.stats.rx_error.wrapping_add(1);
        } else if (header >> 3) & 1 != u16::from(radio.state.rx_sn) {
            radio.stats.rx_repeat = radio.stats.rx_repeat.wrapping_add(1);
        } else {
            radio.state.rx_sn ^= 1;
            radio.stats.rx = radio.stats.rx.wrapping_add(1);
            let (bytes, len) = rx_packet(header);
            // SAFETY: The completed slot has 284 bytes including an 18-byte
            // prefix. The header and payload fit in the 257-byte CPU buffer.
            // Copy before entering the stack, which can wipe both slots.
            unsafe {
                let pdu = rx_pdu(index);
                pdu.cast::<[u8; 2]>().write(bytes);
                if let Some(n) = len {
                    core::ptr::copy_nonoverlapping(pdu, device.packet.as_mut_ptr(), n);
                }
            }
            if let Some(n) = len {
                device
                    .stack
                    .receive(radio, &device.packet[..n], &mut device.plaintext);
            }
            if radio.state.reconfigured {
                return;
            }
        }
        // Keep the accepted slot as evidence of ring order. A later
        // drain retires it without repeating its callback or advancing SN.
        if radio.state.rx_order == RxOrder::Accepted {
            break;
        }
        // SAFETY: No callback has repurposed this slot, and the CPU has
        // finished all accesses to its bytes.
        unsafe { retire_rx(radio, index) };
    }

    // The cursor can block behind an unpublished predecessor. The other
    // slot's own flag suffices for supervision even when it cannot yet
    // be delivered. Never infer a physical reception time for a hidden
    // flag. Credit the event in which the driver first sees it.
    if radio.state.mode == Mode::Connected {
        for index in [0, 1] {
            if !radio.state.rx_credited[index] {
                // SAFETY: The driver still owns this link. A callback
                // that reconfigured it returned above. Reacquire each
                // flag separately and leave payload and order untouched.
                unsafe { observe_rx(radio, index) };
            }
        }
    }
}

#[test]
fn rx_snapshot_retries_motion_once_and_defers_if_still_moving() {
    let first = [true, false];
    let full = [true; 2];
    let mut toggles = [0, 1, 1].into_iter();
    let mut flags = [first, full].into_iter();
    let stable = RxWindow::sample(
        || toggles.next().expect("at most three toggle reads"),
        || flags.next().expect("at most two flag samples"),
    );
    assert_eq!(
        stable,
        Some(RxWindow {
            toggle: 1,
            filled: full
        })
    );
    let mut toggles = [1, 0, 1].into_iter();
    assert_eq!(
        RxWindow::sample(|| toggles.next().expect("bounded retries"), || full),
        None
    );
}

#[test]
fn payloads_use_the_wl82_block_offsets() {
    assert_eq!(RX, [0x198, 0x2b4]);
    assert_eq!(TX, [0x3d0, 0x4e4]);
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
fn transmit_uses_the_first_flags_until_the_toggle_changes() {
    let first = TxSnapshot {
        first: 0,
        empty: [true, false],
    };
    let next = TxSnapshot {
        first: 0,
        empty: [false, true],
    };
    assert_eq!(first.select(next).empty, first.empty);
    let changed = TxSnapshot { first: 1, ..next };
    let selected = first.select(changed);
    assert_eq!(selected.first, 1);
    assert_eq!(selected.empty, next.empty);
}

#[test]
fn transmit_preserves_only_bit_two_of_the_previous_descriptor() {
    assert_eq!(tx_header(0xffff, 0, 0), 4);
    assert_eq!(tx_header(0, 0xff, 255), 0xff0b);
    assert_eq!(tx_header(4, 0x12, 1), 0x010e);
}

#[test]
fn receive_masks_flags_and_skips_only_empty_continuations() {
    assert_eq!(rx_packet(0x00e1), ([1, 0], None));
    assert_eq!(rx_packet(0x00e3), ([3, 0], Some(2)));
    assert_eq!(rx_packet(0x01e1), ([1, 1], Some(3)));
    assert_eq!(rx_packet(0xffff), ([0x1f, 255], Some(257)));
}

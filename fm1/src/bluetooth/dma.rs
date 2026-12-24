// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! WL82 double-buffered packet I/O. The radio sees offsets from the base
//! of the shared block. Handlers see only copies in CPU-owned storage.

use super::adapter::{Device, Radio};
use super::baseband::{BB, Baseband, RxBuffer, TxBuffer};
use super::state::{AdvertisingRx, TxSlot};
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
        let index = usize::from(radio.state.rx_next);
        // SAFETY: CPU0 serializes both vectors. Check slot ownership before
        // reading its descriptor and preserve the final toggle sample.
        let (header, status) = unsafe {
            if !rx_ready(index) {
                return;
            }
            let header = read_volatile(&raw const BB.block.cb.rxdhdr[index]);
            let status = read_volatile(&raw const BB.block.cb.rxstat[index]);
            let _ = read_volatile(&raw const BB.block.cb.rxtog);
            (header, status)
        };

        // A peripheral inherits both advertising slots but starts a new
        // toggle sequence at zero. The handler may have accepted a request
        // before the old slot's filled bit arrived. Retire that late flag
        // without consuming a connected packet or its sequence number.
        // Check only the first handoff of a consumed slot. A real first
        // data PDU, even of the same length, has nonzero LLID bits.
        if !radio.state.master && radio.state.adv_rx[index] == AdvertisingRx::Consumed {
            radio.state.adv_rx[index] = AdvertisingRx::Idle;
            // The old report has zero data flags and the payload length
            // of SCAN_REQ or CONNECT_IND. We assume its delayed filled
            // bit leaves the new RXTOG unchanged.
            if matches!(header.to_le_bytes(), [0, 12 | 34]) {
                // SAFETY: rx_ready acquired this slot. No callback ran,
                // and the CPU has finished reading both descriptor words.
                unsafe { release_rx(index) };
                return;
            }
        }

        radio.state.rx_next ^= 1;
        let valid = status & 0xf == 1;
        if valid {
            radio.state.rx_seen = true;
        }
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
        // SAFETY: No callback has repurposed this slot, and the CPU has
        // finished all accesses to its bytes.
        unsafe { release_rx(index) };
    }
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

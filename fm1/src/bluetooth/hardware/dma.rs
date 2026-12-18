// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! WL82 double-buffered packet I/O. The radio sees offsets from the base
//! of the shared block. Handlers see only copies in CPU-owned storage.

use super::adapter::{Device, Radio};
use super::baseband::{BB, Baseband, RxBuffer, TxBuffer};
use super::{Mode, advertising, fm1_ble_compiler_barrier, sync_peripherals};
use crate::bluetooth::Handler;
use core::mem::offset_of;
use core::ptr::{read_volatile, write_volatile};

// Hardware starts each payload 20 bytes into its slot. For received packets
// we reconstruct the two-byte header immediately before the payload.
const PAYLOAD: usize = 20;
const HEADER: usize = 2;

// The control block holds 16-bit byte offsets, even on a 64-bit test host.
// Derive both offsets from the device-visible layout at compile time.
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
        .wrapping_add(usize::from(RX[index]) - HEADER)
}

// The caller owns the slot until its descriptor is published. Only the
// DMA copy needs a raw destination. Callers construct payloads as slices.
pub(super) unsafe fn write_payload(index: usize, payload: &[u8]) {
    assert!(payload.len() <= size_of::<TxBuffer>() - PAYLOAD);
    // SAFETY: The selected slot is free, the bounds check excludes its
    // prefix, and callers supply CPU memory disjoint from both DMA slots.
    unsafe { core::ptr::copy_nonoverlapping(payload.as_ptr(), tx_payload(index), payload.len()) };
}

pub(super) unsafe fn prepare_tx() {
    // SAFETY: Link setup has stopped the radio before reprogramming TX.
    unsafe {
        for (index, offset) in TX.into_iter().enumerate() {
            write_volatile(&raw mut BB.block.cb.txptr[index], offset);
        }
    }
}

pub(super) unsafe fn prepare_rx() {
    // SAFETY: Link setup owns both slots until it enables the new mode.
    // Install both addresses before clearing either ownership flag.
    unsafe {
        for (index, offset) in RX.into_iter().enumerate() {
            write_volatile(&raw mut BB.block.cb.rxptr[index], offset);
        }
        release_rx(0);
        release_rx(1);
        wipe_rx(0);
        wipe_rx(1);
    }
}

pub(super) unsafe fn release_rx(index: usize) {
    // SAFETY: The caller has finished copying the completed RX packet or
    // is resetting both ownership flags while the radio is stopped.
    unsafe {
        let control = &raw mut BB.block.cb.rxbufcntl[index];
        write_volatile(control, read_volatile(control) & !1);
    }
}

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

pub(super) unsafe fn has_rx_header(index: usize) -> bool {
    // SAFETY: The active receive handler samples the previous slot's
    // control words without borrowing the DMA buffer.
    unsafe {
        read_volatile(&raw const BB.block.cb.rxdhdr[index]) != 0
            || read_volatile(&raw const BB.block.cb.rxstat[index]) != 0
    }
}

#[derive(Clone, Copy)]
struct TxSnapshot {
    first: usize,
    empty: [bool; 2],
}

impl TxSnapshot {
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

unsafe fn fill_tx(radio: &mut Radio, device: &mut Device<impl Handler>, index: usize) {
    if radio.state.tx_rec[index] != 0 {
        radio.state.tx_rec[index] = 0;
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

    let more = (header >> 4) & 1;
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
        fm1_ble_compiler_barrier();
        sync_peripherals();
        let control = &raw mut BB.block.cb.txbufcntl[index];
        write_volatile(control, read_volatile(control) & !1);
    }
    radio.state.tx_rec[index] = 1;
    radio.state.tx_md[index] = more;
    radio.state.tx_at[index] = radio.state.last_evt;
    radio.stats.tx = radio.stats.tx.wrapping_add(1);
}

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
        } else if radio.state.tx_rec[index] != 0
            && radio.state.tx_md[index] == 0
            && device.stack.tx_pending(radio)
            && !radio.state.reconfigured
        {
            radio.state.tx_md[index] = 1;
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

pub(super) unsafe fn receive(radio: &mut Radio, device: &mut Device<impl Handler>) {
    if radio.state.mode == Mode::Advertising {
        fm1_ble_compiler_barrier();
        // SAFETY: The CPU0 receive or event IRQ owns the advertising slots.
        unsafe { advertising::receive_late(radio, device) };
        return;
    }
    while radio.state.mode == Mode::Connected {
        let index = usize::from(radio.state.rx_next);
        // SAFETY: CPU0 serializes both vectors. Check slot ownership before
        // reading its descriptor and preserve the final toggle sample.
        let (header, status) = unsafe {
            if read_volatile(&raw const BB.block.cb.rxbufcntl[index]) & 1 == 0 {
                return;
            }
            fm1_ble_compiler_barrier();
            let header = read_volatile(&raw const BB.block.cb.rxdhdr[index]);
            let status = read_volatile(&raw const BB.block.cb.rxstat[index]);
            let _ = read_volatile(&raw const BB.block.cb.rxtog);
            (header, status)
        };

        radio.state.rx_next ^= 1;
        let valid = status & 0xf == 1;
        if valid {
            radio.state.rx_seen = true;
        }
        if radio.timing.first_rx == 0 {
            radio.timing.first_rx = 1;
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

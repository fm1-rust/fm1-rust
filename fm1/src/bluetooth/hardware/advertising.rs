// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Legacy advertising, scan responses, and incoming connection requests.
//!
//! The WL82 can report the request header separately or leave it in the
//! payload. Decode both layouts before handing a complete CONNECT_IND to
//! the stack. A callback can change modes and invalidate both RX slots.

use super::adapter::{Device, Radio};
use super::baseband::{BB, Stop, open, set_priority, set_window, stop as stop_link, write_address};
use super::dma::{clear_rx_headers, prepare_rx, release_rx, rx_pdu, wipe_rx, write_payload};
use super::registers::elapsed_us;
use super::rf::Step;
use super::state::Advertising;
use super::{Mode, compiler_barrier, sync_peripherals};
use crate::bluetooth::Handler;
use core::ptr::{copy_nonoverlapping, read_volatile, write_volatile};

/// # Safety
/// Keep the link stopped and grant CPU0 exclusive access to TX slot
/// `index` (0 or 1) and its headers. Supply a legacy PDU of 8 to 39 bytes
/// in CPU memory disjoint from the DMA slots.
unsafe fn load_tx(index: usize, pdu: &[u8]) {
    // The adapter checks that each PDU includes the address and header.
    // The baseband stores TxAdd and RxAdd at bits 4 and 5 instead of 6 and 7.
    let header = u16::from((pdu[0] & 0x0f) | ((pdu[0] >> 6) << 4));
    let payload = &pdu[2..];

    // SAFETY: The link is stopped. The two CPU-owned slots each have 256
    // bytes available after the prefix, and the source has at most 37.
    unsafe {
        write_payload(index, payload);
        write_volatile(&raw mut BB.block.cb.txahdr[index], header);
        write_volatile(
            &raw mut BB.block.cb.txdhdr[index],
            u16::try_from(payload.len()).expect("legacy advertising payload") << 8,
        );
    }
}

fn program(radio: &mut Radio) {
    // SAFETY: CPU0 holds the radio exclusively. Opening the link stops
    // the baseband before either slot is reused. Both are programmed and
    // synchronized before restarting the link.
    unsafe {
        if !open(radio) {
            return;
        }
        radio.rf.step(Step::AdvertisingSetup);
        set_priority(26);
        write_volatile(&raw mut BB.block.cb.crcword[0], 0x5555);
        write_volatile(&raw mut BB.block.cb.crcword[1], 0x55);
        set_window(50);
        write_volatile(&raw mut BB.block.cb.wincntl2, 50);
        radio
            .link
            .write_column(1, u32::from(radio.state.adv.interval));
        radio.link.write_column(15, 0x8000);
        write_volatile(&raw mut BB.block.cb.filtercntl, 0);
        write_volatile(&raw mut BB.block.cb.advidx, (3 << 14) | 1250);
        radio.link.write_column(8, 0xc000);
        radio.link.write_column(6, 0x41a5);
        prepare_rx();
        radio.state.rx_next = 0;
        let config = &radio.state.adv;
        load_tx(0, &config.packet);
        load_tx(1, &config.scan_rsp);
        write_volatile(&raw mut BB.block.cb.txtog, 0);
        let options = &raw mut BB.block.cb.optcntl;
        write_volatile(options, read_volatile(options) & !0x10);

        // The advertiser address follows the two-byte link header.
        let address = config.packet[2..8].try_into().expect("six address bytes");
        write_address(&raw mut BB.block.cb.localadr, address);
        write_volatile(&raw mut BB.block.cb.format, 0xc);
        sync_peripherals();
        radio.link.write_column(2, 0x2000);
        radio.link.start_discovery();
        radio.state.mode = Mode::Advertising;
        radio.state.reconfigured = true;
        radio.rf.step(Step::AdvertisingStarted);
    }
}

pub(super) fn start(radio: &mut Radio, config: Advertising) {
    // Retain the packets to restart after a rejected connection request.
    radio.state.adv = config;
    program(radio);
}

pub(super) fn stop(radio: &mut Radio) {
    // Preserve the diagnostic path and stop deadline for each mode.
    let path = if radio.state.mode == Mode::Connected {
        Stop::Connected
    } else {
        Stop::Advertising
    };
    stop_link(radio, path);
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Request {
    Scan = 3,
    Connect = 5,
}

impl Request {
    fn payload_len(self) -> u8 {
        match self {
            Self::Scan => 12,
            Self::Connect => 34,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Header {
    Inline,
    Register,
    Reconstructed(u8),
}

// Both layouts begin the payload with a nonzero sender address followed
// by our address. Prefer the separate header when both layouts match.
fn decode(
    bytes: &[u8; 36],
    advertisement: &[u8],
    header: u8,
    len: u8,
) -> Option<(Request, Header)> {
    let advertisement = advertisement.first_chunk::<8>()?;
    let addressed_to_us =
        |payload: &[u8]| payload[..6] != [0; 6] && payload[6..12] == advertisement[2..8];
    if addressed_to_us(bytes) {
        // The metadata can lag the data. Keep the observed fallback for a
        // missing type. Only CONNECT_IND carries 22 bytes after the addresses.
        let kind = match header & 0x0f {
            3 => return Some((Request::Scan, Header::Register)),
            5 => return Some((Request::Connect, Header::Register)),
            _ => match len {
                12 => Request::Scan,
                34 => Request::Connect,
                _ if bytes[12..34] != [0; 22] => Request::Connect,
                _ => Request::Scan,
            },
        };
        // Assume a random sender address and copy our advertised TxAdd to RxAdd.
        let header = kind as u8 | 0x40 | ((advertisement[0] & 0x40) << 1);
        return Some((kind, Header::Reconstructed(header)));
    }

    let kind = match (bytes[0] & 0x0f, bytes[1]) {
        (3, 12) => Request::Scan,
        (5, 34) => Request::Connect,
        _ => return None,
    };
    addressed_to_us(&bytes[2..]).then_some((kind, Header::Inline))
}

/// # Safety
/// In the serialized CPU0 advertising IRQ, select an initialized RX slot
/// (0 or 1). Even if metadata is pending, DMA must leave the 36 payload
/// bytes stable during each copy and the two preceding bytes to CPU0.
/// Finish using the returned pointer before slot release or reconfiguration.
unsafe fn probe(radio: &Radio, index: usize) -> Option<(Request, *mut u8)> {
    // SAFETY: The advertising IRQ probes one of the two initialized slots.
    // The payload must be stable for the snapshot, but its metadata can
    // arrive later. Only CPU0 writes the two bytes before the DMA payload.
    unsafe {
        let prefix = rx_pdu(index);
        let payload = prefix.add(2);
        let advertisement = &radio.state.adv.packet;
        let header = read_volatile(&raw const BB.block.cb.rxahdr[index]).to_le_bytes()[0];
        let len = (read_volatile(&raw const BB.block.cb.rxdhdr[index]) >> 8) as u8;
        let bytes = payload.cast::<[u8; 36]>().read();
        let (kind, source) = decode(&bytes, advertisement, header, len)?;
        *prefix = match source {
            Header::Inline => return Some((kind, payload)),
            // Sample again after checking the addresses, as the metadata
            // can change while the radio is completing the slot.
            Header::Register => {
                read_volatile(&raw const BB.block.cb.rxahdr[index]).to_le_bytes()[0]
            }
            Header::Reconstructed(value) => value,
        };
        *prefix.add(1) = kind.payload_len();
        Some((kind, prefix))
    }
}

enum Slot {
    Toggled(usize),
    Ready(usize),
}

impl Slot {
    fn index(&self) -> usize {
        match *self {
            Self::Toggled(index) | Self::Ready(index) => index,
        }
    }
}

/// # Safety
/// Both slots must meet the requirements of [`probe`] for this advertising
/// event. Discard the selection if a callback reconfigures the link.
unsafe fn find(radio: &Radio) -> Option<Slot> {
    // SAFETY: Both indices are one bit. Probe the previous toggle first,
    // then the two completion flags in queue order, then the current toggle.
    unsafe {
        let next = usize::from(radio.state.rx_next & 1);
        let current = usize::from(read_volatile(&raw const BB.block.cb.rxtog) & 1);
        if probe(radio, current ^ 1).is_some() {
            return Some(Slot::Toggled(current ^ 1));
        }
        for index in [next, next ^ 1] {
            if read_volatile(&raw const BB.block.cb.rxbufcntl[index]) & 1 != 0 {
                return Some(Slot::Ready(index));
            }
        }
        probe(radio, current).map(|_| Slot::Toggled(current))
    }
}

/// # Safety
/// Pass a slot selected by [`find`] in this CPU0 advertising IRQ and the
/// installed device with its separate packet buffer. The WL82 must allow
/// the packet copy and defer reuse through the header clear or slot wipe
/// that follows [`release_rx`]. A callback can invalidate both slots.
unsafe fn take(radio: &mut Radio, device: &mut Device<impl Handler>, index: usize) {
    // SAFETY: The IRQ selected this slot. Snapshot the complete CONNECT_IND
    // before release, and never lend DMA memory to the callback.
    unsafe {
        let _ = read_volatile(&raw const BB.block.cb.rxahdr[index]);
        let status = read_volatile(&raw const BB.block.cb.rxstat[index]) & 0xf;
        let connect = match probe(radio, index) {
            Some((Request::Connect, pdu)) if status <= 1 => {
                copy_nonoverlapping(pdu, device.packet.as_mut_ptr(), 36);
                compiler_barrier();
                true
            }
            _ => false,
        };
        release_rx(index);
        radio.state.rx_next = u8::from(index == 0);
        if !connect {
            wipe_rx(index);
            return;
        }
        clear_rx_headers(index);
    }
    if !device.stack.connection_request(radio, &device.packet[..36]) && !radio.state.reconfigured {
        program(radio);
    }
}

/// # Safety
/// Start with a current [`find`] result. Keep both BLE vectors serialized
/// and meet the copy and cleanup requirements of [`take`] for either slot
/// of this advertising event.
unsafe fn drain(radio: &mut Radio, device: &mut Device<impl Handler>, mut slot: Slot) {
    for _ in 0..2 {
        if radio.state.mode != Mode::Advertising || radio.state.reconfigured {
            return;
        }
        // SAFETY: Both IRQs are non-nesting and the slot still belongs
        // to this advertising event.
        unsafe { take(radio, device, slot.index()) };
        if radio.state.reconfigured || radio.state.mode != Mode::Advertising {
            return;
        }
        // SAFETY: The callback did not restart the radio.
        let Some(next) = (unsafe { find(radio) }) else {
            return;
        };
        slot = next;
    }
}

/// # Safety
/// Call from the non-nesting CPU0 RX vector after acknowledging RX, with
/// the installed radio and device advertising and both slots prepared for
/// [`find`] and [`drain`]. Pass the TIMER4 count at IRQ entry as `t0`.
pub(super) unsafe fn receive(radio: &mut Radio, device: &mut Device<impl Handler>, t0: u32) {
    // SAFETY: Only the CPU0 RX vector enters here, with advertising active.
    // Both deadlines are relative to the same IRQ entry timestamp.
    unsafe {
        let mut slot = find(radio);
        let _ =
            read_volatile(&raw const BB.block.cb.rxbufcntl[usize::from(radio.state.rx_next & 1)]);
        let mut waited_us = 0;
        let slot = loop {
            if let Some(slot) = slot {
                break slot;
            }
            waited_us = elapsed_us(t0);
            if waited_us >= 600 {
                return;
            }
            slot = find(radio);
        };
        if let Slot::Toggled(index) = slot {
            while read_volatile(&raw const BB.block.cb.rxbufcntl[index]) & 1 == 0
                && elapsed_us(t0) < 400
            {}
        }
        if waited_us != 0 {
            // Refresh the prefix after waiting for the metadata.
            let _ = probe(radio, slot.index());
        }
        drain(radio, device, slot);
    }
}

/// # Safety
/// Call from the non-nesting CPU0 event vector after acknowledging the
/// event and any pending RX. The installed radio and device must still be
/// advertising with both slots prepared for [`find`] and [`drain`].
pub(super) unsafe fn receive_late(radio: &mut Radio, device: &mut Device<impl Handler>) {
    // SAFETY: The event IRQ already waited for this advertising event.
    // Refresh the prefix before draining the available slots without polling.
    unsafe {
        if let Some(slot) = find(radio) {
            let _ = probe(radio, slot.index());
            drain(radio, device, slot);
        }
    }
}

#[cfg(test)]
mod tests;

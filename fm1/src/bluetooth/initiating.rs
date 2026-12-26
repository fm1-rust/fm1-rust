// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Scan for a selected peer and hand the first matching advertisement to
//! the central connection scheduler.

use super::adapter::{Device, Radio};
use super::baseband::{self, BB, write_address};
use super::registers::elapsed_us;
use super::state::RxOrigin;
use super::{Mode, connection, dma, scanning, sync_peripherals};
use crate::bluetooth::{Connection, Handler};
use crate::registers::ssync;
use crate::time::cycles;
use core::ptr::{read_volatile, write_volatile};

#[derive(Clone, Copy, Eq, PartialEq)]
struct Address {
    bytes: [u8; 6],
    random: bool,
}

pub(super) struct Attempt {
    local: Address,
    peer: Address,
    connection: Connection,
    started_at: u32,
    matched: bool,
    next: u8,
    pending: bool,
    // We returned the slot that RXTOG still named in our last sample.
    returned_next: bool,
}

// A directed advertisement reverses the two addresses in CONNECT_IND.
// Compare the address types as well as the bytes. Only a directed packet
// of exactly 12 payload bytes can supply a valid target.
fn matches_peer(
    local: Address,
    peer: Address,
    header: u16,
    source: [u8; 6],
    target: Option<[u8; 6]>,
) -> bool {
    let sender = Address {
        bytes: source,
        random: header & 0x40 != 0,
    };
    if sender != peer {
        return false;
    }
    match header & 0xf {
        0 => true,
        1 => target == Some(local.bytes) && (header & 0x80 != 0) == local.random,
        _ => false,
    }
}

pub(super) fn start(
    radio: &mut Radio,
    interval: u16,
    window: u16,
    request: &[u8; 36],
    conn: &Connection,
) {
    // CONNECT_IND carries the initiator and advertiser addresses immediately
    // after its two-byte header. TxAdd and RxAdd select their address types.
    let payload = &request[2..];
    let (addresses, _) = payload.as_chunks::<6>();
    let own = addresses[0];
    let peer = addresses[1];
    let own_random = request[0] & 0x40 != 0;
    let peer_random = request[0] & 0x80 != 0;

    // SAFETY: The exclusive CPU0 radio borrow serializes link changes.
    // Configure stops the old link before programming addresses or slots.
    unsafe {
        if !scanning::configure(radio, interval, window, 26) {
            return;
        }
        radio.link.write_column(6, 0x2100 | 37);
        write_address(&raw mut BB.block.cb.localadr, own);
        write_volatile(&raw mut BB.block.cb.format, 8);
        let options = &raw mut BB.block.cb.optcntl;
        write_volatile(options, read_volatile(options) & !0x10);
        write_address(&raw mut BB.block.cb.whitelist, peer);
        let filter = &raw mut BB.block.cb.filtercntl;
        write_volatile(
            filter,
            (read_volatile(filter) & 0x7e) | 1 | (u16::from(peer_random) << 8),
        );
        write_volatile(filter, read_volatile(filter) | 0x10);
        write_volatile(options, read_volatile(options) & !8);
        write_address(&raw mut BB.block.cb.targetadr, peer);

        dma::prepare_rx();
        let header = 5 | (u16::from(own_random) << 4) | (u16::from(peer_random) << 5);
        for index in 0..2 {
            // Both stopped TX slots have 256 bytes after their prefixes.
            // The input packet is a separate, CPU-owned 34-byte payload.
            dma::write_payload(index, payload);
            write_volatile(&raw mut BB.block.cb.txahdr[index], header);
            write_volatile(&raw mut BB.block.cb.txdhdr[index], 34 << 8);
        }
        write_volatile(&raw mut BB.block.cb.txtog, 0);
        sync_peripherals();
        radio.link.write_column(2, 0x3000);
    }

    radio.state.scan_ch = 37;
    radio.state.scan_evts = 0;
    radio.state.master = false;
    // SAFETY: Both slots and the target filter are ready. The adapter
    // keeps interrupt callbacks out until initialization is complete.
    unsafe {
        scanning::enable(radio);
        radio.link.write_column(9, 1);
    }
    radio.state.mode = Mode::Initiating;
    radio.state.reconfigured = true;
    radio.state.attempt = Some(Attempt {
        local: Address {
            bytes: own,
            random: own_random,
        },
        peer: Address {
            bytes: peer,
            random: peer_random,
        },
        connection: *conn,
        started_at: cycles(),
        matched: false,
        // Opening link zero clears RXTOG before the first scan window.
        next: 0,
        pending: false,
        returned_next: false,
    });
}

pub(super) fn stop(radio: &mut Radio) {
    baseband::stop(radio, baseband::Stop::Initiating);
}

// At 1 Mbit/s a byte occupies eight microseconds. Include one preamble
// byte, four access address bytes, two header bytes, and three CRC bytes.
// A packet that cannot have finished since start belongs to an older scan.
#[allow(
    clippy::arithmetic_side_effects,
    reason = "At most (10 + 255) * 8 microseconds"
)]
fn airtime_us(len: u8) -> u32 {
    (10 + u32::from(len)) * 8
}

/// # Safety
/// The CPU0 initiating handler must own RX slot `index` (0 or 1) for
/// the current attempt. DMA must leave the slot untouched while software
/// clears its status and reads the advertised addresses.
unsafe fn take(radio: &mut Radio, index: usize) {
    // SAFETY: The initiating IRQ selected a flagged slot. Preserve the
    // header reads before clearing the status and copying the addresses.
    let (header, len, status) = unsafe {
        let header = read_volatile(&raw const BB.block.cb.rxahdr[index]);
        let data = read_volatile(&raw const BB.block.cb.rxdhdr[index]);
        let status = read_volatile(&raw const BB.block.cb.rxstat[index]);
        dma::clear_rx_headers(index);
        (header, (data >> 8) as u8, status)
    };
    let Some(attempt) = &mut radio.state.attempt else {
        return;
    };
    if status & 0xf != 1
        || !(6..=37).contains(&len)
        || elapsed_us(attempt.started_at) < airtime_us(len)
    {
        return;
    }

    // SAFETY: The slot has at least six payload bytes. Only read the
    // target for a directed advertisement with both addresses present.
    // Return copies so the matcher never borrows DMA memory.
    let (source, target) = unsafe {
        let addresses = dma::rx_pdu(index).add(2).cast::<[u8; 6]>();
        let target = (header & 0xf == 1 && len == 12).then(|| addresses.add(1).read());
        (addresses.read(), target)
    };
    if !attempt.matched && matches_peer(attempt.local, attempt.peer, header, source, target) {
        attempt.matched = true;
        radio.state.matched_at = cycles();
    }
}

/// # Safety
/// The serialized CPU0 handler must observe RXTOG advance past this slot
/// during this attempt. As in advertising, the WL82 must invalidate stale
/// metadata before advancing and keep the reported bytes stable through
/// the copy. Sampling twice can detect changes but cannot guarantee this.
unsafe fn previous(attempt: &mut Attempt, index: usize) -> bool {
    ssync();
    // SAFETY: The previous slot has a permanent aligned descriptor.
    // A good report must cover every address we intend to compare.
    let report = unsafe { dma::Report::read(index) };
    if report.status & 0xf != 1 || elapsed_us(attempt.started_at) < airtime_us(report.len()) {
        return false;
    }
    let count = match (report.kind() & 0xf, report.len()) {
        (0, 6..=37) => 6,
        (1, 12) => 12,
        _ => return false,
    };
    let mut addresses = [[0u8; 6]; 2];
    ssync();
    // SAFETY: RXTOG identifies the other slot as the current DMA target.
    // Under the publication rule above, only the reported address bytes
    // are needed. Copy into local storage without borrowing or clearing
    // any part of the unflagged slot. Defer a late flag to normal service.
    unsafe {
        let toggle = &raw const BB.block.cb.rxtog;
        if usize::from(read_volatile(toggle) & 1) == index || dma::rx_ready(index) {
            return false;
        }
        let payload = dma::rx_pdu(index).add(2);
        for (offset, byte) in addresses.as_flattened_mut()[..count].iter_mut().enumerate() {
            *byte = read_volatile(payload.add(offset));
        }
        ssync();
        if dma::Report::read(index) != report
            || dma::rx_ready(index)
            || usize::from(read_volatile(toggle) & 1) == index
        {
            return false;
        }
    }
    attempt.pending = false;
    matches_peer(
        attempt.local,
        attempt.peer,
        report.header,
        addresses[0],
        (count == 12).then_some(addresses[1]),
    )
}

/// # Safety
/// Call from the serialized CPU0 RX or event vector for the active attempt
/// after acknowledging any pending RX. Hardware must leave flagged slots
/// to software until release and satisfy [`previous`] for unflagged reports.
pub(super) unsafe fn receive(radio: &mut Radio) {
    // Forget earlier scan traffic, but keep releases from the matching
    // RX interrupt through the final drain at event end.
    if let Some(attempt) = &mut radio.state.attempt
        && !attempt.matched
    {
        radio.state.rx_origin = [RxOrigin::Inherited; 2];
        attempt.returned_next = false;
    }
    // SAFETY: Both vectors are serialized. The link starts with toggle
    // zero. A later transition supersedes any incomplete older report.
    unsafe {
        let next = (read_volatile(&raw const BB.block.cb.rxtog) & 1) as u8;
        let prev = usize::from(next ^ 1);
        if let Some(attempt) = &mut radio.state.attempt
            && attempt.next != next
        {
            attempt.next = next;
            attempt.pending = true;
            // A flag can arrive between the toggle and flag reads. The
            // first movement past that returned slot can describe the
            // same completion. A subsequent lap is a fresh transition.
            if !core::mem::take(&mut attempt.returned_next) {
                radio.state.rx_origin[prev] = RxOrigin::Inherited;
            }
        }
        for index in [0, 1] {
            if dma::rx_ready(index) {
                if let Some(attempt) = &mut radio.state.attempt {
                    if index == prev {
                        attempt.pending = false;
                    } else {
                        attempt.returned_next = true;
                    }
                }
                take(radio, index);
                dma::release_rx(index);
                radio.state.rx_origin[index] = RxOrigin::Returned;
            }
        }
        // An RX interrupt can precede publication. Retry a pending
        // transition at event end without requiring another toggle.
        if let Some(attempt) = &mut radio.state.attempt
            && !attempt.matched
            && attempt.pending
            && previous(attempt, prev)
        {
            attempt.matched = true;
            radio.state.matched_at = cycles();
        }
    }
}

/// # Safety
/// The CPU0 event handler must own the active initiating link and have
/// serviced any pending RX for this event. The RX and TX slots must still
/// be configured for this attempt so the central link can inherit them.
pub(super) unsafe fn event(radio: &mut Radio, device: &mut Device<impl Handler>) {
    // SAFETY: The initiating event IRQ owns the configured link. Only a
    // matched peer can transfer its slots to the connection scheduler.
    unsafe {
        if let Some(attempt) = radio.state.attempt.take_if(|attempt| attempt.matched) {
            #[cfg(feature = "bluetooth-trace")]
            {
                // The initiator keeps its discovery cursor in the attempt.
                // Retain it for the pre-reset snapshot only.
                radio.state.rx_next = attempt.next;
            }
            connection::start_central(radio, device, &attempt.connection);
        } else {
            scanning::advance_channel(radio, 26, 30);
        }
    }
}

#[cfg(any(test, kani))]
impl Attempt {
    pub(super) fn replay(connection: Connection) -> Self {
        Self {
            local: Address {
                bytes: [0xa1; 6],
                random: false,
            },
            peer: Address {
                bytes: [0xf3; 6],
                random: true,
            },
            connection,
            started_at: cycles().wrapping_sub(24_000),
            matched: false,
            next: 0,
            pending: false,
            returned_next: false,
        }
    }

    pub(super) fn matched(&self) -> bool {
        self.matched
    }
}

#[test]
fn initiating_checks_both_addresses_and_their_types() {
    let local = Address {
        bytes: [0xa1; 6],
        random: false,
    };
    let peer = Address {
        bytes: [0xf3; 6],
        random: true,
    };
    let accepts = |header, source, target| matches_peer(local, peer, header, source, target);
    assert!(accepts(0x40, peer.bytes, None));
    assert!(accepts(0x41, peer.bytes, Some(local.bytes)));
    assert!(!accepts(0x41, peer.bytes, None));
    assert!(!accepts(0x41, peer.bytes, Some(peer.bytes)));
    assert!(!accepts(0xc1, peer.bytes, Some(local.bytes)));
    assert!(!accepts(0x00, peer.bytes, None));
    assert!(!accepts(0x40, local.bytes, None));
    assert!(!accepts(0x46, peer.bytes, None));
}

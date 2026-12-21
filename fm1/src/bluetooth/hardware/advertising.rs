// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Legacy advertising, scan responses, and incoming connection requests.
//!
//! The WL82 can report the request header separately or leave it in the
//! payload. Decode both layouts before handing a complete CONNECT_IND to
//! the stack. A callback can change modes and invalidate both RX slots.

use super::adapter::{Device, Radio};
use super::baseband::{BB, Stop, open, set_priority, set_window, stop as stop_link, write_address};
use super::dma::{prepare_rx, release_rx, rx_pdu, rx_ready, wipe_rx, write_payload};
use super::registers::elapsed_us;
use super::rf::Step;
use super::state::{Advertising, AdvertisingRx};
use super::{Mode, sync_peripherals};
use crate::bluetooth::Handler;
use crate::registers::ssync;
use core::ptr::{read_volatile, write_volatile};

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
        // open() reset RXTOG to zero. Until the first transition there
        // is no previous advertising slot to inspect.
        radio.state.rx_next = 0;
        radio.state.adv_rx = [AdvertisingRx::Idle; 2];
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
        // A filled bit grants ownership. Only the reported length tells us
        // whether the 22 bytes after the addresses belong to this transfer.
        // They can survive from an earlier unflagged CONNECT_IND.
        let kind = match (header & 0x0f, len) {
            (3, 12) => return Some((Request::Scan, Header::Register)),
            (5, 34) => return Some((Request::Connect, Header::Register)),
            (3 | 5, _) => return None,
            // The type can lag the length on the WL82. Reconstruct a
            // missing type only for a complete request of a known size.
            (_, 12) => Request::Scan,
            (_, 34) => Request::Connect,
            _ => return None,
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
    // The first bytes of a sender address can look like an inline header.
    // Do not let them override a known request type or a shorter transfer.
    // In particular, a SCAN_REQ can leave two old bytes in the apparent
    // inline destination. Keep the inline fallback for absent metadata.
    let reported = header & 0x0f;
    if (matches!(reported, 3 | 5) && reported != kind as u8) || (len != 0 && len < bytes[1]) {
        return None;
    }
    addressed_to_us(&bytes[2..]).then_some((kind, Header::Inline))
}

#[derive(Clone, Copy, Eq, PartialEq)]
struct Report {
    header: u16,
    data: u16,
    status: u16,
}

impl Report {
    /// # Safety
    /// The CPU0 advertising handler must select a live descriptor (0 or 1).
    /// A sample alone does not grant access to payload memory.
    unsafe fn read(index: usize) -> Self {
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

    fn kind(self) -> u8 {
        self.header.to_le_bytes()[0]
    }

    fn len(self) -> u8 {
        self.data.to_le_bytes()[1]
    }
}

/// # Safety
/// CPU0 must hold a flagged advertising slot until this copy finishes.
/// The packet scratch must belong to the installed device, outside DMA.
unsafe fn copy_flagged(radio: &Radio, index: usize, packet: &mut [u8; 257]) -> bool {
    // SAFETY: The filled bit protects the initialized 36-byte snapshot
    // starting at offset 20 of the 284-byte slot. No raw address escapes.
    let (report, bytes) = unsafe {
        let payload = rx_pdu(index).add(2);
        (Report::read(index), payload.cast::<[u8; 36]>().read())
    };
    if report.status & 0xf > 1 {
        return false;
    }
    let adv = &radio.state.adv.packet;
    let Some((Request::Connect, source)) = decode(&bytes, adv, report.kind(), report.len()) else {
        return false;
    };
    // Only the flagged path accepts the alternate layout or reconstructs
    // a missing header. Assemble the PDU in CPU memory in all three cases.
    if source == Header::Inline {
        packet[..36].copy_from_slice(&bytes);
    } else {
        packet[0] = match source {
            Header::Reconstructed(header) => header,
            _ => report.kind(),
        };
        packet[1] = report.len();
        packet[2..36].copy_from_slice(&bytes[..34]);
    }
    true
}

/// # Safety
/// Call from the serialized CPU0 advertising handler. RXTOG must have
/// advanced past `index` (0 or 1) on a pending transition. This assumes
/// the WL82 invalidates the old report before advancing the toggle on
/// reuse and leaves the payload stable through the copy once it publishes
/// a good report. The consistency checks cannot prove either assumption.
///
/// Return `None` to retry incomplete metadata. A completed scan or bad
/// packet advances the software cursor without a connection callback.
unsafe fn previous(radio: &Radio, index: usize, packet: &mut [u8; 257]) -> Option<bool> {
    ssync();
    // SAFETY: The caller observed RXTOG move away from this descriptor.
    // Check the reported type and size before touching any payload bytes.
    let report = unsafe { Report::read(index) };
    match (report.status & 0xf, report.kind() & 0xf, report.len()) {
        (1, 5, 34) => {}
        (1, 3, 12) | (2.., _, _) => return Some(false),
        _ => return None,
    }

    ssync();
    // SAFETY: The previous-slot rule is specific to advertising on FM-1.
    // Read exactly 34 payload bytes from the measured separate-header
    // layout. Never write the prefix, clear a descriptor, or rearm this
    // unflagged slot. The only destination is the device's private scratch.
    unsafe {
        if usize::from(read_volatile(&raw const BB.block.cb.rxtog) & 1) == index {
            return None;
        }
        let payload = rx_pdu(index).add(2);
        for (offset, byte) in packet[2..36].iter_mut().enumerate() {
            *byte = read_volatile(payload.add(offset));
        }
        ssync();
        // Discard the snapshot if the report changed, a completion flag
        // appeared, or the radio moved on while the copy was in progress.
        if Report::read(index) != report
            || rx_ready(index)
            || usize::from(read_volatile(&raw const BB.block.cb.rxtog) & 1) == index
        {
            return None;
        }
    }
    packet[0] = report.kind();
    packet[1] = report.len();
    let adv = &radio.state.adv.packet;
    Some(packet[2..8] != [0; 6] && adv.get(2..8) == Some(&packet[8..14]))
}

/// # Safety
/// CPU0 must serialize this advertising event with all other link changes.
/// The radio must hold flagged slots until release and satisfy [`previous`]
/// for unflagged advertising reports. Discard all state after a restart.
unsafe fn take(radio: &mut Radio, device: &mut Device<impl Handler>, settled: bool) -> bool {
    let next = usize::from(radio.state.rx_next);
    // SAFETY: The two flags protect individual slots. RXTOG identifies
    // the next slot, so only a change can identify a fresh previous one.
    let (toggle, flagged) = unsafe {
        let toggle = (read_volatile(&raw const BB.block.cb.rxtog) & 1) as u8;
        let flagged = [next, next ^ 1].into_iter().find(|&i| rx_ready(i));
        (toggle, flagged)
    };

    // Record movement even if the report is incomplete. If RXTOG moves
    // again before the metadata arrives, only the newer slot is eligible.
    let prev = usize::from(toggle ^ 1);
    if radio.state.rx_next != toggle {
        radio.state.rx_next = toggle;
        radio.state.adv_rx[prev] = AdvertisingRx::Pending;
    }
    let connect = if let Some(index) = flagged {
        // A late bit for an already consumed toggle returns ownership for
        // cleanup only. A new request may have exactly the same bytes.
        let duplicate = radio.state.adv_rx[index] == AdvertisingRx::Consumed;
        // SAFETY: No callback can intervene between acquiring this slot
        // and its final store. Wipe even a CONNECT_IND so a later short
        // packet cannot inherit nonzero connection data in its tail.
        let deliver = unsafe {
            let deliver = !duplicate && copy_flagged(radio, index, &mut device.packet);
            wipe_rx(index);
            release_rx(index);
            deliver
        };
        radio.state.adv_rx[index] = AdvertisingRx::Idle;
        deliver
    } else {
        if !settled || radio.state.adv_rx[prev] != AdvertisingRx::Pending {
            return false;
        }
        // SAFETY: A change of the one-bit toggle selects the previous
        // slot, never the current one. Leave incomplete reports pending.
        let Some(deliver) = (unsafe { previous(radio, prev, &mut device.packet) }) else {
            return false;
        };
        radio.state.adv_rx[prev] = AdvertisingRx::Consumed;
        deliver
    };

    // Both paths have consumed the request before any callback can restart.
    if connect
        && !device.stack.connection_request(radio, &device.packet[..36])
        && !radio.state.reconfigured
    {
        program(radio);
    }
    true
}

/// # Safety
/// Call from the non-nesting CPU0 RX vector after acknowledging RX. Pass
/// the entry timestamp and an advertising link satisfying [`take`].
pub(super) unsafe fn receive(radio: &mut Radio, device: &mut Device<impl Handler>, t0: u32) {
    // An early interrupt can precede the end of a 352 us CONNECT_IND.
    // Keep the original 400 us settling time for unflagged reports and
    // 600 us deadline. Bound polling independently if TIMER4 stalls.
    for _ in 0..=600 * 64 {
        let elapsed = elapsed_us(t0);
        // SAFETY: CPU0 dispatch holds this advertising link. A callback
        // can invalidate both slots even if the new mode is advertising.
        unsafe {
            if take(radio, device, elapsed >= 400) {
                if !radio.state.reconfigured && radio.state.mode == Mode::Advertising {
                    take(radio, device, elapsed >= 400);
                }
                return;
            }
        }
        if elapsed >= 600 {
            return;
        }
    }
}

/// # Safety
/// Call from the non-nesting CPU0 event vector after acknowledging the
/// event and any pending RX, with the advertising link required by [`take`].
pub(super) unsafe fn receive_late(radio: &mut Radio, device: &mut Device<impl Handler>) {
    // Catch late publication without polling or trusting an IRQ as a handoff.
    for _ in 0..2 {
        if radio.state.reconfigured || radio.state.mode != Mode::Advertising {
            return;
        }
        // SAFETY: The event handler still holds the original link.
        if !unsafe { take(radio, device, true) } {
            return;
        }
    }
}

#[cfg(test)]
mod tests;

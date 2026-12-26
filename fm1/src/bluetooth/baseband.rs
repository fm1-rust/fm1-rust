// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! WL82 shared memory layout, link setup, and channel programming.

use super::registers::{start_baseband, start_modem};
use super::{Mode, Radio, dma};
use crate::radio::{Startup, Step};
use crate::registers::bus_address;
use crate::time::cycles;
use core::mem::offset_of;
use core::ptr::{read_volatile, write_volatile};

#[derive(Copy, Clone)]
#[repr(C)]
pub(super) struct ControlBlock {
    pub(super) anchor: u16,
    pub(super) bitoff: u16,
    pub(super) advidx: u16,
    pub(super) format: u16,
    pub(super) optcntl: u16,
    pub(super) bdaddr: [u16; 2],
    pub(super) txtog: u16,
    pub(super) rxtog: u16,
    pub(super) txptr: [u16; 2],
    pub(super) txahdr: [u16; 2],
    pub(super) txdhdr: [u16; 2],
    pub(super) rxptr: [u16; 2],
    pub(super) wincntl: [u16; 2],
    pub(super) rxahdr: [u16; 2],
    pub(super) rxdhdr: [u16; 2],
    pub(super) chmap: [u16; 3],
    pub(super) lastchmap: u16,
    pub(super) rxmaxbuf: u16,
    pub(super) rxstat: [u16; 2],
    pub(super) filtercntl: u16,
    pub(super) whitelist: [u16; 3],
    pub(super) crcword: [u16; 2],
    pub(super) widen: [u16; 2],
    pub(super) targetadr: [u16; 3],
    pub(super) localadr: [u16; 3],
    pub(super) evtcount: u16,
    pub(super) rxbit: u16,
    pub(super) ifscnt: u16,
    pub(super) rfpriostat: u16,
    pub(super) rfpriocntl: u16,
    pub(super) intframe: u16,
    pub(super) txbufcntl: [u8; 2],
    pub(super) rxbufcntl: [u8; 2],
    pub(super) frq_idx0: [u8; 40],
    pub(super) frq_idx1: [u8; 40],
    pub(super) frq_tbl0: [u8; 40],
    pub(super) frq_tbl1: [u8; 40],
    pub(super) ext: [u16; 5],
    pub(super) wincntl2: u16,
    pub(super) ext2: [u16; 3],
    pub(super) unused: [u16; 3],
    pub(super) tx_pwer: u32,
    pub(super) rx_gain0: u32,
    pub(super) tx_set: u32,
    pub(super) rx_set: u32,
    pub(super) pll_comp: u32,
    pub(super) mdm_set: u32,
    pub(super) rssi: [u16; 4],
    pub(super) anl_out: u32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub(super) struct Baseband {
    pub(super) inst: [u16; 8],
    pub(super) sw: [u8; 48],
    pub(super) cb: ControlBlock,
    pub(super) rx: [RxBuffer; 2],
    pub(super) tx: [TxBuffer; 2],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub(super) struct TxBuffer {
    pub(super) buf: [u8; 276],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub(super) struct RxBuffer {
    pub(super) buf: [u8; 284],
}

#[derive(Copy, Clone)]
#[repr(C, align(32))]
pub(super) struct Storage {
    pub(super) block: Baseband,
}

// The baseband addresses both pairs of slots relative to the start of the
// shared block. Check the offsets and strides on the firmware target too.
const _: () = {
    use core::mem::align_of;
    assert!(offset_of!(Storage, block) == 0);
    assert!(size_of::<ControlBlock>() == 324);
    assert!(offset_of!(ControlBlock, evtcount) == 0x58);
    assert!(offset_of!(ControlBlock, txbufcntl) == 0x64);
    assert!(offset_of!(ControlBlock, wincntl2) == 0x112);
    assert!(offset_of!(ControlBlock, tx_pwer) == 0x120);
    assert!(offset_of!(Baseband, cb) == 0x40);
    assert!(offset_of!(Baseband, rx) == 0x184);
    assert!(size_of::<RxBuffer>() == 284);
    assert!(offset_of!(Baseband, tx) == 0x3bc);
    assert!(size_of::<TxBuffer>() == 276);
    assert!(size_of::<Baseband>() == 0x5e4);
    assert!(size_of::<Storage>() == 0x600);
    assert!(align_of::<Storage>() == 32);
};

// The radio addresses this fixed SRAM block by a 32-bit bus address.
// Keep the alignment padding outside the size passed to the baseband.
#[cfg_attr(fm1, unsafe(link_section = ".fm1_radio"))]
pub(super) static mut BB: Storage = Storage {
    block: Baseband {
        inst: [0; 8],
        sw: [0; 48],
        cb: ControlBlock {
            anchor: 0,
            bitoff: 0,
            advidx: 0,
            format: 0,
            optcntl: 0,
            bdaddr: [0; 2],
            txtog: 0,
            rxtog: 0,
            txptr: [0; 2],
            txahdr: [0; 2],
            txdhdr: [0; 2],
            rxptr: [0; 2],
            wincntl: [0; 2],
            rxahdr: [0; 2],
            rxdhdr: [0; 2],
            chmap: [0; 3],
            lastchmap: 0,
            rxmaxbuf: 0,
            rxstat: [0; 2],
            filtercntl: 0,
            whitelist: [0; 3],
            crcword: [0; 2],
            widen: [0; 2],
            targetadr: [0; 3],
            localadr: [0; 3],
            evtcount: 0,
            rxbit: 0,
            ifscnt: 0,
            rfpriostat: 0,
            rfpriocntl: 0,
            intframe: 0,
            txbufcntl: [0; 2],
            rxbufcntl: [0; 2],
            frq_idx0: [0; 40],
            frq_idx1: [0; 40],
            frq_tbl0: [0; 40],
            frq_tbl1: [0; 40],
            ext: [0; 5],
            wincntl2: 0,
            ext2: [0; 3],
            unused: [0; 3],
            tx_pwer: 0,
            rx_gain0: 0,
            tx_set: 0,
            rx_set: 0,
            pll_comp: 0,
            mdm_set: 0,
            rssi: [0; 4],
            anl_out: 0,
        },
        rx: [RxBuffer { buf: [0; 284] }; 2],
        tx: [TxBuffer { buf: [0; 276] }; 2],
    },
};

/// # Safety
/// CPU0 must own the idle radio after timer setup, with both BLE vectors
/// masked and no DMA or other user accessing the baseband or PLL storage.
/// Keep both regions in DMA-accessible SRAM reserved for this radio until reset.
pub(super) unsafe fn start(radio: &mut Radio, startup: Startup) -> bool {
    radio.timing.start(cycles());
    let Ok(calibrated) = startup.configure(&mut radio.trace, |rf| {
        // SAFETY: CPU0 owns the idle radio, both vectors are masked, and
        // the single-use startup token reserves PLL until reset.
        unsafe { start_modem(rf) };
    }) else {
        return false;
    };
    radio.trace.step(Step::BasebandInit);
    // SAFETY: The common program and modem writes finished. CPU0 still
    // owns the entire aligned BB block and neither IRQ can observe it.
    unsafe {
        #[allow(
            clippy::needless_range_loop,
            reason = "Never borrow the hardware instruction array"
        )]
        for index in 0..8 {
            write_volatile(&raw mut BB.block.inst[index], 0);
        }
        // The first 16 bytes are volatile instruction words. Clear only the
        // remaining bytes, including any padding, before starting DMA.
        let base = &raw mut BB.block;
        const OFFSET: usize = offset_of!(Baseband, sw);
        const TAIL: usize = size_of::<Baseband>() - OFFSET;
        base.cast::<u8>().add(OFFSET).write_bytes(0, TAIL);
        let size = u32::try_from(size_of::<Baseband>()).expect("baseband fits in SRAM");
        start_baseband(radio, bus_address(base), size);
    }
    radio.state.mode = Mode::Off;
    calibrated
}

// Preserve the debugger's path numbers and the existing stop budgets.
#[repr(u8)]
pub(super) enum Stop {
    Advertising = 0,
    Scanning = 1,
    Initiating = 2,
    Connected = 3,
    Open = 4,
}

impl Stop {
    // A direct foreground restart can still have a full scan window in
    // flight. Give it the explicit stop budget for the outgoing mode.
    // Keep the short guard for idle opens and restarts in a BLE vector,
    // including advertising after a rejected CONNECT_IND.
    pub(super) fn budget_us(&self, mode: Mode, in_ble_irq: bool) -> u16 {
        match (self, mode) {
            (Self::Open, _) if in_ble_irq => 200,
            (Self::Open, Mode::Off | Mode::StopFailed) => 200,
            (Self::Open, Mode::Connected) | (Self::Connected, _) => 3_000,
            (Self::Open, Mode::Advertising | Mode::Scanning | Mode::Initiating)
            | (Self::Advertising | Self::Scanning | Self::Initiating, _) => 40_000,
        }
    }
}

pub(super) fn stop(radio: &mut Radio, path: Stop) {
    let max_us = path.budget_us(radio.state.mode, radio.state.in_ble_irq);
    radio.state.stop(|| {
        let tag = u32::from(path as u8) << 16;
        radio.trace.stop(0x5d00_0000 | tag);
        // SAFETY: The exclusive CPU0 owner is stopping link zero. Only
        // an idle result permits open() to touch the DMA arena again.
        let result = unsafe { radio.link.stop(max_us) };
        let word = match result {
            Ok(us) => 0x5e00_0000 | us.min(0xffff),
            Err(ref timeout) => 0x5f00_0000 | timeout.elapsed_us.min(0xffff),
        };
        radio.trace.stop(word | tag);
        result.is_ok()
    });
}

/// # Safety
/// The CPU0 radio owner must have exclusive write access to both RF
/// priority words throughout link setup or the current priority update.
pub(super) unsafe fn set_priority(priority: u16) {
    // SAFETY: Link setup or its serialized event handler owns both words.
    unsafe {
        write_volatile(&raw mut BB.block.cb.rfpriostat, priority);
        write_volatile(&raw mut BB.block.cb.rfpriocntl, priority);
    }
}

/// # Safety
/// `register` must point into `BB` at the start of an aligned three-word
/// address field. CPU0 must own the stopped link and have exclusive write
/// access to the entire field until all three stores complete.
pub(super) unsafe fn write_address(register: *mut [u16; 3], address: [u8; 6]) {
    // The WL82 expects the low byte of each pair first.
    for (index, &pair) in address.as_chunks::<2>().0.iter().enumerate() {
        // SAFETY: The caller supplies one aligned three-word address field
        // in the stopped link. The six-byte address gives exactly three pairs.
        unsafe { write_volatile(register.cast::<u16>().add(index), u16::from_le_bytes(pair)) };
    }
}

// Frequency offsets in MHz from 2402 MHz. The three advertising channels
// occupy offsets 0, 24, and 78. Space data channels 2 MHz apart, skipping
// over the middle advertising frequency after data channel 10.
#[allow(
    clippy::arithmetic_side_effects,
    reason = "Data channels 0 through 36 give offsets up to 76 MHz"
)]
fn frequency(channel: u8) -> u8 {
    match channel {
        37 => 0,
        38 => 24,
        39 => 78,
        0..=10 => 2 * (channel + 1),
        _ => 2 * (channel + 2),
    }
}

fn enabled_channels(map: [u8; 5]) -> impl Iterator<Item = u8> {
    (0u8..37).filter(move |&channel| map[usize::from(channel / 8)] & (1 << (channel % 8)) != 0)
}

fn channel_words([a, b, c, d, e]: [u8; 5], count: u8) -> [u16; 3] {
    // Bits 0..36 select data channels. The count occupies the remaining
    // high bits of the last word, so discard unused bits from the input.
    [
        u16::from_le_bytes([a, b]),
        u16::from_le_bytes([c, d]),
        u16::from(e & 0x1f) | u16::from(count) << 5,
    ]
}

/// # Safety
/// CPU0 must own the channel map and both sets of frequency and index
/// tables during link setup or between events. Complete the update before
/// the baseband uses the tables for the next event.
pub(super) unsafe fn set_channels(map: [u8; 5]) {
    // SAFETY: Only link setup and the event handler program the tables.
    // Each table has 37 data entries followed by three advertising entries.
    unsafe {
        for channel in 0u8..40 {
            let index = usize::from(channel);
            write_volatile(&raw mut BB.block.cb.frq_idx0[index], channel);
            write_volatile(&raw mut BB.block.cb.frq_tbl0[index], frequency(channel));
        }

        // Compact enabled data channels in ascending order. Pad the remaining
        // data entries with zeroes and keep advertising in its original slots.
        let mut count = 0u8;
        for channel in enabled_channels(map) {
            let index = usize::from(count);
            write_volatile(&raw mut BB.block.cb.frq_idx1[index], channel);
            write_volatile(&raw mut BB.block.cb.frq_tbl1[index], frequency(channel));
            #[allow(clippy::arithmetic_side_effects, reason = "At most 37 data channels")]
            {
                count += 1;
            }
        }
        for slot in count..40 {
            let (channel, offset) = if slot < 37 {
                (0, 0)
            } else {
                (slot, frequency(slot))
            };
            let index = usize::from(slot);
            write_volatile(&raw mut BB.block.cb.frq_idx1[index], channel);
            write_volatile(&raw mut BB.block.cb.frq_tbl1[index], offset);
        }

        for (index, word) in channel_words(map, count).into_iter().enumerate() {
            write_volatile(&raw mut BB.block.cb.chmap[index], word);
        }
    }
}

/// # Safety
/// CPU0 must own both widening words while scheduling the first peripheral
/// event or applying a timing update between events.
pub(super) unsafe fn set_widening(us: u16) {
    // SAFETY: The current link owns both words. Preserve the WL82 encoding
    // of whole 625 us slots and the remaining microseconds.
    unsafe {
        write_volatile(&raw mut BB.block.cb.widen[0], us / 625);
        write_volatile(&raw mut BB.block.cb.widen[1], 0x5000 | (us % 625));
    }
}

/// Split a 32-bit value into the two 16-bit words used by the control block.
#[allow(
    clippy::cast_possible_truncation,
    reason = "Extract the low halfword first"
)]
pub(super) fn halfwords(value: u32) -> [u16; 2] {
    [value as u16, (value >> 16) as u16]
}

/// # Safety
/// The CPU0 radio owner must serialize both window writes during link
/// setup or between events, before the baseband uses the new window.
pub(super) unsafe fn set_window(us: u32) {
    let [low, high] = halfwords(us);
    // SAFETY: Write both halves in order during serialized link programming.
    unsafe {
        write_volatile(&raw mut BB.block.cb.wincntl[0], low);
        write_volatile(&raw mut BB.block.cb.wincntl[1], high);
    }
}

/// Stop link zero and rebuild its control block only after it reports idle.
///
/// # Safety
/// CPU0 must own the initialized radio and serialize the role change with
/// both BLE handlers. End any borrows of the old slots before calling.
/// On `false`, leave the DMA arena reserved and unused until reset.
#[must_use]
pub(super) unsafe fn open(radio: &mut Radio) -> bool {
    radio.trace.step(Step::LinkStop);
    stop(radio, Stop::Open);
    if radio.stop_failed() {
        return false;
    }
    // SAFETY: Only the CPU0 owner switches roles. Stop link zero before
    // rebuilding its control block and assigning its two DMA slots. Keep
    // individual volatile accesses and repeated column writes in device order.
    unsafe {
        radio.trace.step(Step::LinkOpen);
        for column in 0..=16 {
            radio.link.write_column(column, 0);
        }
        radio.link.write_column(14, 0);
        (&raw mut BB.block.sw).write([0; 48]);
        let bytes = (&raw mut BB.block.cb).cast::<u8>();
        for index in 0..size_of::<ControlBlock>() {
            write_volatile(bytes.add(index), 0);
        }

        let offset = u16::try_from(offset_of!(Baseband, cb)).expect("control block at 0x40");
        write_volatile(&raw mut BB.block.inst[0], 0x8000 | offset);
        let cb = &raw mut BB.block.cb;
        write_volatile(&raw mut (*cb).anchor, 0);
        write_volatile(&raw mut (*cb).bitoff, 0);
        write_volatile(&raw mut (*cb).advidx, 0xd388);
        write_volatile(&raw mut (*cb).widen[0], 0);
        write_volatile(&raw mut (*cb).widen[1], 0x51e7);
        write_volatile(&raw mut (*cb).bdaddr[0], 0xbed6);
        write_volatile(&raw mut (*cb).bdaddr[1], 0x8e89);
        write_volatile(&raw mut (*cb).crcword[0], 0x5555);
        write_volatile(&raw mut (*cb).crcword[1], 0x55);
        write_volatile(&raw mut (*cb).optcntl, 0x28);
        let options = &raw mut (*cb).optcntl;
        write_volatile(options, read_volatile(options) | 0x200);
        dma::prepare_tx();
        let frame = &raw mut (*cb).intframe;
        write_volatile(frame, read_volatile(frame) | 2);
        write_volatile(frame, read_volatile(frame) | 4);
        dma::release_rx(0);
        dma::release_rx(1);
        write_volatile(&raw mut (*cb).tx_pwer, 0x16);
        write_volatile(&raw mut (*cb).tx_set, 0x16);
        write_volatile(&raw mut (*cb).pll_comp, 0);
        write_volatile(&raw mut (*cb).rfpriocntl, 0x101);
        write_volatile(&raw mut (*cb).rfpriostat, 1);
        write_volatile(&raw mut (*cb).txtog, 0);
        write_volatile(&raw mut (*cb).rxtog, 0);
        write_volatile(&raw mut (*cb).txahdr[1], 0);
        write_volatile(
            &raw mut (*cb).txahdr[0],
            read_volatile(&raw const (*cb).txahdr[1]),
        );
        write_volatile(&raw mut (*cb).txdhdr[1], 1);
        write_volatile(
            &raw mut (*cb).txdhdr[0],
            read_volatile(&raw const (*cb).txdhdr[1]),
        );
        write_volatile(&raw mut (*cb).rxmaxbuf, 255);
        write_volatile(&raw mut (*cb).ifscnt, 0x8295);
        write_volatile(&raw mut (*cb).filtercntl, 0);
        set_channels([0xff, 0xff, 0xff, 0xff, 0x1f]);
    }
    true
}

#[test]
fn data_frequencies_skip_all_three_advertising_channels() {
    assert_eq!([37, 38, 39].map(frequency), [0, 24, 78]);
    let data = (0..37).map(frequency);
    assert!(data.eq((2..=76).step_by(2).filter(|&mhz| mhz != 24)));
}

#[test]
fn sparse_channel_maps_discard_reserved_bits_and_preserve_bit_order() {
    let map = [0x81, 0x01, 0, 0x80, 0xf0];
    assert!(enabled_channels(map).eq([0, 7, 8, 31, 36]));
    assert_eq!(channel_words(map, 5), [0x0181, 0x8000, 0xb0]);
    assert_eq!(enabled_channels([0xff; 5]).count(), 37);
    assert_eq!(enabled_channels([0; 5]).count(), 0);
}

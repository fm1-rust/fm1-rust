// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Leo Kuroshita (@kurogedelic), Hügelton Instruments
//! UART1 board routing and permanent DMA ring, adapted from Felucca's fm1_uart.h.

use super::{RING, Stamp, Uart1, WATERMARK};
use crate::registers::{self, PH, modify, ssync};
use wl82_hal::uart::{Rx, RxSync};

#[cfg(test)]
use super::tests as io;

#[cfg(not(test))]
mod io {
    use super::RING;
    use crate::registers::bus_address;
    #[cfg(not(fm1))]
    pub(super) use crate::registers::{read, write};

    // UART1 can keep writing after a handle is forgotten. Reserve its ring
    // permanently and never lend Rust references into DMA storage.
    #[repr(C, align(16))]
    struct Ring([u8; RING as usize]);
    static mut BUFFER: Ring = Ring([0; RING as usize]);
    const _: () = assert!(align_of::<Ring>() == 16 && size_of::<Ring>() == RING as usize);

    pub(super) fn address() -> u32 {
        bus_address(&raw mut BUFFER)
    }

    pub(super) fn byte(index: u8) -> u8 {
        let base = (&raw const BUFFER).cast::<u8>();
        // SAFETY: Every u8 index is in the initialized 256-byte array at
        // offset zero. Read one byte at wire width. The caller rechecks
        // the completed count before publishing any staged bytes.
        unsafe { base.add(usize::from(index)).read_volatile() }
    }
}

#[cfg(not(fm1))]
pub(super) fn simulated() -> Uart1 {
    Uart1::simulated(io::read, io::write)
}

#[derive(Debug)]
pub(super) struct Local;

impl RxSync for Local {
    fn csync() {
        registers::csync();
    }

    fn with_interrupts_masked<T>(f: impl FnOnce() -> T) -> T {
        registers::with_interrupts_masked(f)
    }
}

pub(super) type Receiver = Rx<Local>;

pub(super) fn start(mut port: Uart1) -> (Receiver, Stamp) {
    port.prepare();
    modify(0x10010, 3 << 10, 1 << 10); // PLL48M UART clock.
    modify(0x51028, 0xf0, 5 << 4); // UART1 RX from input channel 1.
    modify(0x51024, 0x3f00, 49 << 8); // Input channel 1 from PH8.
    registers::pull_up_inputs(PH, 1 << 8);

    // BAUD = 48 MHz / (4 * 31,250 baud) - 1. After 1.25 ms of silence
    // (60,000 clock cycles) report even a batch shorter than eight bytes.
    let start = io::address();
    let ring = start..start.wrapping_add(RING);
    // Sample before arming so an immediate preemption cannot hide a lap.
    let checked = Stamp::now();
    // SAFETY: UART1 is disabled and routed to PH8. The sole board owns
    // the aligned 256-byte SRAM static, whose exclusive end fits in the
    // 32-bit address space. Only this UART can write it. The eight-byte
    // threshold fits, Local orders the commands, and CPU reads use the
    // staged, rechecked protocol below. Drop and forget never free BUFFER.
    let rx = unsafe { port.into_rx::<Local>(383, 60_000, ring, WATERMARK) };
    (rx, checked)
}

pub(super) fn copy(mut cursor: u8, out: &mut [u8]) {
    ssync();
    for byte in out {
        *byte = io::byte(cursor);
        cursor = cursor.wrapping_add(1);
    }
    ssync();
}

// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Leo Kuroshita (@kurogedelic), Hügelton Instruments
//! UART1 DMA receive ring and count handshake, adapted from Felucca's fm1_uart.h.

use super::{ACK, CON, HRXCNT, LATCH, RING, RX_END, RX_PENDING, RX_START, TIMEOUT_PENDING};
use crate::registers::{csync, ssync, with_interrupts_masked};

#[cfg(test)]
use super::tests as io;

#[cfg(not(test))]
mod io {
    use super::RING;
    use crate::registers::bus_address;
    pub(super) use crate::registers::{read, write};

    // UART1 can keep writing after a handle is forgotten. Reserve its ring
    // permanently and never lend Rust references into DMA storage.
    #[repr(C, align(16))]
    struct Ring([u8; RING as usize]);
    static mut BUFFER: Ring = Ring([0; RING as usize]);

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

pub(super) fn set_ring() {
    // Rewriting RXSADR resets the DMA cursor. RXEADR is exclusive.
    let start = io::address();
    io::write(RX_START, start);
    io::write(RX_END, start.wrapping_add(RING));
}

pub(super) fn capture() -> (u32, bool) {
    // Follow JieLi's WL82 spec_uart.c (uartx_isr). Polling RDC without
    // a pending flag can leave the FM-1 receiver one byte behind. Keep
    // the 32-bit bus accesses even for the 16-bit count.
    const PENDING: u32 = RX_PENDING | TIMEOUT_PENDING;
    if io::read(CON) & PENDING == 0 {
        return (0, false);
    }
    with_interrupts_masked(|| {
        let flags = io::read(CON);
        if flags & PENDING == 0 {
            return (0, false);
        }
        io::write(CON, LATCH);
        csync();
        io::write(CON, ACK);
        (io::read(HRXCNT) & 0xffff, flags & RX_PENDING != 0)
    })
}

pub(super) fn copy(mut cursor: u8, out: &mut [u8]) {
    ssync();
    for byte in out {
        *byte = io::byte(cursor);
        cursor = cursor.wrapping_add(1);
    }
    ssync();
}

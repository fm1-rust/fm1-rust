// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Crystal timing, RF clock selection and the V15 wireless path sequence.

use super::Startup;
use crate::registers::{read, write};
use crate::time::{Timers, cycles, wait_cycles};

pub(crate) const CYCLES_PER_US: u32 = Timers::CRYSTAL_HZ / 1_000_000;

// Subtract before rounding so a wrap between samples yields the right
// duration even when the panel changes the TIMER5 interrupt rate.
pub(crate) fn elapsed_us(start: u32) -> u32 {
    cycles().wrapping_sub(start) / CYCLES_PER_US
}

pub(super) fn delay_us(us: u32) {
    wait_cycles(us.wrapping_mul(CYCLES_PER_US));
}

// CLK_CON1 also controls UART and USB. Serialize its read-modify-write
// against CPU0 interrupts, preserving all but the two RF selector bits.
fn select_clock(startup: Startup) {
    #[cfg(fm1)]
    let addr = startup.clock.clk_con1().as_ptr().addr();
    #[cfg(not(fm1))]
    let addr = {
        let _ = startup;
        0x10010
    };
    crate::registers::clear(addr, 3 << 14);
}

pub(super) fn enable_path(startup: Startup) {
    select_clock(startup);
    // Keep all three transitions separate. V15 enables the Bluetooth
    // path last. Allow 100 us after the clock switch and each write.
    delay_us(100);
    write(0x14000, read(0x14000) | (1 << 7));
    delay_us(100);
    write(0x14000, (read(0x14000) & !(0x1f << 16)) | (0xc << 16));
    delay_us(100);
    write(0x14000, read(0x14000) | 1);
    delay_us(100);
}

#[test]
fn rf_clock_preserves_uart_usb_and_other_clock_fields() {
    write(0x10010, 0x5aa5_ffff);
    select_clock(Startup::new());
    assert_eq!(read(0x10010), 0x5aa5_3fff);
}

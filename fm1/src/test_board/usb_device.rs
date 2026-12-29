//! Small USB0 register model. Tests supply bus events and packet contents
//! directly. No emulation of DMA timing, arbitration, or copy retirement.

use super::CHIP;
use crate::usb::{COUNT, CSR0, INDEX, RXCSR, TXCSR};

#[derive(Default)]
pub(super) struct Sie {
    regs: [u8; 16],
    indexed: [[u8; 28]; 5],
    payload: Option<([u8; 68], bool)>,
    timeout: bool,
    #[cfg(feature = "usb-host-irq")]
    fail: Option<u32>,
}

impl Sie {
    pub(super) fn command(&mut self, command: u32) -> u32 {
        #[cfg(feature = "usb-host-irq")]
        if self.fail == Some(command) {
            self.timeout = true;
        }
        if self.timeout {
            return 0;
        }
        let [data, op, ..] = command.to_le_bytes();
        let reg = op & 0x3f;
        let index = usize::from(self.regs[usize::from(INDEX)]);
        let cell = if reg < 16 {
            &mut self.regs[usize::from(reg)]
        } else {
            &mut self.indexed[index][usize::from(reg)]
        };
        let previous = *cell;
        if op & 0x40 != 0 {
            match reg {
                2 | 4 | 6 => *cell = 0, // Clear-on-read interrupt latches.
                12 => *cell = cell.wrapping_add(1),
                _ => {}
            }
        } else {
            *cell = match (index, reg, data) {
                (0, CSR0, 0x80) => previous & !0x10, // Service SETUPEND.
                (0, CSR0, _) => data & 2,
                (_, TXCSR, 0x48) | (_, RXCSR, 0x90) => 0,
                (_, RXCSR, _) if data & 0x10 != 0 => data & !0x11, // Flush FIFO and consume RXPKTRDY.
                _ => data,
            };
        }
        0x8000 | u32::from(previous)
    }
}

pub(crate) fn start() {
    CHIP.with_borrow_mut(|chip| chip.usb_device = Some(Sie::default()));
}

fn with<R>(f: impl FnOnce(&mut Sie) -> R) -> R {
    CHIP.with_borrow_mut(|chip| f(chip.usb_device.as_mut().expect("test USB0")))
}

pub(crate) fn timeout() {
    with(|s| s.timeout = true);
}

pub(crate) fn set(index: usize, reg: u8, data: u8) {
    with(|s| {
        if reg < 16 {
            s.regs[usize::from(reg)] = data;
        } else {
            s.indexed[index][usize::from(reg)] = data;
        }
    });
}

pub(crate) fn out(index: usize, bytes: &[u8], valid: bool) {
    let mut payload = [0; 68];
    payload[..bytes.len()].copy_from_slice(bytes);
    with(|s| s.payload = Some((payload, valid)));
    set(
        index,
        COUNT,
        u8::try_from(bytes.len()).expect("packet size"),
    );
    set(index, if index == 0 { CSR0 } else { RXCSR }, 1);
}

pub(crate) fn packet(n: usize) -> ([u8; 68], bool) {
    assert!(n <= 64);
    with(|s| s.payload.take().expect("packet consumed once"))
}

#[cfg(feature = "usb-host-irq")]
pub(crate) fn fail_write(reg: u8, value: u8) {
    with(|s| s.fail = Some(u32::from(reg) << 8 | u32::from(value)));
}

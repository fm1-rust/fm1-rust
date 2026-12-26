//! Exercise the real EP0 and MIDI service paths without a USB DMA master.

use super::{Identity, MidiDevice, UsbPort};

pub(crate) fn device(port: UsbPort) -> MidiDevice {
    let id = Identity {
        vendor_id: 0x1209,
        product_id: 1,
        manufacturer: "fm1-rust",
        product: "test",
    };
    // SAFETY: Only the single-threaded harness or a test holding the USB
    // mutex accesses the permanent buffers. No modeled device performs DMA.
    unsafe { port.assume_midi_dma() }.into_midi(id)
}

#[cfg(test)]
pub(super) fn setup(midi: &mut MidiDevice, request: [u8; 8]) {
    use super::controller as hw;
    use crate::test_board::usb_device as sie;

    hw::publish(&mut midi.buffers, hw::Endpoint::Control, &request);
    sie::set(0, hw::COUNT, 8);
    sie::set(0, hw::CSR0, 1);
    sie::set(0, hw::INTR_TX, 1);
}

#[cfg(all(test, feature = "firmware-update", feature = "usb-log"))]
mod tests {
    use super::*;
    use crate::{
        Board,
        registers::read,
        test_board::usb_device as sie,
        usb::{EP1_CNT, TXCSR, tests::USB},
        usb_midi::{UsbLog, update::FirmwareUpdate},
    };

    fn configure(port: UsbPort) -> MidiDevice {
        sie::start();
        let mut midi = device(port);
        for _ in 0..25 {
            midi.poll();
        }
        setup(&mut midi, [0, 9, 1, 0, 0, 0, 0, 0]);
        midi.poll();
        assert!(midi.session().is_some());
        midi
    }

    #[test]
    fn services_may_miss_the_inactive_interval_between_devices() {
        let _claim = USB.lock().expect("exclusive USB0");
        let board = Board::init();
        let mut a = configure(board.take_usb().expect("idle"));
        let mut update = FirmwareUpdate::new();
        let mut log = UsbLog::new();
        let start = [[4, 0xf0, 0x22, 0x24], [7, 0x35, 0x7f, 0xf7]];
        let request = [[7, 0xf0, 0x7d, 0xf7]];

        // Leave START pending and the log snapshot blocked on a busy EP1.
        assert!(update.service(&mut a, &start));
        log.record("first host").expect("short ASCII line");
        sie::set(1, TXCSR, 1);
        log.service(&mut a, &request);
        assert_eq!(read(EP1_CNT), 0);

        // The application keeps both services, without polling either one
        // during the storage interval. Neither may act on behalf of A.
        // SAFETY: The locked register model has no interrupts or DMA.
        let host = unsafe { a.into_port().into_storage_host() };
        let mut b = configure(host.into_port());
        let stale_start = update.service(&mut b, &[]);
        log.service(&mut b, &[]);
        assert_eq!((stale_start, read(EP1_CNT)), (false, 0));

        // History remains readable on request, and B can start its own update.
        log.service(&mut b, &request);
        assert_eq!(read(EP1_CNT), 20);
        assert!(update.service(&mut b, &start));
    }

    #[test]
    fn a_reacquired_port_cannot_finish_the_previous_sysex() {
        let _claim = USB.lock().expect("exclusive USB0");
        let board = Board::init();
        let mut a = configure(board.take_usb().expect("idle"));
        let mut update = FirmwareUpdate::new();
        assert!(!update.service(&mut a, &[[4, 0xf0, 0x22, 0x24]]));
        drop(a);

        let mut b = configure(board.take_usb().expect("released"));
        assert!(!update.service(&mut b, &[[7, 0x35, 0x7f, 0xf7]]));
    }
}

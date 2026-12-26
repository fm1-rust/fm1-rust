//! Check the software stop sequence before USB0 can change owners.
//! Model a single CPU with no DMA. The register trace cannot establish
//! how long a physical bus master continues to access its buffers.
#![expect(dead_code, reason = "Kani selects the hardware stubs by name.")]

use super::*;
use core::sync::atomic::{AtomicU8, Ordering::Relaxed};

// Ignore setup. Once armed, record the exact detach writes and barrier
// while the global claim is still held, even when the owner is dropped.
static STEP: AtomicU8 = AtomicU8::new(0);

fn read_reg(addr: usize) -> u32 {
    u32::from(addr == 0x13e08) // P33 busy at startup
}

fn write_reg(addr: usize, value: u32) {
    if STEP.load(Relaxed) != 0 {
        assert!(CLAIMED.load(Relaxed));
        let expected = match STEP.fetch_add(1, Relaxed) {
            1 => (CON0, 0),
            2 => (CON1, 0),
            3 => (IO, 0x0c),
            _ => panic!("unexpected write during detach"),
        };
        assert_eq!((addr, value), expected);
    }
}

fn barrier() {
    if STEP.load(Relaxed) != 0 {
        assert!(CLAIMED.load(Relaxed));
        assert_eq!(STEP.fetch_add(1, Relaxed), 4);
    }
}

fn finish<T>(board: &Board, owner: T, recover: impl FnOnce(T) -> UsbPort) {
    STEP.store(1, Relaxed);
    if kani::any() {
        let port = recover(owner);
        assert!(board.take_usb().is_none());
        drop(port);
    } else {
        drop(owner);
    }
    assert_eq!(STEP.load(Relaxed), 5);
    assert!(board.take_usb().is_some());
}

#[kani::proof]
#[kani::unwind(17)] // The panel shifts 16 bits during board startup.
#[kani::stub(crate::registers::read, read_reg)]
#[kani::stub(crate::registers::write, write_reg)]
#[kani::stub(crate::registers::csync, barrier)]
fn role_handoff() {
    let board = Board::init();
    let port = board.take_usb().expect("idle USB0");
    match kani::any::<u8>() {
        0 => finish(&board, port.probe(), UsbProbe::into_port),
        1 => {
            // SAFETY: The register model has no DMA or interrupts.
            let mut host = unsafe { port.into_storage_host() };
            // The owner must issue a stop even if the borrower never did.
            core::mem::forget(host.embassy_port());
            finish(&board, host, crate::usb_host::StorageHost::into_port);
        }
        _ => finish(
            &board,
            crate::usb_midi::fixtures::device(port),
            crate::usb_midi::MidiDevice::into_port,
        ),
    }
}

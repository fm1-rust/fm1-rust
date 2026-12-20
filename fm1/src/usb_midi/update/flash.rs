//! CPU0's staging partition and terminal bootloader handoff.

use super::stage::Storage;
use crate::{
    cpu1_hold, registers,
    storage::StoragePort,
    time::{Timers, wait_cycles},
    usb_midi::controller,
};
use core::{convert::Infallible, ptr};

// runtime/storage.c checks the staging range independently, parks a live
// peer for each transfer, and runs from SRAM while XIP is unavailable.
unsafe extern "C" {
    fn fm1_update_probe() -> i32;
    fn fm1_update_erase(offset: u32) -> i32;
    fn fm1_update_io(offset: u32, src: *const u8, dst: *mut u8, len: usize) -> i32;
}

fn status(code: i32) -> Result<(), ()> {
    if code == 0 { Ok(()) } else { Err(()) }
}

pub(super) struct Flash<'a> {
    _port: &'a mut StoragePort,
}

impl<'a> Flash<'a> {
    /// # Safety
    /// Maintain the exclusions and reservations of `FirmwareUpdate::install`
    /// for this entire session, including exclusive use of USB0 at handoff.
    pub(super) unsafe fn probe(port: &'a mut StoragePort) -> Result<Self, i32> {
        // SAFETY: The caller supplies initialized SRAM and excludes external
        // SPI and XIP users. The exclusive port keeps all calls on CPU0.
        status(unsafe { fm1_update_probe() }).map_err(|()| -15)?;
        Ok(Self { _port: port })
    }
}

impl Storage for Flash<'_> {
    fn erase(&mut self, offset: u32) -> Result<(), ()> {
        // SAFETY: Our borrow serializes flash access. The driver checks the
        // whole sector and its alignment before issuing the erase.
        status(unsafe { fm1_update_erase(offset) })
    }

    fn program(&mut self, offset: u32, bytes: &[u8]) -> Result<(), ()> {
        // SAFETY: The driver copies each page from the live slice to its
        // SRAM stack before disabling XIP. It retains no pointer.
        status(unsafe { fm1_update_io(offset, bytes.as_ptr(), ptr::null_mut(), bytes.len()) })
    }

    fn read(&mut self, offset: u32, bytes: &mut [u8]) -> Result<(), ()> {
        // SAFETY: A null source selects read. The driver copies at most len
        // bytes into the exclusive destination and retains no pointer.
        status(unsafe { fm1_update_io(offset, ptr::null(), bytes.as_mut_ptr(), bytes.len()) })
    }

    fn commit(&mut self, record: &[u8; 112]) -> Result<Infallible, ()> {
        registers::with_interrupts_masked(|| {
            // SAFETY: CPU0 owns the debug registers with interrupts masked.
            // The worker's storage stays reserved even after a verified hold.
            if unsafe { cpu1_hold::try_hold() } == 0 {
                // Restore the old interrupt mask before withdrawing the
                // flash record. Leave USB and retained RAM untouched.
                return Err(());
            }

            // Let the host observe a 30 ms disconnect before the loader
            // enumerates. The endpoint storage remains reserved through reset.
            controller::detach();
            controller::sync_tx();
            wait_cycles(Timers::CRYSTAL_HZ / 100 * 3);
            crate::prepare_reset();

            // Release CPU0's retained-RAM write limit (WL82 C0_WR_LIMIT)
            // only on this nonreturning path.
            cpu1_hold::debug_access(1);
            registers::write(0x01ee_e348, 0);
            registers::csync();

            let mailbox = ptr::without_provenance_mut::<u8>(0x01c7_fd88);
            for (i, &byte) in record.iter().enumerate() {
                // SAFETY: The SPL reserves these 112 byte-writable addresses
                // outside the application's RAM, below the vector table at
                // 0x01c7_fe00. Only CPU0 can access the mailbox at handoff.
                unsafe { mailbox.wrapping_add(i).write_volatile(byte) };
            }
            registers::ssync();
            // reset_cores issues CSYNC before setting the reset bit.
            crate::reset_cores();
        })
    }
}

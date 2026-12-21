//! CPU0's staging partition and terminal bootloader handoff.

use super::stage::Storage;
use crate::{
    cpu1_hold, registers,
    storage::Staging,
    time::{Timers, wait_cycles},
    usb_midi::controller,
};
use core::{convert::Infallible, ptr};

impl Storage for Staging<'_> {
    fn erase(&mut self, address: u32) -> Result<(), ()> {
        self.erase_sector(address as usize).map_err(|_| ())
    }

    fn program(&mut self, address: u32, bytes: &[u8]) -> Result<(), ()> {
        self.program_pages(address as usize, bytes).map_err(|_| ())
    }

    fn read(&mut self, address: u32, bytes: &mut [u8]) -> Result<(), ()> {
        self.read_pages(address as usize, bytes).map_err(|_| ())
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

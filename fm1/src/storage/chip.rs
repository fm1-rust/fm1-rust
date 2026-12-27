use super::{Error, Layout, Nor, StoragePort};
#[cfg(fm1)]
use super::{PAGE, partition};

#[cfg(any(fm1, test, kani))]
mod peer;
#[cfg(fm1)]
mod ram;

#[cfg(fm1)]
// SAFETY: fm1-storage.x defines all three nonzero absolute symbols. Only
// their raw addresses are used, so none requires backing storage.
unsafe extern "C" {
    // fm1-storage.x encodes a flash offset and two counts as absolute
    // symbol values. It reserves no bytes at those addresses.
    static __fm1_storage_start: [u8; 0];
    static __fm1_storage_slots: [u8; 0];
    static __fm1_storage_copy_sectors: [u8; 0];
}

#[inline(always)]
pub(super) fn cpu1_checkpoint() {
    #[cfg(fm1)]
    ram::checkpoint();
}

// The linked instruction test drives this same four-word entry.
#[cfg(fm1)]
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
enum Op {
    Probe = 0,
    Read = 1,
    Program = 2,
    Erase = 3,
    #[cfg(feature = "cpu1-probe")]
    CheckPeer = 4,
    TryRead = 5,
    TryProgram = 6,
}

#[cfg(fm1)]
fn status(value: u32) -> Result<(), Error> {
    match value {
        0 => Ok(()),
        1 => Err(Error::Busy),
        2 => Err(Error::Unsupported),
        4 => Err(Error::OutOfRange),
        _ => Err(Error::Io),
    }
}

#[cfg(fm1)]
fn reservation() -> Result<(partition::Partition, Layout), Error> {
    partition::store(
        (&raw const __fm1_storage_start).addr(),
        (&raw const __fm1_storage_slots).addr(),
        (&raw const __fm1_storage_copy_sectors).addr(),
    )
}

#[cfg(fm1)]
impl StoragePort {
    fn transfer(&mut self, op: Op, address: usize, page: &mut [u8; PAGE], len: usize) -> u32 {
        // SAFETY: Only a borrowed CPU0 port can issue a command. The store
        // and staging constructors require the bus and XIP exclusions for
        // all uses. CheckPeer leaves XIP and the flash pins untouched.
        // The SRAM entry retains no pointers and restores XIP before returning.
        unsafe { ram::run(op, address, page, len) }
    }

    fn read_page(&mut self, op: Op, address: usize, dst: &mut [u8]) -> Result<(), Error> {
        if dst.len() > PAGE {
            return Err(Error::OutOfRange);
        }
        let mut page = [0; PAGE];
        status(self.transfer(op, address, &mut page, dst.len()))?;
        dst.copy_from_slice(&page[..dst.len()]);
        Ok(())
    }

    fn program_page(&mut self, op: Op, address: usize, src: &[u8]) -> Result<(), Error> {
        if src.len() > partition::page_room(address) {
            return Err(Error::OutOfRange);
        }
        // The source may itself reside in XIP. Finish the copy before the call.
        let mut page = [0; PAGE];
        page[..src.len()].copy_from_slice(src);
        status(self.transfer(op, address, &mut page, src.len()))
    }

    fn erase_sector(&mut self, address: usize) -> Result<(), Error> {
        status(self.transfer(Op::Erase, address, &mut [0; PAGE], 0))
    }

    /// Exercise the live CPU1 gate without issuing a NOR command.
    #[cfg(feature = "cpu1-probe")]
    #[doc(hidden)]
    pub fn check_peer(&mut self) -> u32 {
        if reservation().is_err() {
            return 4;
        }
        self.transfer(Op::CheckPeer, 0, &mut [0; PAGE], 0)
    }

    /// # Safety
    /// Requires the system-wide exclusion and linker contract of StoragePort::open.
    pub(super) unsafe fn probe(&mut self) -> Result<Layout, Error> {
        let (area, layout) = reservation()?;
        status(self.transfer(Op::Probe, 0, &mut [0; PAGE], 0))?;
        // The probe confirmed the stock SFC mapping and restored XIP.
        // Read the seven aligned header words without borrowing flash.
        const XIP: usize = 0x0200_0000;
        let header =
            [4, 8, 12, 16, 20, 24, 28].map(|off| crate::registers::read(XIP.wrapping_add(off)));
        partition::check_header(area.start, header)?;
        Ok(layout)
    }
}

#[cfg(fm1)]
impl Nor for StoragePort {
    fn read(&mut self, off: usize, dst: &mut [u8]) -> Result<(), Error> {
        self.read_page(Op::Read, reservation()?.0.address(off, dst.len())?, dst)
    }

    fn program(&mut self, off: usize, src: &[u8]) -> Result<(), Error> {
        self.program_page(Op::Program, reservation()?.0.address(off, src.len())?, src)
    }

    fn try_read(&mut self, off: usize, dst: &mut [u8]) -> Result<(), Error> {
        self.read_page(Op::TryRead, reservation()?.0.address(off, dst.len())?, dst)
    }

    fn try_program(&mut self, off: usize, src: &[u8]) -> Result<(), Error> {
        self.program_page(
            Op::TryProgram,
            reservation()?.0.address(off, src.len())?,
            src,
        )
    }

    fn erase(&mut self, off: usize) -> Result<(), Error> {
        self.erase_sector(reservation()?.0.erase(off)?)
    }
}

/// The updater owns the same port but can only address the staging sectors.
#[cfg(all(fm1, feature = "firmware-update"))]
pub(crate) struct Staging<'a>(&'a mut StoragePort);

#[cfg(all(fm1, feature = "firmware-update"))]
impl StoragePort {
    /// # Safety
    /// Maintain the exclusions and reservations of FirmwareUpdate::install
    /// for this entire borrow, including exclusive USB0 use at handoff.
    pub(crate) unsafe fn staging(&mut self) -> Result<Staging<'_>, Error> {
        status(self.transfer(Op::Probe, 0, &mut [0; PAGE], 0))?;
        Ok(Staging(self))
    }
}

#[cfg(all(fm1, feature = "firmware-update"))]
impl Staging<'_> {
    pub(crate) fn erase_sector(&mut self, address: usize) -> Result<(), Error> {
        self.0.erase_sector(partition::UPDATE.sector(address)?)
    }

    pub(crate) fn program_pages(&mut self, address: usize, src: &[u8]) -> Result<(), Error> {
        partition::staging_pages(address, src.len(), |addr, range| {
            self.0.program_page(Op::Program, addr, &src[range])
        })
    }

    pub(crate) fn read_pages(&mut self, address: usize, dst: &mut [u8]) -> Result<(), Error> {
        partition::staging_pages(address, dst.len(), |addr, range| {
            self.0.read_page(Op::Read, addr, &mut dst[range])
        })
    }
}

#[cfg(not(fm1))]
impl StoragePort {
    /// # Safety
    /// Mirrors the target probe contract. Host builds never access a device.
    pub(super) unsafe fn probe(&mut self) -> Result<Layout, Error> {
        Err(Error::Unsupported)
    }
}

#[cfg(not(fm1))]
impl Nor for StoragePort {
    fn read(&mut self, _: usize, _: &mut [u8]) -> Result<(), Error> {
        Err(Error::Unsupported)
    }
    fn program(&mut self, _: usize, _: &[u8]) -> Result<(), Error> {
        Err(Error::Unsupported)
    }
    fn erase(&mut self, _: usize) -> Result<(), Error> {
        Err(Error::Unsupported)
    }
}

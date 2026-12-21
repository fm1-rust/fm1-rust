//! Physical SPI NOR ranges. Validate the whole request before the first command.
#![forbid(unsafe_code)]

use super::{Error, Layout, PAGE, SECTOR};
use Error::{OutOfRange, Unsupported};

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug)]
pub(super) struct Partition {
    pub(super) start: usize,
    end: usize,
}

// Match fm1-storage.x even when an application supplies its own linker script.
// Leave the bootloader and at least one 4 KiB application sector below the store.
#[allow(
    clippy::arithmetic_side_effects,
    reason = "The largest reservation is 2 * 255 slots * 255 sectors * 4096 bytes."
)]
pub(super) fn store(
    start: usize,
    slots: usize,
    sectors: usize,
) -> Result<(Partition, Layout), Error> {
    const END: usize = 0xdc000;
    let layout = Layout {
        slots: u8::try_from(slots).map_err(|_| OutOfRange)?,
        copy_sectors: u8::try_from(sectors).map_err(|_| OutOfRange)?,
    };
    // Each slot owns two complete copies.
    if slots == 0
        || sectors == 0
        || !(0x5000..END).contains(&start)
        || END - start != 2 * slots * layout.copy_bytes()
    {
        return Err(OutOfRange);
    }
    Ok((Partition { start, end: END }, layout))
}

// Words at XIP +4 through +28 in the installed app_area_head. The size
// includes any factory assets covered by the image CRC, starting at 0x4000.
pub(super) fn check_header(start: usize, words: [u32; 7]) -> Result<(), Error> {
    let [entry, size, flags, a, b, c, d] = words;
    if entry != 0x0200_0120
        || flags & 0xff != 0x83
        || a.to_le_bytes() != *b"app_"
        || b.to_le_bytes() != *b"area"
        || c.to_le_bytes() != *b"_hea"
        || d.to_le_bytes()[..2] != *b"d\0"
        || size <= 0x120
        || size as usize > start.saturating_sub(0x4000)
    {
        return Err(Unsupported);
    }
    Ok(())
}

impl Partition {
    pub(super) fn address(self, off: usize, len: usize) -> Result<usize, Error> {
        let address = self.start.checked_add(off).ok_or(OutOfRange)?;
        self.check(address, len)?;
        Ok(address)
    }

    fn check(self, address: usize, len: usize) -> Result<(), Error> {
        if !(self.start..self.end).contains(&address) || len > self.end.saturating_sub(address) {
            return Err(OutOfRange);
        }
        Ok(())
    }

    pub(super) fn erase(self, off: usize) -> Result<usize, Error> {
        self.sector(self.start.checked_add(off).ok_or(OutOfRange)?)
    }

    pub(super) fn sector(self, address: usize) -> Result<usize, Error> {
        self.check(address, SECTOR)?;
        if !address.is_multiple_of(SECTOR) {
            return Err(OutOfRange);
        }
        Ok(address)
    }
}

// A page program wraps within its physical page, even for an unaligned start.
#[allow(
    clippy::arithmetic_side_effects,
    reason = "The remainder is strictly less than PAGE."
)]
pub(super) fn page_room(address: usize) -> usize {
    PAGE - address % PAGE
}

// The updater uses absolute flash addresses and needs no application store.
#[cfg(feature = "firmware-update")]
pub(super) const UPDATE: Partition = Partition {
    start: super::STAGING.start as usize,
    end: super::STAGING.end as usize,
};

#[cfg(feature = "firmware-update")]
#[allow(
    clippy::arithmetic_side_effects,
    reason = "The entire transfer fits in the 20 KiB staging area."
)]
fn take_page(
    base: usize,
    remaining: &mut core::ops::Range<usize>,
) -> Option<(usize, core::ops::Range<usize>)> {
    if remaining.start >= remaining.end {
        return None;
    }
    // The buffer can begin partway through a physical page. Consume only
    // its tail before moving on to whole pages and a possible final prefix.
    let start = remaining.start;
    let physical = base + start;
    remaining.start = remaining.end.min(start + page_room(physical));
    Some((physical, start..remaining.start))
}

#[cfg(feature = "firmware-update")]
pub(super) fn staging_pages(
    address: usize,
    len: usize,
    mut visit: impl FnMut(usize, core::ops::Range<usize>) -> Result<(), Error>,
) -> Result<(), Error> {
    UPDATE.check(address, len)?;
    let mut remaining = 0..len;
    while let Some((physical, range)) = take_page(address, &mut remaining) {
        visit(physical, range)?;
    }
    Ok(())
}

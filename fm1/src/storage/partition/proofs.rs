//! Exercise the same pure range checks used before entering the SRAM shim.

use super::{PAGE, Partition, SECTOR, check_header, page_room, store};

#[kani::proof]
fn linker_layout_fits_exactly() {
    let (start, slots, sectors) = kani::any();
    let result = store(start, slots, sectors);
    // Use 32-bit arithmetic for the target, even on a 64-bit proof host.
    let bytes = 2 * u32::from(slots as u8) * u32::from(sectors as u8) * 4096;
    let valid = (1..=255).contains(&slots)
        && (1..=255).contains(&sectors)
        && (0x5000..0xdc000).contains(&start)
        && start as u32 + bytes == 0xdc000;
    assert_eq!(result.is_ok(), valid);
    if let Ok((part, layout)) = result {
        assert_eq!(part.start, start);
        assert_eq!(part.end, 0xdc000);
        assert_eq!(start % SECTOR, 0);
        assert_eq!(usize::from(layout.slots), slots);
        assert_eq!(layout.copy_bytes(), sectors * SECTOR);
    }
}

#[kani::proof]
fn installed_image_stops_before_store() {
    let start: usize = kani::any();
    let words: [u32; 7] = kani::any();
    if check_header(start, words).is_ok() {
        let size = u64::from(words[1]);
        assert!(size > 0x120);
        assert!(0x4000 + size <= start as u64);
    }
}

#[kani::proof]
fn store_access_is_bounded_and_erase_is_aligned() {
    let part = Partition {
        start: kani::any(),
        end: 0xdc000,
    };
    kani::assume(part.start < part.end);
    let (off, len) = kani::any();
    let capacity = part.end - part.start;
    let access = part.address(off, len);
    assert_eq!(access.is_ok(), off < capacity && len <= capacity - off);
    if let Ok(addr) = access {
        assert_eq!(addr, part.start + off);
        assert!(addr as u32 + len as u32 <= 0xdc000);
    }
    let erase = part.erase(off);
    let valid = off < capacity && SECTOR <= capacity - off && (part.start + off) % 4096 == 0;
    assert_eq!(erase.is_ok(), valid);
    if let Ok(addr) = erase {
        assert_eq!(addr, part.start + off);
    }
}

#[kani::proof]
fn page_room_ends_at_the_next_boundary() {
    let addr: usize = kani::any();
    let room = page_room(addr);
    assert!((1..=PAGE).contains(&room));
    assert_eq!((addr & 0xff) + room, 256);
}

#[cfg(feature = "firmware-update")]
#[kani::proof]
fn staging_erases_only_whole_reserved_sectors() {
    let addr: usize = kani::any();
    let erase = super::UPDATE.sector(addr);
    let valid = (0xe0000..=0xe4000).contains(&addr) && addr % 4096 == 0;
    assert_eq!(erase.is_ok(), valid);
    if let Ok(sector) = erase {
        assert_eq!(sector, addr);
    }
}

#[cfg(feature = "firmware-update")]
#[kani::proof]
#[kani::unwind(2)]
fn staging_checks_the_entire_request_before_io() {
    let (addr, len) = kani::any();
    let valid = (0xe0000..0xe5000).contains(&addr) && len <= 0xe5000 - addr;
    // Stop at the first command. A rejected request must never get here.
    let mut called = false;
    let result = super::staging_pages(addr, len, |physical, range| {
        assert!(!called);
        called = true;
        assert_eq!(physical, addr);
        assert_eq!(range.start, 0);
        Err(super::Error::Io)
    });
    assert_eq!(called, valid && len != 0);
    if !valid {
        assert_eq!(result, Err(super::OutOfRange));
    } else if len == 0 {
        assert_eq!(result, Ok(()));
    } else {
        assert_eq!(result, Err(super::Error::Io));
    }
}

#[cfg(feature = "firmware-update")]
#[kani::proof]
fn every_staging_step_consumes_exactly_one_page_fragment() {
    // Prove the loop invariant for any prefix of a validated request.
    // The suffix starts at zero initially and shrinks strictly on each step.
    let (base, done, len) = kani::any();
    kani::assume(super::UPDATE.check(base, len).is_ok());
    kani::assume(done <= len);
    let mut remaining = done..len;
    let page = super::take_page(base, &mut remaining);
    assert_eq!(remaining.end, len);
    if let Some((physical, range)) = page {
        assert_eq!(range, done..remaining.start);
        assert!(done < remaining.start && remaining.start <= len);
        assert_eq!(physical, base + done);
        let end = base + remaining.start;
        assert_eq!(physical / 256, (end - 1) / 256);
        assert!(remaining.start == len || end % 256 == 0);
        assert!(end <= 0xe5000);
    } else {
        assert_eq!(done, len);
        assert_eq!(remaining.start, len);
    }
}

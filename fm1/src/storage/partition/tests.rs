#[cfg(feature = "firmware-update")]
use super::staging_pages;
use super::{Error, check_header, page_room, store};

#[test]
fn page_programs_cannot_wrap_into_the_start_of_the_page() {
    assert_eq!(page_room(0xd8000), 256);
    assert_eq!(page_room(0xd8020), 224);
    assert_eq!(page_room(0xd80ff), 1);
}

#[test]
fn linker_geometry_must_match_both_copies_and_leave_room_for_the_app() {
    let (part, layout) = store(0xd0000, 3, 2).expect("custom layout");
    assert_eq!((part.start, part.end), (0xd0000, 0xdc000));
    assert_eq!((layout.slots, layout.copy_sectors), (3, 2));
    for (start, slots, sectors) in [
        (0x4000, 108, 1),
        (0xdc000, 0, 1),
        (0xdc000, 1, 0),
        (0xd8000, 258, 1),
        (0xd8000, 2, 257),
        (0xd8000, 1, 1),
        (usize::MAX, 1, 1),
    ] {
        let error = store(start, slots, sectors).expect_err("invalid geometry");
        assert_eq!(error, Error::OutOfRange);
    }
}

#[test]
fn store_offsets_and_sector_erases_stay_inside_the_reservation() {
    let (part, _) = store(0xd8000, 2, 1).expect("default layout");
    assert_eq!(part.address(0, 0x4000), Ok(0xd8000));
    assert_eq!(part.address(0x3fff, 1), Ok(0xdbfff));
    for (off, len) in [(0x3fff, 2), (0x4000, 0), (usize::MAX, 1), (1, usize::MAX)] {
        assert_eq!(part.address(off, len), Err(Error::OutOfRange));
    }
    assert_eq!(part.erase(0x3000), Ok(0xdb000));
    for off in [1, 0x3001, 0x4000, usize::MAX] {
        assert_eq!(part.erase(off), Err(Error::OutOfRange));
    }
}

#[test]
fn installed_image_may_end_exactly_at_the_store() {
    let words = [
        0x0200_0120,
        0xd4000,
        0xffff_ff83,
        u32::from_le_bytes(*b"app_"),
        u32::from_le_bytes(*b"area"),
        u32::from_le_bytes(*b"_hea"),
        u32::from_le_bytes(*b"d\0xx"),
    ];
    assert_eq!(check_header(0xd8000, words), Ok(()));
    assert_eq!(check_header(0xd0000, words), Err(Error::Unsupported));
    for (index, value) in [
        (0, 0x120),
        (1, 0x120),
        (1, 0xd4001),
        (2, 0),
        (3, 0),
        (4, 0),
        (5, 0),
        (6, 0),
        (6, 0x0164),
    ] {
        let mut bad = words;
        bad[index] = value;
        assert_eq!(check_header(0xd8000, bad), Err(Error::Unsupported));
    }
}

#[cfg(feature = "firmware-update")]
#[test]
fn staging_checks_the_whole_request_before_visiting_any_page() {
    assert_eq!(super::UPDATE.sector(0xe4000), Ok(0xe4000));
    for addr in [0xdf000, 0xe0001, 0xe5000, usize::MAX] {
        assert_eq!(super::UPDATE.sector(addr), Err(Error::OutOfRange));
    }
    for (addr, len) in [
        (0xdffff, 1),
        (0xe4e00, 513),
        (0xe5000, 0),
        (0xe0000, usize::MAX),
    ] {
        let result = staging_pages(addr, len, |_, _| unreachable!("invalid request"));
        assert_eq!(result, Err(Error::OutOfRange));
    }
    assert_eq!(staging_pages(0xe0000, 0, |_, _| Err(Error::Io)), Ok(()));
}

#[cfg(feature = "firmware-update")]
#[test]
fn full_staging_area_visits_all_eighty_pages_in_order() {
    let mut pages = 0;
    staging_pages(0xe0000, 0x5000, |address, range| {
        assert_eq!(address, 0xe0000 + pages * 256);
        assert_eq!(range, pages * 256..(pages + 1) * 256);
        pages += 1;
        Ok(())
    })
    .expect("whole staging area");
    assert_eq!(pages, 80);
}

#[cfg(feature = "firmware-update")]
#[test]
fn staging_splits_at_physical_pages_and_stops_on_error() {
    let mut expected = [(0xe0020, 0..224), (0xe0100, 224..480), (0xe0200, 480..512)].into_iter();
    staging_pages(0xe0020, 512, |address, range| {
        assert_eq!(expected.next(), Some((address, range)));
        Ok(())
    })
    .expect("unaligned body");
    assert_eq!(expected.next(), None);

    let mut seen = [0xe4d00, 0xe4e00].into_iter();
    let result = staging_pages(0xe4d00, 768, |address, _| {
        assert_eq!(seen.next(), Some(address));
        if address == 0xe4e00 {
            Err(Error::Busy)
        } else {
            Ok(())
        }
    });
    assert_eq!(result, Err(Error::Busy));
    assert_eq!(seen.next(), None);
}

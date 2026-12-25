// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0

use super::{Backoff, SUPPRESS_REQUEST, timing};

#[test]
fn scan_window_leaves_four_idle_slots() {
    assert_eq!(timing(64, 60), (64, 60));
    assert_eq!(timing(64, 63), (64, 60));
    assert_eq!(timing(4, 1), (5, 1));
    assert_eq!(timing(4, 0), (4, 0));
    assert_eq!(timing(0, 0), (5, 1));
    assert_eq!(timing(u16::MAX, u16::MAX), (65_535, 65_531));
}

#[test]
fn only_due_requests_draw_random_bytes() {
    let mut backoff = Backoff::new();
    let mut draws = 0;
    let mut draw = || {
        draws += 1;
        1
    };

    // Two missed responses double the range. A draw of one then defers
    // the next request by one scannable advertisement.
    assert_eq!(backoff.observe(0, &mut draw), Some(0));
    assert_eq!(backoff.observe(6, &mut draw), Some(0));
    assert_eq!(backoff.observe(0, &mut draw), Some(SUPPRESS_REQUEST));
    assert_eq!(backoff.observe(2, &mut draw), None);
    assert_eq!(backoff.observe(4, &mut draw), None);
    assert_eq!(backoff.observe(4, &mut draw), None);
    assert_eq!(backoff.mask, 1);
    assert_eq!(backoff.observe(6, &mut draw), Some(0));
    assert_eq!(draws, 3);

    // A second answered request halves the range. The duplicate response
    // above could not count toward that pair.
    assert_eq!(backoff.observe(0, || 1), Some(SUPPRESS_REQUEST));
    assert_eq!(backoff.observe(4, || 1), None);
    assert_eq!(backoff.mask, 0);
}

#[test]
fn range_saturates_and_an_opposite_outcome_breaks_a_pair() {
    let mut backoff = Backoff::new();
    assert_eq!(backoff.observe(0, || 0), Some(0));
    for _ in 0..18 {
        assert_eq!(backoff.observe(0, || 0), Some(0));
    }
    assert_eq!(backoff.mask, u8::MAX);
    assert_eq!(backoff.observe(4, || 0), None);
    assert_eq!(backoff.observe(0, || 0), Some(0));
    assert_eq!(backoff.observe(0, || 0), Some(0));
    assert_eq!(backoff.observe(4, || 0), None);
    assert_eq!(backoff.mask, u8::MAX);
    for _ in 0..18 {
        assert_eq!(backoff.observe(0, || 0), Some(0));
        assert_eq!(backoff.observe(4, || 0), None);
    }
    assert_eq!(backoff.mask, 0);
}

#[test]
fn all_random_bytes_match_the_original_one_byte_countdown() {
    for bits in 0..=8 {
        let upper = 1u16 << bits;
        for byte in 0..=u8::MAX {
            let mut backoff = Backoff {
                mask: (upper - 1).to_le_bytes()[0],
                ..Backoff::new()
            };
            let request = backoff.observe(0, || byte);
            let count = (1 + u16::from(byte) % upper).to_le_bytes()[0].max(1);
            assert_eq!(backoff.skip, count - 1);
            assert_eq!(request, Some(if count == 1 { 0 } else { SUPPRESS_REQUEST }));
        }
    }
}

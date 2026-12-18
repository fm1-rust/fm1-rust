// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0

use super::{
    ChannelUpdate, ConnectionUpdate, Pending, Role, distance, first_anchor, widening_us,
    window_offset,
};

fn pending(channels: u16, timing: u16) -> Pending {
    Pending {
        channels: Some(ChannelUpdate {
            map: [1, 2, 3, 4, 5],
            instant: channels,
        }),
        timing: Some(ConnectionUpdate {
            win_size: 1,
            win_offset: 0,
            interval: 24,
            latency: 0,
            timeout: 200,
            instant: timing,
        }),
    }
}

#[test]
fn simultaneous_changes_are_taken_once_before_the_same_instant() {
    let mut changes = pending(0, 0);
    assert!(changes.take_due(65534).is_empty());
    let due = changes.take_due(65535);
    assert_eq!(due.channels.map(|c| c.map), Some([1, 2, 3, 4, 5]));
    assert_eq!(due.timing.map(|t| t.interval), Some(24));
    assert!(changes.is_empty());
    assert!(changes.take_due(0).is_empty());
}

#[test]
fn skipped_instants_are_consumed_without_taking_future_changes() {
    let mut changes = pending(65535, 7);
    let due = changes.take_due(2);
    assert!(due.channels.is_some());
    assert!(due.timing.is_none());
    assert!(!changes.is_empty());
    let next = changes.take_due(7);
    assert!(next.channels.is_none());
    assert!(next.timing.is_some());
    assert!(changes.is_empty());
}

#[test]
fn widening_keeps_the_minimum_rounding_and_32_bit_wrap() {
    for (sca, ppm) in [700u64, 450, 350, 300, 275, 250, 230, 220]
        .into_iter()
        .enumerate()
    {
        for interval in 0..=u16::MAX {
            let numerator = u64::from(interval) * 1_250 * ppm + 999_999;
            let drift = (numerator & 0xffff_ffff) / 1_000_000;
            let expected = (2 + 2 * drift).max(16) as u32;
            assert_eq!(widening_us(interval, sca as u8), expected);
        }
    }
    assert_eq!(widening_us(3200, 0xff), 1762);
}

#[test]
fn first_anchor_accounts_for_late_matches_and_clamps_to_two_slots() {
    assert_eq!(first_anchor(3, 625), 9);
    assert_eq!(first_anchor(3, 626), 8);
    assert_eq!(first_anchor(3, 1125), 8);
    assert_eq!(first_anchor(3, 1126), 7);
    assert_eq!(first_anchor(0, 5000), 2);
    assert_eq!(first_anchor(3, u32::MAX - 124), 2);
    assert_eq!(first_anchor(3, u32::MAX - 123), 9);
}

#[test]
fn window_offsets_only_enable_nonzero_delays() {
    assert_eq!(window_offset(0, Role::Central), 0);
    assert_eq!(window_offset(0, Role::Peripheral), 0);
    assert_eq!(window_offset(1, Role::Central), 0x8002);
    assert_eq!(window_offset(1, Role::Peripheral), 0x8001);
}

#[test]
fn event_distance_wraps_at_sixteen_bits() {
    assert_eq!(distance(0, 65535), 1);
    assert_eq!(distance(65535, 0), -1);
    assert_eq!(distance(0, 0), 0);
    assert_eq!(distance(32768, 0), i16::MIN);
    assert_eq!(distance(0, 32768), i16::MIN);
}

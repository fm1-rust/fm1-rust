// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0

use super::{
    ChannelUpdate, ConnectionUpdate, DriverState, Pending, Role, distance, first_anchor,
    take_event, widening_us, window_offset, window_us,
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
fn startup_and_duplicate_interrupts_preserve_the_next_reception() {
    let mut state = DriverState::new();
    state.last_evt = u16::MAX;
    state.rx_seen = true;
    assert_eq!(take_event(&mut state, 0), None);
    assert_eq!(take_event(&mut state, 1), Some((0, true)));
    state.rx_seen = true;
    assert_eq!(take_event(&mut state, 1), None);
    assert_eq!(take_event(&mut state, 2), Some((1, true)));
}

#[test]
fn wrap_delivers_last_event_and_prepares_instant_zero() {
    let mut state = DriverState::new();
    state.last_evt = 65533;
    state.pending = pending(0, 0);
    assert_eq!(take_event(&mut state, 65535), Some((65534, false)));
    assert!(state.pending.take_due(state.last_evt).is_empty());

    state.rx_seen = true;
    assert_eq!(take_event(&mut state, 0), Some((65535, true)));
    let due = state.pending.take_due(state.last_evt);
    assert!(due.channels.is_some() && due.timing.is_some());
    assert_eq!(distance(0, state.last_evt), 1);
    assert_eq!(take_event(&mut state, 0), None);
    assert_eq!(take_event(&mut state, 1), Some((0, false)));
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
            let expected = (2 + 2 * drift).max(16);
            let class = u8::try_from(sca).expect("eight SCA classes");
            assert_eq!(u64::from(widening_us(interval, class)), expected);
        }
    }
    assert_eq!(widening_us(3200, 0xff), 1762);
}

#[test]
fn first_and_updated_receive_windows_use_different_margins() {
    assert_eq!(window_us(1, 2, 0), 2500);
    assert_eq!(window_us(1, 1, 0), 1875);
    assert_eq!(window_us(1, 1, 16), 1891);
    assert_eq!(window_us(255, 1, 8590), 327_965);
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

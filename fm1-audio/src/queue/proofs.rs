//! Single-step decisions under SPSC ownership and ordered publication.
//! No loops, IRQ timing assumptions, or model of hardware memory barriers.
use super::*;
use core::num::NonZeroU32;

#[kani::proof]
fn queue_slot_ownership() {
    // The observed occupancy is bounded by the two physical slots.
    let take: u32 = kani::any();
    let queued: u32 = kani::any();
    kani::assume(queued <= 2);
    let put = take.wrapping_add(queued);
    let write = write_slot(put, take);
    let read = read_slot(put, take);
    assert_eq!(write.is_some(), queued < 2);
    assert_eq!(read.is_some(), queued > 0);
    if let Some(slot) = write {
        assert!(slot < 2 && Some(slot) != read);
        let next = put.wrapping_add(1);
        assert_eq!(next.wrapping_sub(take), queued + 1);
        assert_eq!(read_slot(next, put), Some(slot));
        kani::cover!(next == 0 && queued == 1);
    }
    if let Some(slot) = read {
        let next = take.wrapping_add(1);
        assert!(slot < 2 && put.wrapping_sub(next) == queued - 1);
        kani::cover!(next == 0 && queued == 2);
    }
}

#[kani::proof]
fn queue_refill_admission() {
    let irq: u32 = kani::any();
    // Time from entry to this check is less than one TIMER4 turn.
    let age: u32 = kani::any();
    let now = irq.wrapping_add(age);
    let max_age: u32 = kani::any();
    let popped: bool = kani::any();
    let current: bool = kani::any();
    let written: bool = kani::any();
    let full: bool = kani::any();
    let halves: u32 = kani::any();
    let interval =
        NonZeroU32::new(halves).map_or(RefillInterval::Uncertain, RefillInterval::Elapsed);
    let result = if written {
        Refill::Written
    } else {
        Refill::Late
    };
    let mut window = if popped { Window::Popped } else { Window::Idle };
    window.record(irq, result, interval, current);
    let fresh =
        popped && current && written && halves == 1 && age < max_age && max_age <= BLOCK_TICKS;
    let first = window.take(full, now, max_age);
    assert_eq!(first, fresh && full);
    let second = window.take(true, now, max_age);
    assert_eq!(second, fresh && !full);
    assert!(!window.take(true, now, max_age));
    kani::cover!(second && now < irq && max_age == 16_800);
}

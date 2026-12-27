use super::*;
use core::num::NonZeroU32;

const ONE: RefillInterval = RefillInterval::Elapsed(NonZeroU32::MIN);
const LIMIT: u32 = 16_800;
const MIX: OutputBlock = [[i32::MIN, i32::MAX]; OUTPUT_FRAMES];

fn block(id: u32) -> OutputBlock {
    core::array::from_fn(|frame| {
        let sample = id
            .wrapping_mul(256)
            .wrapping_add(u32::try_from(frame).expect("128 frames"));
        [sample.cast_signed(), !sample.cast_signed()]
    })
}

#[test]
fn every_eight_operation_trace_across_wrap() {
    // Independently count successful pushes and pops. Each bit chooses
    // the next endpoint, including long producer and consumer stalls.
    for events in u8::MIN..=u8::MAX {
        let mut queue = PcmQueue::new();
        *queue.put.0.get_mut() = u32::MAX - 1;
        let (mut tx, mut rx) = queue.split();
        let (mut pushed, mut popped) = (0_u32, 0_u32);
        for bit in 0..8 {
            let full = pushed.abs_diff(popped) == 2;
            assert_eq!(tx.is_full(), full);
            if events & (1 << bit) != 0 {
                assert_eq!(tx.try_push(&block(pushed), pushed), !full);
                pushed = pushed.wrapping_add(u32::from(!full));
            } else {
                let mut out = MIX;
                let actual = rx.try_pop(&mut out);
                if pushed == popped {
                    assert_eq!(actual, None);
                    assert_eq!(out, MIX);
                } else {
                    assert_eq!(actual, Some(popped));
                    assert_eq!(out, block(popped));
                    popped = popped.wrapping_add(1);
                }
            }
        }
        while popped != pushed {
            let mut out = MIX;
            assert_eq!(rx.try_pop(&mut out), Some(popped));
            assert_eq!(out, block(popped));
            popped = popped.wrapping_add(1);
        }
        let mut out = MIX;
        assert_eq!(rx.try_pop(&mut out), None);
    }
}

#[test]
fn resplit_discards_old_work() {
    let mut queue = PcmQueue::new();
    let (mut tx, _) = queue.split();
    assert!(tx.try_push(&MIX, 0));
    let (mut tx, mut rx) = queue.split();
    let mut out = [[0; 2]; OUTPUT_FRAMES];
    assert_eq!(rx.try_pop(&mut out), None);
    assert!(tx.try_push(&MIX, u32::MAX));
    assert_eq!(rx.try_pop(&mut out), Some(u32::MAX));
    assert_eq!(out, MIX);
}

#[test]
fn worker_catches_up_after_irq_then_only_one_admission() {
    let mut queue = PcmQueue::new();
    let (mut tx, mut rx) = queue.split();
    let mut out = [[0; 2]; OUTPUT_FRAMES];
    let irq = u32::MAX - 32;
    assert!(tx.try_push(&MIX, 0));
    assert_eq!(rx.try_pop(&mut out), Some(0));
    rx.record_refill(irq, Refill::Written, ONE, true);
    assert!(!rx.take_window(irq, LIMIT));
    assert!(tx.try_push(&MIX, 1));
    assert!(!rx.take_window(irq.wrapping_add(32), LIMIT));
    assert!(tx.try_push(&MIX, 2));
    let now = irq.wrapping_add(LIMIT - 1);
    assert!(rx.take_window(now, LIMIT));
    assert!(!rx.take_window(now, LIMIT));
    rx.record_refill(irq, Refill::Written, ONE, true);
    assert!(!rx.take_window(now, LIMIT));
}

#[test]
fn next_interrupt_revokes_unspent_window() {
    let mut queue = PcmQueue::new();
    let (mut tx, mut rx) = queue.split();
    let mut out = [[0; 2]; OUTPUT_FRAMES];
    assert!(tx.try_push(&MIX, 0));
    assert!(tx.try_push(&MIX, 1));
    assert_eq!(rx.try_pop(&mut out), Some(0));
    rx.record_refill(0, Refill::Written, ONE, true);
    assert!(tx.try_push(&MIX, 2));
    assert_eq!(rx.try_pop(&mut out), Some(1));
    assert!(tx.try_push(&MIX, 3));
    assert!(!rx.take_window(1, LIMIT));
    rx.record_refill(1, Refill::Written, ONE, true);
    rx.record_refill(2, Refill::WouldBlock, RefillInterval::First, false);
    assert!(!rx.take_window(3, LIMIT));
}

#[test]
fn skip_bad_refill_expired_window_and_pause() {
    let mut queue = PcmQueue::new();
    let (mut tx, mut rx) = queue.split();
    let mut out = [[0; 2]; OUTPUT_FRAMES];
    let gap = RefillInterval::Elapsed(NonZeroU32::new(2).expect("positive"));
    assert_eq!(rx.try_pop(&mut out), None);
    rx.record_refill(0, Refill::Written, ONE, true);
    assert!(tx.try_push(&MIX, 0));
    assert!(tx.try_push(&MIX, 0));
    assert!(!rx.take_window(0, LIMIT));
    for (result, interval, current) in [
        (Refill::Written, RefillInterval::First, true),
        (Refill::Written, RefillInterval::Uncertain, true),
        (Refill::Written, gap, true),
        (Refill::Written, ONE, false),
        (Refill::WouldBlock, ONE, true),
        (Refill::Late, ONE, true),
    ] {
        assert_eq!(rx.try_pop(&mut out), Some(0));
        rx.record_refill(0, result, interval, current);
        assert!(tx.try_push(&MIX, 0));
        assert!(!rx.take_window(1, LIMIT));
    }
    for (now, limit) in [(LIMIT, LIMIT), (0, 0), (1, BLOCK_TICKS + 1)] {
        assert_eq!(rx.try_pop(&mut out), Some(0));
        rx.record_refill(0, Refill::Written, ONE, true);
        assert!(tx.try_push(&MIX, 0));
        assert!(!rx.take_window(now, limit));
        assert!(!rx.take_window(now, BLOCK_TICKS));
    }
    assert_eq!(rx.try_pop(&mut out), Some(0));
    rx.record_refill(0, Refill::Written, ONE, true);
    assert!(tx.try_push(&MIX, 0));
    rx.reset_window();
    assert!(!rx.take_window(1, LIMIT));
}

//! An independent producer numbers 132 retirements. No task polls are
//! needed in the middle. CPU0, USB0, miss recovery and caller cancellation
//! are serialized just as in the production driver.
#![forbid(unsafe_code)]
#![allow(
    clippy::panic,
    reason = "Fail on an unexpected publication or missing wake in a replay."
)]
use super::*;
use static_cell::ConstStaticCell;
type Group = [[u8; 512]; 8];

fn step(index: u8) {
    match index {
        0 | 66 => tx_event(0),
        65 => csw(TAG, None, true),
        131 => csw(TAG + 1, None, true),
        1..=64 | 67..=130 => {
            assert_eq!(rd(RXCSR), Ok(0x20));
            event(1, 64, index, true);
        }
        _ => unreachable!(),
    }
}

fn check(group: &Group, start: u8) {
    for (tag, packet) in (start..).zip(group.as_flattened().as_chunks::<64>().0) {
        assert_eq!(packet, &[tag; 64]);
    }
}

#[test]
fn irq_queued_finish_at_every_boundary() {
    static PAGE: ConstStaticCell<Group> = ConstStaticCell::new([[0; 512]; 8]);
    let _claim = USB.lock().expect("port");
    let mut h = host();
    let mut page = CachePage::new(PAGE.take());
    for cut in 0..=133 {
        if cfg!(miri) && !matches!(cut, 1 | 133) {
            continue;
        }
        h.with_port(|port| {
            let (_rx, _tx) = pair(port);
            let mut seen = 0;
            let wake = Arc::new(Reenter::default());
            let waker = Waker::from(wake.clone());
            let mut cx = Context::from_waker(&waker);
            let issued = cut >= 66;
            let keep = cut == 133;
            let mut spare = [[0x5d; 512]; 8];
            {
                let mut job = pin!(port.read_queued_irq(47, 913, &mut page, |g| {
                    seen += 1;
                    check(g, 1);
                    // The callback runs outside the lock, with io still held.
                    on_usb0_interrupt();
                    assert!(!port.take_queued(913, &mut spare));
                }));
                assert!(job.as_mut().poll(&mut cx).is_pending());
                for index in 0..if issued { 132 } else { 66 } {
                    if index == cut {
                        assert!(port.discard_queued());
                        assert!(!port.discard_queued());
                    }
                    step(index);
                    if index == 65 && issued {
                        assert_eq!(rd(TXCSR), Ok(1));
                        assert_eq!(port.command_sample().expect("queue fixture").tag, TAG + 1);
                    }
                }
                if cut == 132 {
                    assert!(port.discard_queued());
                }
                assert_eq!(wake.0.load(Relaxed), 1);
                let Poll::Ready(Ok(r)) = job.as_mut().poll(&mut cx) else {
                    panic!("pair not done")
                };
                assert_eq!(
                    (r.delivered, r.issued, r.cached, r.gap.is_some()),
                    (keep, issued, keep, issued)
                );
            }
            assert_eq!(seen, usize::from(keep));
            check(page.storage().expect("queue fixture"), 1);
            assert!(!port.take_queued(47, &mut spare));
            assert_eq!(spare, [[0x5d; 512]; 8]);
            assert_eq!(port.take_queued(913, &mut spare), keep);
            if keep {
                check(&spare, 67);
            } else {
                assert_eq!(spare, [[0x5d; 512]; 8]);
            }
            assert!(!port.take_queued(913, &mut spare));
            // A fresh command must use tag + 2 even after a skipped leg.
            if !cfg!(miri) {
                let mut single = pin!(port.read_eight_irq(0, &mut spare));
                assert!(poll_once(single.as_mut()).is_pending());
                tx_event(0);
                payload(64);
                csw(TAG + 2, None, true);
                assert_eq!(poll_once(single), Poll::Ready(Ok(())));
            }
        });
    }
}

#[test]
fn irq_queued_first_visible_while_second_progresses() {
    static PAGE: ConstStaticCell<Group> = ConstStaticCell::new([[0; 512]; 8]);
    let _claim = USB.lock().expect("port");
    let mut page = CachePage::new(PAGE.take());
    host().with_port(|port| {
        let (_rx, _tx) = pair(port);
        let wake = Arc::new(Reenter::default());
        let waker = Waker::from(wake.clone());
        let mut cx = Context::from_waker(&waker);
        let delivered = Cell::new(false);
        let mut dst = [[0; 512]; 8];
        let mut job = pin!(port.read_queued_irq(8, 0, &mut page, |g| {
            assert!(!delivered.replace(true));
            check(g, 1);
            assert!(port.discard_queued());
            step(66);
            check(g, 1);
        }));
        assert!(job.as_mut().poll(&mut cx).is_pending());
        for i in 0..65 {
            step(i);
        }
        csw(TAG, None, false);
        assert_eq!(wake.0.load(Relaxed), 1);
        assert!(job.as_mut().poll(&mut cx).is_pending());
        assert!(delivered.get());
        for i in 67..131 {
            step(i);
        }
        csw(TAG + 1, None, false);
        assert_eq!(wake.0.load(Relaxed), 2);
        let Poll::Ready(Ok(r)) = job.as_mut().poll(&mut cx) else {
            panic!("lost wake")
        };
        assert!(r.delivered && r.issued && !r.cached);
        assert!(!port.take_queued(0, &mut dst));
    });
}

#[test]
#[cfg_attr(miri, ignore = "full native sweep")]
fn irq_queued_bad_status_poison_even_on_discard() {
    static PAGE: ConstStaticCell<Group> = ConstStaticCell::new([[0; 512]; 8]);
    let _claim = USB.lock().expect("port");
    let mut h = host();
    let mut page = CachePage::new(PAGE.take());
    for first in [true, false] {
        for byte in 0..13 {
            for withdraw in [true, false] {
                h.with_port(|port| {
                    let (_rx, _tx) = pair(port);
                    {
                        let mut j =
                            pin!(port.read_queued_irq(12, 20, &mut page, |_| panic!("bad credit")));
                        assert!(poll_once(j.as_mut()).is_pending());
                        for i in 0..if first { 65 } else { 131 } {
                            step(i);
                        }
                        if withdraw {
                            assert!(port.discard_queued());
                        }
                        csw(if first { TAG } else { TAG + 1 }, Some(byte), true);
                        detached();
                        assert!(matches!(poll_once(j), Poll::Ready(Err(_))));
                    }
                    assert!(page.storage().is_some());
                    assert!(!port.take_queued(20, page.storage().expect("queue fixture")));
                });
            }
        }
    }
}

#[test]
#[cfg_attr(miri, ignore = "native sweep including deliberate forget")]
fn irq_queued_hard_abort_or_forget() {
    static PAGE: ConstStaticCell<Group> = ConstStaticCell::new([[0; 512]; 8]);
    let _claim = USB.lock().expect("port");
    let mut h = host();
    let mut page = CachePage::new(PAGE.take());
    for cut in 0..=133 {
        let leak = cut == 133;
        h.with_port(|port| {
            let (_rx, _tx) = pair(port);
            let mut j =
                Box::pin(port.read_queued_irq(0, 8, &mut page, |_| panic!("unexpected poll")));
            assert!(poll_once(j.as_mut()).is_pending());
            for i in 0..cut.min(132) {
                step(i);
            }
            if leak {
                forget(j);
                assert!(page.storage().is_none());
            } else {
                drop(j);
                let g = page.storage().expect("queue fixture");
                g.fill([0xe8; 512]);
                detached();
                assert_eq!(g, &[[0xe8; 512]; 8]);
            }
        });
    }
    detached();
    assert!(catch_unwind(AssertUnwindSafe(|| h.with_port(|_| ()))).is_err());
    // Only the fixture creates a fresh synthetic board after a leaked host.
    locked(|p| p.queue = queue::Queue::EMPTY);
}

#[test]
#[cfg_attr(miri, ignore = "native cache invalidation")]
fn irq_queued_intervening_loan_revokes_hit() {
    static PAGE: ConstStaticCell<Group> = ConstStaticCell::new([[0; 512]; 8]);
    let _claim = USB.lock().expect("port");
    let mut page = CachePage::new(PAGE.take());
    let mut dst = [[0; 512]; 8];
    host().with_port(|port| {
        let (_rx, _tx) = pair(port);
        let mut j = pin!(port.read_queued_irq(0, 8, &mut page, |g| check(g, 1)));
        assert!(poll_once(j.as_mut()).is_pending());
        for i in 0..132 {
            step(i);
        }
        assert!(matches!(
            poll_once(j),
            Poll::Ready(Ok(PairResult { cached: true, .. }))
        ));
        {
            let mut j = pin!(port.read_eight_irq(50, &mut dst));
            assert!(poll_once(j.as_mut()).is_pending());
            tx_event(0);
            payload(64);
            csw(TAG + 2, None, true);
            assert_eq!(poll_once(j), Poll::Ready(Ok(())));
        }
        assert!(!port.take_queued(8, &mut dst));
        check(&dst, 0);
    });
}

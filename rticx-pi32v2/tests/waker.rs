//! Waker identity must be stable across polls and distinct between slots,
//! even when the factory, concrete future type, and dispatcher are identical.
use core::{
    future::poll_fn,
    task::{Poll, Waker},
};
use rticx_pi32v2::executor::{Binding, Slot};
use std::sync::Mutex;

type Saved = Mutex<Option<Waker>>;

async fn wait(_: &'static mut (), saved: &'static Saved) {
    poll_fn(|cx| {
        let mut saved = saved.lock().expect("waker lock");
        if let Some(previous) = saved.take() {
            // Embassy wakes a displaced waiter. Re-registering this task
            // must recognize its saved clone or it wakes itself forever.
            assert!(previous.will_wake(cx.waker()));
            Poll::Ready(())
        } else {
            *saved = Some(cx.waker().clone());
            Poll::Pending
        }
    })
    .await;
}

fn pend() {}

#[test]
fn saved_wakers_only_wake_their_own_task() {
    static A: Binding<(), &'static Saved> = Binding::new(pend);
    static B: Binding<(), &'static Saved> = Binding::new(pend);
    static FIRST: Saved = Mutex::new(None);
    static SECOND: Saved = Mutex::new(None);
    for binding in [&A, &B] {
        let slot = Box::leak(Box::new(Slot::new(wait)));
        // SAFETY: each binding owns a distinct permanent allocation.
        unsafe { binding.install(slot) };
    }
    let dispatch = || {
        // SAFETY: only this test thread drives both installed tasks.
        unsafe {
            A.poll();
            B.poll();
        }
    };
    // SAFETY: each task receives its own input from the owning test thread.
    unsafe {
        assert!(A.try_start(|| (Box::leak(Box::new(())), &FIRST)));
        assert!(B.try_start(|| (Box::leak(Box::new(())), &SECOND)));
    }
    dispatch();
    let saved = |cell: &Saved| cell.lock().expect("waker lock").clone();
    let a = saved(&FIRST).expect("first task asleep");
    let b = saved(&SECOND).expect("second task asleep");
    assert!(!a.will_wake(&b));
    a.wake();
    dispatch();
    assert!(saved(&FIRST).is_none());
    assert!(saved(&SECOND).is_some());
    b.wake();
    dispatch();
    assert!(saved(&SECOND).is_none());
}

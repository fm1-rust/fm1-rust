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

// The generated dispatcher borrows the same nonzero-sized task again after
// the previous future has been dropped. Keep a reference into that task and
// another into the future itself live across suspension.
#[test]
fn reborrow_task_after_pinned_drop() {
    use core::sync::atomic::{AtomicUsize, Ordering};
    use rticx_pi32v2::asynchronous::yield_now::yield_now;

    struct Task(u32);
    static mut TASK: Task = Task(0);
    static BINDING: Binding<Task, u32> = Binding::new(|| {});
    static DROPS: AtomicUsize = AtomicUsize::new(0);

    struct Held<'a>(&'a mut u32);
    impl Drop for Held<'_> {
        fn drop(&mut self) {
            *self.0 = self.0.wrapping_add(1);
            DROPS.fetch_add(1, Ordering::Relaxed);
        }
    }

    async fn work(task: &mut Task, expected: u32) {
        let held = Held(&mut task.0);
        let mut bytes = [0_u8; 256];
        let last = &mut bytes[255];
        *last = 42;
        yield_now().await;
        assert_eq!(*last, 42);
        assert_eq!(*held.0, expected);
    }

    let slot = Box::leak(Box::new(Slot::new(work)));
    // SAFETY: this test is the sole owner of this permanent slot and binding.
    unsafe { BINDING.install(slot) };
    for n in 0_usize..2 {
        // SAFETY: the single dispatcher only lends TASK after reserving the
        // empty slot. No other code accesses TASK. The prior poll has dropped
        // the previous future before this closure can be invoked again.
        let started = unsafe {
            BINDING.try_start(|| {
                let expected = u32::try_from(DROPS.load(Ordering::Relaxed)).expect("two runs");
                let task = &raw mut TASK;
                (&mut *task, expected)
            })
        };
        assert!(started);
        // SAFETY: this thread exclusively drives the installed dispatcher.
        unsafe { BINDING.poll() };
        assert_eq!(DROPS.load(Ordering::Relaxed), n);
        // SAFETY: the same dispatcher handles the self-wake from yield_now.
        unsafe { BINDING.poll() };
        assert_eq!(DROPS.load(Ordering::Relaxed), n.wrapping_add(1));
    }
}

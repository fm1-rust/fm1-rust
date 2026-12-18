//! Exercise the dispatcher from a downstream crate, where the generic poll
//! and the runtime's clone callback can get separate copies of a constant.

use core::{
    future::poll_fn,
    task::{Poll, Waker},
};
use rticx_pi32v2::executor::{ExecSlot, ExecSlotPtr, recover_slot};

async fn wait((): (), (): ()) {
    let mut saved: Option<Waker> = None;
    poll_fn(|cx| {
        if let Some(previous) = &saved {
            // Embassy wakes a displaced waiter. Re-registering this task
            // must recognize its saved clone or it wakes itself forever.
            assert!(previous.will_wake(cx.waker()));
            Poll::Ready(())
        } else {
            saved = Some(cx.waker().clone());
            Poll::Pending
        }
    })
    .await;
}

#[test]
fn saved_waker_matches_the_next_poll() {
    static PTR: ExecSlotPtr = ExecSlotPtr::new();
    let slot = Box::leak(Box::new(ExecSlot::new_from_witness(wait)));
    // SAFETY: The leaked slot stays at this address for the whole test process.
    unsafe { PTR.install(slot) };
    // SAFETY: This is the only dispatcher and uses the installed witness.
    let task = unsafe { recover_slot(wait, &PTR) };
    assert!(task.try_allocate());
    // SAFETY: This dispatcher just reserved the empty slot.
    unsafe { task.spawn(wait((), ())) };
    assert!(task.poll(|| {}));
    task.set_pending();
    assert!(!task.poll(|| {}));
}

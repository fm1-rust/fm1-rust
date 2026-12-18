//! Private ABI between the CPU0 application macro and its dispatcher.
use core::{
    cell::{OnceCell, RefCell},
    fmt,
    future::Future,
    pin::Pin,
    ptr,
    sync::atomic::{AtomicBool, Ordering},
    task::{Context, RawWaker, RawWakerVTable, Waker},
};

/// The non-returning entry frame holds the anonymous future and its factory
/// together. The generated function item is zero-sized.
#[derive(Debug)]
pub struct Slot<F, M> {
    future: RefCell<Option<F>>,
    make: M,
}

impl<F, M> Slot<F, M> {
    pub const fn new(make: M) -> Self {
        Self {
            future: RefCell::new(None),
            make,
        }
    }
}

// An async fn's return type cannot be named in a static. Coerce the slot to
// this interface once, while rustc still knows F. Both operations then use
// that same F without recovering it from a pointer or a second witness.
trait Driver<T: 'static, I> {
    fn try_start(&self, take: fn() -> (&'static mut T, I)) -> bool;
    fn poll(&'static self, signal: &'static Signal);
}

impl<T: 'static, I, F, M> Driver<T, I> for Slot<F, M>
where
    F: Future<Output = ()> + 'static,
    M: Fn(&'static mut T, I) -> F,
{
    fn try_start(&self, take: fn() -> (&'static mut T, I)) -> bool {
        let Ok(mut storage) = self.future.try_borrow_mut() else {
            return false;
        };
        if storage.is_some() {
            return false;
        }
        // Reserve the empty slot before dequeuing or borrowing the task.
        // The same borrow excludes re-entry until construction finishes.
        let (task, input) = take();
        *storage = Some((self.make)(task, input));
        true
    }

    fn poll(&'static self, signal: &'static Signal) {
        let Ok(mut storage) = self.future.try_borrow_mut() else {
            return;
        };
        if !signal.pending.swap(false, Ordering::AcqRel) {
            return;
        }
        // SAFETY: install pins the slot permanently. Only try_start writes
        // into None. Keep the borrow until Pin::set has dropped F in place.
        let mut pinned = unsafe { Pin::new_unchecked(&mut *storage) };
        if let Some(future) = pinned.as_mut().as_pin_mut() {
            let waker = signal.waker();
            if future.poll(&mut Context::from_waker(&waker)).is_ready() {
                pinned.set(None);
            }
        }
    }
}

/// One static per task. Only its dispatcher can reach the installed driver.
pub struct Binding<T: 'static, I: 'static> {
    driver: OnceCell<&'static dyn Driver<T, I>>,
    signal: Signal,
}

// SAFETY: only startup and the owning CPU0 dispatcher may access driver,
// through unsafe methods. Wakers share only the separate Sync signal.
unsafe impl<T, I> Sync for Binding<T, I> {}

impl<T, I> fmt::Debug for Binding<T, I> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Binding").finish_non_exhaustive()
    }
}

impl<T, I> Binding<T, I> {
    pub const fn new(pend: fn()) -> Self {
        Self {
            driver: OnceCell::new(),
            signal: Signal {
                pending: AtomicBool::new(false),
                pend,
            },
        }
    }

    /// # Safety
    /// Install once on CPU0 before enabling dispatch. Keep the slot at this
    /// address forever, accessible only to this binding's dispatcher. The
    /// factory may borrow the task only for the lifetime of its future.
    pub unsafe fn install<F, M>(&'static self, slot: &Slot<F, M>)
    where
        F: Future<Output = ()> + 'static,
        M: Fn(&'static mut T, I) -> F + 'static,
    {
        // SAFETY: the non-returning entry keeps this exact slot live. Only
        // its lifetime changes here. Rust builds the vtable for Slot<F, M>.
        let permanent = unsafe { &*ptr::from_ref(slot) };
        assert!(
            self.driver.set(permanent).is_ok(),
            "executor already installed"
        );
    }

    /// # Safety
    /// Only the owning CPU0 dispatcher may call this after installation.
    /// When the slot is free, take must supply the initialized task and the
    /// next queued input for this binding.
    pub unsafe fn try_start(&'static self, take: fn() -> (&'static mut T, I)) -> bool {
        let driver = self.driver.get().expect("executor accessed before startup");
        if !driver.try_start(take) {
            return false;
        }
        self.signal.pending.store(true, Ordering::Release);
        true
    }

    /// # Safety
    /// Only the owning CPU0 dispatcher may call this after installation.
    pub unsafe fn poll(&'static self) {
        // A sleeping task needs no virtual call or atomic read-modify-write.
        // A racing wake sets pending and requests another dispatcher pass.
        if self.signal.pending.load(Ordering::Relaxed) {
            let driver = self.driver.get().expect("executor accessed before startup");
            driver.poll(&self.signal);
        }
    }
}

struct Signal {
    pending: AtomicBool,
    pend: fn(),
}

impl Signal {
    fn waker(&'static self) -> Waker {
        // SAFETY: every clone points only to this permanent Sync signal.
        // Sharing it requires neither a reference count nor a destructor.
        unsafe { Waker::new(ptr::from_ref(self).cast(), &WAKER) }
    }
}

// Waker::will_wake compares both the per-task signal and the vtable address.
// A static keeps clones and repeated registrations identical across crates.
static WAKER: RawWakerVTable = RawWakerVTable::new(clone_waker, wake, wake, |_| {});

fn clone_waker(data: *const ()) -> RawWaker {
    RawWaker::new(data, &WAKER)
}

/// # Safety
/// `data` must point to the permanent signal supplied by `Signal::waker`.
unsafe fn wake(data: *const ()) {
    // SAFETY: Signal::waker and its clones supply a permanent Signal.
    let signal = unsafe { &*data.cast::<Signal>() };
    signal.pending.store(true, Ordering::Release);
    (signal.pend)();
}

#[cfg(test)]
mod tests {
    extern crate alloc;
    extern crate std;
    use super::*;
    use alloc::boxed::Box;
    use core::{cell::Cell, marker::PhantomPinned, sync::atomic::AtomicUsize, task::Poll};
    use std::sync::Mutex;

    static TASK: Binding<(), ()> = Binding::new(|| {});
    static POLLS: AtomicUsize = AtomicUsize::new(0);
    static DROPS: AtomicUsize = AtomicUsize::new(0);
    static SAVED: Mutex<Option<Waker>> = Mutex::new(None);

    #[derive(Debug)]
    struct Check {
        address: Cell<*const Check>,
        _pin: PhantomPinned,
    }

    fn make(_: &'static mut (), (): ()) -> Check {
        Check {
            address: Cell::new(ptr::null()),
            _pin: PhantomPinned,
        }
    }

    fn poll() {
        // SAFETY: the test thread owns the installed dispatcher.
        unsafe { TASK.poll() }
    }

    fn check_busy() {
        // SAFETY: same dispatcher. A live reservation must leave inputs alone.
        assert!(!unsafe { TASK.try_start(|| unreachable!("busy task consumed an input")) });
    }

    impl Future for Check {
        type Output = ();
        fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
            let address = ptr::from_ref(&*self);
            POLLS.fetch_add(1, Ordering::Relaxed);
            if self.address.get().is_null() {
                self.address.set(address);
                *SAVED.lock().expect("waker lock") = Some(cx.waker().clone());
                // Wake from another context while the dispatcher still holds the
                // pinned future and its RefCell borrow.
                let waker = cx.waker().clone();
                std::thread::spawn(move || waker.wake())
                    .join()
                    .expect("wake during poll");
                poll(); // nested poll must leave the wake pending
                Poll::Pending
            } else {
                assert_eq!(self.address.get(), address);
                Poll::Ready(())
            }
        }
    }

    impl Drop for Check {
        fn drop(&mut self) {
            assert_eq!(self.address.get(), ptr::from_ref(self));
            check_busy();
            DROPS.fetch_add(1, Ordering::Relaxed);
        }
    }

    #[test]
    fn stale_wake_reservation_reentry_and_pinned_drop() {
        let slot = Box::leak(Box::new(Slot::new(make)));
        // SAFETY: TASK exclusively owns this allocation for the program lifetime.
        unsafe { TASK.install(slot) };
        for n in 1..=2 {
            // SAFETY: this thread owns TASK and supplies a fresh unit task.
            assert!(unsafe {
                TASK.try_start(|| {
                    TASK.signal.waker().wake();
                    poll(); // a reservation is not yet an initialized future
                    check_busy();
                    (Box::leak(Box::new(())), ())
                })
            });
            check_busy();
            poll();
            check_busy();
            poll();
            assert_eq!(POLLS.load(Ordering::Relaxed), 2 * n);
            assert_eq!(DROPS.load(Ordering::Relaxed), n);
            let waker = SAVED
                .lock()
                .expect("waker lock")
                .take()
                .expect("poll saved a waker");
            std::thread::spawn(move || waker.wake())
                .join()
                .expect("wake returned");
            poll(); // stale wake on empty slot
            assert_eq!(POLLS.load(Ordering::Relaxed), 2 * n);
        }
    }
}

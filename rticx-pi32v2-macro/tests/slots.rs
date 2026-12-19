//! Exercise the actual entry expansion with two equal-sized slots in optimized builds.
#![allow(
    non_snake_case,
    non_upper_case_globals,
    reason = "Match generated RTICX names."
)]
use core::sync::atomic::Ordering::Relaxed;
use rticx_pi32v2_macro::__entry;

mod __rticx_backend {
    pub mod export {
        pub use core::mem::ManuallyDrop;

        /// # Safety
        /// This test double has no preconditions. Its signature matches the target backend.
        pub unsafe fn reset() {}
    }

    pub mod executor {
        use core::{
            ptr,
            sync::atomic::{AtomicPtr, Ordering::Relaxed},
        };

        pub struct Slot(u32);

        impl Slot {
            pub fn new(factory: fn() -> u32) -> Self {
                Self(factory())
            }
        }

        pub struct Binding(pub AtomicPtr<u32>);
        impl Binding {
            pub const fn new() -> Self {
                Self(AtomicPtr::new(ptr::null_mut()))
            }

            /// # Safety
            /// The test double only compares addresses while both slots are alive.
            pub unsafe fn install(&self, slot: &Slot) {
                self.0.store(ptr::from_ref(&slot.0).cast_mut(), Relaxed);
            }
        }
    }
}

use __rticx_backend::executor::Binding;
static __rticx_internal__First__BINDING: Binding = Binding::new();
static __rticx_internal__Second__BINDING: Binding = Binding::new();

fn __rticx_async_First() -> u32 {
    0
}
fn __rticx_async_Second() -> u32 {
    0
}

#[__entry(First, Second)]
fn distinct_slots() -> bool {
    // A nested post_init item cannot shadow the module's factory.
    fn __rticx_async_First() {}
    __rticx_async_First();
    let first = __rticx_internal__First__BINDING.0.load(Relaxed);
    let second = __rticx_internal__Second__BINDING.0.load(Relaxed);
    !first.is_null() && !second.is_null() && first != second
}

#[test]
fn executor_slots_have_distinct_addresses() {
    // SAFETY: this test is the sole caller of the generated entry. Its backend
    // reset is inert and it only compares task-slot addresses while they are live.
    assert!(unsafe { distinct_slots() });
}

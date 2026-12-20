//! Exercise the public constructor in a separate process from the claim test.

#[test]
fn concurrent_unused_handles_do_not_race() {
    std::thread::scope(|scope| {
        for _ in 0..2 {
            scope.spawn(|| {
                // SAFETY: Neither thread accesses any device or hands a
                // handle to a driver. Only the claim flag is touched.
                let _ = unsafe { wl82_pac::Peripherals::steal() };
            });
        }
    });
}

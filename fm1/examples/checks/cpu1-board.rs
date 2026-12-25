//! Interpreter fixture for a persistent CPU1 launch after Board::take.
#![cfg_attr(target_os = "none", no_std)]
#![cfg_attr(target_os = "none", no_main)]

#[cfg(not(target_os = "none"))]
fn main() {}

#[cfg(target_os = "none")]
mod target {
    use core::{
        hint::spin_loop,
        sync::atomic::{AtomicU32, Ordering},
    };
    use fm1::{
        Board,
        cpu1::{self, BootStatus},
    };

    // SAFETY: The interpreter sets this unique input before main runs.
    #[unsafe(export_name = "fm1_test_claim_cache")]
    static CLAIM_CACHE: AtomicU32 = AtomicU32::new(0);
    // SAFETY: CPU0 alone writes this fixture's unique launch result.
    #[unsafe(export_name = "fm1_test_launch_status")]
    static STATUS: AtomicU32 = AtomicU32::new(0);
    // SAFETY: CPU1 alone writes this fixture's unique progress word.
    #[unsafe(export_name = "fm1_test_worker_phase")]
    static PHASE: AtomicU32 = AtomicU32::new(0);

    // SAFETY: The bootstrap calls this sole SRAM entry once on CPU1's
    // private stack. Its only shared storage is the permanent atomic words.
    #[unsafe(no_mangle)]
    #[unsafe(link_section = ".cpu1.text.rust")]
    extern "C" fn fm1_cpu1_probe_word(challenge: u32) -> ! {
        // SAFETY: The bootstrap checked the context. Publish the original
        // challenge once and remain in the worker with interrupts masked.
        unsafe { cpu1::ready(challenge) };
        PHASE.store(1, Ordering::Release);
        // Only CPU0 can authorize the first job, even if ready() returned.
        while STATUS.load(Ordering::Acquire) != BootStatus::Passed as u32 {
            spin_loop();
        }
        PHASE.store(2, Ordering::Release);
        loop {
            spin_loop();
        }
    }

    // SAFETY: The CRT calls this sole main on CPU0 after initializing RAM.
    #[unsafe(export_name = "main")]
    extern "C" fn main() -> ! {
        let board = Board::take().expect("first board claim");
        let _port = (CLAIM_CACHE.load(Ordering::Relaxed) != 0)
            .then(|| board.take_cache_ram().expect("first cache claim"));
        STATUS.store(u32::MAX, Ordering::Release);
        // SAFETY: The reset prefix held CPU1 before the CRT. Board::take
        // started TIMER4 with CPU0 interrupts still masked. We own the
        // vectors and debug registers, use no flash driver and launch once.
        // The stack and atomics stay reserved even if the worker is held.
        let result = unsafe { cpu1::start_with_timers(&board.timers) };
        STATUS.store(result as u32, Ordering::Release);
        loop {
            spin_loop();
        }
    }

    #[panic_handler]
    fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
        loop {
            spin_loop();
        }
    }
}

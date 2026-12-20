//! Link-only check of the optimized pi32v2 reset path and first driver use.
#![cfg_attr(target_os = "none", no_std)]
#![cfg_attr(target_os = "none", no_main)]

use core::hint::{black_box, spin_loop};

fm1::entry!(app);

fn app(board: fm1::Board) -> ! {
    // Retain the external runtime's constructor and the pre-CRT hold
    // routine without executing either after the board has started.
    black_box::<fn() -> Option<fm1::Board>>(fm1::Board::take);
    #[cfg(target_os = "none")]
    {
        unsafe extern "C" {
            fn fm1_cpu1_try_hold() -> core::ffi::c_int;
        }
        black_box::<unsafe extern "C" fn() -> core::ffi::c_int>(fm1_cpu1_try_hold);
    }
    black_box(board.supply_setup);
    black_box(board.take_power().map(|power| power.reset_cause()));
    if let Some(id) = fm1::identity::bootloader() {
        black_box(id.version());
    }
    {
        let mut rx = board.trs_midi.into_rx();
        let mut bytes = [0; 32];
        let _ = black_box(rx.try_read(&mut bytes));
        black_box(bytes);
    }
    #[cfg(feature = "audio")]
    if let Ok(mut stream) = board.audio.into_stream_with_frames::<128>() {
        // Keep two observations so the optimizer must retain interval
        // estimation as well as the first refill and stream shutdown.
        static SILENCE: fm1::audio::Block<128> = [[0; 2]; 128];
        for _ in 0..2 {
            black_box(stream.try_write_with_interval(|interval| {
                black_box(interval);
                &SILENCE
            }));
        }
    }
    let _display = black_box(board.display.init());
    loop {
        spin_loop();
    }
}

#[cfg(target_os = "none")]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    // Intentionally undefined. If a panic edge survives optimization and
    // section garbage collection, the firmware link must fail.
    unsafe extern "C" {
        safe fn fm1_startup_must_not_panic() -> !;
    }
    fm1_startup_must_not_panic()
}

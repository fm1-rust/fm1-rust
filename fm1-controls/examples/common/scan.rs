use fm1::time::Timers;
use fm1_controls::{Controls, Leds, Scan};

/// Run one standalone lamp diagnostic without an audio or display task.
pub(super) fn run(board: fm1::Board, mut next: impl FnMut(&Scan, u32) -> Leds) -> ! {
    let mut panel = board.panel.into_controls();
    let mut leds = next(&Scan::default(), board.timers.ticks());
    // TIMER4 counts at 24 MHz. Keep column deadlines 2,400 counts apart
    // across rollover. If an entire slot was missed, resume from now.
    const COLUMN: u32 = Timers::CRYSTAL_HZ / Controls::SCAN_HZ;
    let mut last = board.timers.cycles();
    loop {
        let now = board.timers.cycles();
        if now.wrapping_sub(last) < COLUMN {
            core::hint::spin_loop();
            continue;
        }
        last = last.wrapping_add(COLUMN);
        if now.wrapping_sub(last) >= COLUMN {
            last = now;
        }
        // scan() drives the next column before reporting a full sweep.
        // Each frame therefore lights columns 1 through 10, then 0.
        if let Some(scan) = panel.scan(&leds) {
            leds = next(&scan, board.timers.ticks());
        }
    }
}

#[cfg(target_os = "none")]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    fm1::enter_download_mode()
}

//! Find a readable PWM floor. OCT changes the level and SEL previews the fade.
//! Hold HOME for two seconds to return to download mode.
#![allow(missing_docs, reason = "RTICX generates task traits and initializers.")]
#![cfg_attr(target_os = "none", no_std)]
#![cfg_attr(target_os = "none", no_main)]

#[cfg(any(test, target_os = "none"))]
#[path = "rticx-lamp-cal/calibration.rs"]
mod calibration;
#[cfg(any(test, target_os = "none"))]
#[path = "rticx-lamp-cal/screen.rs"]
mod screen;

#[cfg(target_os = "none")]
#[fm1_rticx::app(dispatchers = [SOFT0])]
mod app {
    use super::{
        calibration::{Calibration, View},
        screen,
    };
    use fm1_controls::{Controls, Leds};
    use fm1_graphics::TextGrid;
    use fm1_rticx::{
        bsp::{
            Board, Cpu0,
            display::{Display, SIZE, SpiClock},
            enter_download_mode,
            time::ticks,
        },
        time::{Clock, ExtU32, Timebase, Timer5},
    };

    #[shared]
    struct Shared {
        view: View,
    }

    #[init]
    fn init() -> (Shared, TaskInits) {
        let board = Board::take().expect("CPU0 board");
        let display = board.display.init_with_clock(SpiClock::Div1).expect("LCD");
        let mut calibration = Calibration::new();
        (
            Shared {
                view: calibration.view,
            },
            TaskInits {
                panel: Panel {
                    timer: Clock::start(board.timers.with_panel_scan_rate()),
                    controls: board.panel.into_controls().into(),
                    leds: calibration.next_sweep(),
                    calibration,
                },
                draw: Draw {
                    display: display.into(),
                },
            },
        )
    }

    #[post_init]
    fn start() {
        Draw::spawn(()).expect("one display task");
    }

    #[task(binds = TIMER5, priority = 2, shared = [view])]
    struct Panel {
        timer: Timer5,
        controls: Cpu0<Controls>,
        leds: Leds,
        calibration: Calibration,
    }

    impl RticTask for Panel {
        fn exec(&mut self) {
            self.timer.on_interrupt();
            // Hold each PWM decision for eleven columns at 100 us each.
            // The lower-priority LCD task keeps SPI waits out of this handler.
            if let Some(scan) = self.controls.scan(&self.leds) {
                let before = self.calibration.view;
                if self.calibration.update(&scan, ticks()) {
                    enter_download_mode();
                }
                self.leds = self.calibration.next_sweep();
                let view = self.calibration.view;
                if view != before {
                    self.shared().view.lock(|v| *v = view);
                }
            }
        }
    }

    #[async_task(priority = 1, shared = [view])]
    struct Draw {
        display: Cpu0<Display>,
    }

    impl RticAsyncTask for Draw {
        type SpawnInput = ();

        async fn exec(&mut self, (): ()) {
            self.display.fill_rect(0, 0, SIZE, SIZE, 0).expect("clear");
            let mut grid = TextGrid::new();
            let mut previous = None;
            loop {
                // Release the lock before any SPI traffic. A steady setting
                // needs no redraw, even while the lamps are pulsing.
                let view = self.shared().view.lock(|v| *v);
                if previous != Some(view) {
                    screen::draw(view, previous, &mut grid, |x, y, w, h, color| {
                        self.display
                            .fill_rect(x, y, w, h, color)
                            .expect("indicator");
                    });
                    grid.paint(&mut self.display).expect("labels");
                    previous = Some(view);
                }
                Clock::delay(20.millis()).await;
            }
        }
    }
}

#[cfg(target_os = "none")]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    fm1_rticx::bsp::enter_download_mode()
}

#[cfg(not(target_os = "none"))]
fn main() {}

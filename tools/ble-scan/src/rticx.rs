// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Encrypted Hercules input under concurrent audio, panel, and SPI1 traffic.
#![cfg_attr(target_os = "none", no_std)]
#![cfg_attr(target_os = "none", no_main)]
#![cfg_attr(
    not(any(target_os = "none", test)),
    allow(dead_code, reason = "The RTICX tasks only run on the board")
)]

mod central;
#[cfg(any(target_os = "none", test))]
mod clock;
mod connect;
mod midi;
mod reports;
mod scope;
mod startup;

use central::{Status, scan_config};
use core::{cell::Cell, future::poll_fn, pin::pin, task::Poll};
use embassy_time::Timer;
#[cfg(target_os = "none")]
use fm1_bluetooth::StartError;
use fm1_bluetooth::hci::{Controller, SetupReport};
use fm1_graphics::{Rgb565, palette};
use reports::Reports;
use startup::{Phase, Stage};
use static_cell::StaticCell;
use trouble_host::prelude::Scanner;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Link {
    status: Status,
    encrypted: bool,
    round: u32,
    mtu: u16,
    misses: u16,
    seen: u32,
    events: u32,
    bad: u32,
    packet: Option<[u8; 4]>,
    hci: u8,
    att: Option<u8>,
}

impl Link {
    fn initial(status: &'static str, color: Rgb565) -> Self {
        Self {
            status: (status, color),
            encrypted: false,
            round: 0,
            mtu: 0,
            misses: 0,
            seen: 0,
            events: 0,
            bad: 0,
            packet: None,
            hci: 0,
            att: None,
        }
    }

    fn snapshot(
        reports: &Reports,
        status: Status,
        setup: Option<SetupReport>,
        connected: bool,
    ) -> Self {
        let r = reports.0.borrow();
        let (adv, rsp) = r.counts();
        Self {
            status,
            // The controller only admits encrypted connections. MTU and
            // packet history can stay visible after the peer disconnects.
            encrypted: connected,
            round: r.number,
            mtu: r.mtu.unwrap_or(0),
            misses: r.retries.misses,
            seen: adv.saturating_add(rsp),
            events: r.input.events,
            bad: r.input.bad_headers,
            packet: r.input.last.map(|event| event.packet),
            hci: setup.map_or(0, |s| s.status),
            att: r.input.att_error,
        }
    }
}

const STOP_FAILED: &str = "WL82 BUSY / RESET";

#[cfg(target_os = "none")]
fn failure(err: StartError) -> &'static str {
    match err {
        StartError::StopFailed => STOP_FAILED,
        StartError::Calibration => "CALIBRATION FAILED",
        StartError::InterruptInUse => "IRQ IN USE",
        StartError::Address => "ADDRESS ERROR",
        StartError::Cpu1Active => "CPU1 BUSY",
        _ => "RADIO UNAVAILABLE",
    }
}

fn host_stopped(
    result: Result<(), trouble_host::BleHostError<fm1_bluetooth::hci::Error>>,
) -> &'static str {
    use trouble_host::BleHostError::{BleHost, Controller};

    // The reader or the command that stopped the link can finish first.
    match result {
        Err(
            Controller(fm1_bluetooth::hci::Error::StopFailed)
            | BleHost(trouble_host::Error::Hci(bt_hci::param::Error::HARDWARE_FAILURE)),
        ) => STOP_FAILED,
        _ => "HOST STOPPED",
    }
}

#[test]
fn stop_fault_is_visible_on_both_host_paths() {
    use trouble_host::BleHostError::{BleHost, Controller};
    assert_eq!(
        host_stopped(Err(Controller(fm1_bluetooth::hci::Error::StopFailed))),
        STOP_FAILED
    );
    assert_eq!(
        host_stopped(Err(BleHost(trouble_host::Error::Hci(
            bt_hci::param::Error::HARDWARE_FAILURE
        )))),
        STOP_FAILED
    );
    assert_eq!(
        host_stopped(Err(Controller(fm1_bluetooth::hci::Error::Busy))),
        "HOST STOPPED"
    );
}

// One RTICX wake identity serves TrouBLE, the MIDI client, and their timers.
// Poll both futures once per wake. The handler's RefCell never crosses a
// task boundary, even when an interrupt arrives during a screen update.
async fn run<P: FnMut(Link), R: Fn() -> bool>(
    controller: Controller<'static>,
    mut publish: P,
    retry: R,
) -> &'static str {
    static SETUP: StaticCell<Cell<Option<SetupReport>>> = StaticCell::new();
    let setup = &*SETUP.init(Cell::new(None));
    let Ok(controller) = central::encrypted(controller) else {
        return "POLICY FAILED";
    };
    Stage::Build.mark();
    let stack = central::build(controller.with_setup_report(setup));
    let mut runner = stack.runner();
    let reports = Reports::default();
    let status = Cell::new(("STARTING HOST", palette::CYAN));
    let mut host = pin!(runner.run_with_handler(&reports));
    let mut client = pin!(connect::monitor(stack, &reports, &status, setup));
    let mut last = None;
    let mut completed = 0u32;
    poll_fn(|cx| {
        if retry() {
            reports.0.borrow_mut().disconnect = true;
        }
        if last.is_none() {
            Stage::Runner.mark();
        }
        Phase::Runner.record(completed);
        if let Poll::Ready(result) = host.as_mut().poll(cx) {
            return Poll::Ready(host_stopped(result));
        }
        if last.is_none() {
            Stage::Client.mark();
        }
        Phase::Client.record(completed);
        if let Poll::Ready(reason) = client.as_mut().poll(cx) {
            return Poll::Ready(reason);
        }
        if last.is_none() {
            Stage::Snapshot.mark();
        }
        Phase::Snapshot.record(completed);
        let current = Link::snapshot(
            &reports,
            status.get(),
            setup.get(),
            stack.connections().next().is_some(),
        );
        if last != Some(current) {
            publish(current);
            if last.is_none() {
                Stage::Published.mark();
            }
            last = Some(current);
        }
        completed = completed.wrapping_add(1);
        Phase::Waiting.record(completed);
        Poll::Pending
    })
    .await
}

#[cfg(target_os = "none")]
#[fm1_rticx::app(dispatchers = [SOFT0, SOFT1])]
mod app {
    use crate::{
        Link, clock, failure, run,
        scope::{self, Frame, PanelState, Tone},
        startup::{self, Stage},
    };
    use core::sync::atomic::Ordering;
    use fm1::{
        Board, Cpu0,
        display::{Display, SIZE, SpiClock, on_spi1_interrupt},
        enter_download_mode,
        panel::{Button, Controls, Leds, PlayLedState},
        time::cycles,
    };
    use fm1_audio::{Output, Refill, Stats};
    use fm1_bluetooth::hci::{Controller, PreparedController};
    use fm1_controls::{Gesture, TapHold};
    use fm1_graphics::{TextGrid, Waveform, palette};
    use fm1_rticx::time::{Clock, ExtU32, Timebase, Timer5};
    use static_cell::StaticCell;

    #[shared]
    struct Shared {
        link: Link,
        frame: Frame,
        panel_state: PanelState,
    }

    #[init]
    fn init() -> (Shared, TaskInits) {
        let mut board = Board::take().expect("CPU0 board");
        if board.panel.button().is_pressed() {
            enter_download_mode();
        }
        // The synchronous boot display and WL82 calibration need TIMER4
        // only. Finish both before starting the periodic audio deadline.
        let mut lcd = board.display.init_with_clock(SpiClock::Div1).expect("LCD");
        lcd.fill_rect(0, 0, SIZE, SIZE, 0).expect("LCD clear");
        static GRID: StaticCell<TextGrid> = StaticCell::new();
        let grid = GRID.init_with(TextGrid::new);
        grid.text(0, 0, b"RTICX / BLE TEST D  ", palette::CYAN);
        grid.text(0, 1, b"STARTING RADIO", palette::AMBER);
        grid.paint(&mut lcd).expect("boot status");
        let (port, link) = match Controller::prepare(board.bluetooth) {
            Ok(port) => (Some(port), Link::initial("STARTING HOST", palette::CYAN)),
            Err(err) => (None, Link::initial(failure(err), palette::RED)),
        };
        // Only the blocking path is available before RTICX enables SPI1.
        // Preserve a real calibration failure even if no task runs.
        let ready = port.is_some();
        let status = if ready {
            ("RADIO OK / WAIT DRAW", palette::GREEN)
        } else {
            link.status
        };
        scope::status(grid, status);
        grid.paint(&mut lcd).expect("radio status");
        let timers = Clock::start(board.timers.with_panel_scan_rate());
        let delay = timers.clock();
        (
            Shared {
                link,
                frame: Frame::default(),
                panel_state: PanelState::default(),
            },
            TaskInits {
                wireless: Wireless { port },
                panel: Panel {
                    timers,
                    controls: board.panel.into_controls().into(),
                    leds: Leds::default(),
                    meter: scope::PanelMeter::default(),
                    indicator: startup::Indicator::default(),
                    play: TapHold::new(2 * fm1::time::Timers::TICK_HZ),
                },
                draw: Draw {
                    lcd: lcd.into(),
                    delay,
                    grid,
                    ready,
                },
                audio: Audio {
                    output: Output::start(board.audio).expect("ALNK0"),
                    tone: Tone::default(),
                    stats: Stats::default(),
                    blocks: 0,
                },
            },
        )
    }

    #[post_init]
    fn start() {
        // Interrupts are live here. A higher-priority spawn can preempt
        // post_init before its next statement runs.
        Draw::spawn(()).expect("one display task");
    }

    // SOFT1 can preempt drawing on SOFT0. Share only the latest snapshot
    // with Draw so rendering never holds the lock across a DMA transfer.
    #[async_task(priority = 2, shared = [link])]
    struct Wireless {
        port: Option<PreparedController>,
    }
    impl RticAsyncTask for Wireless {
        type SpawnInput = ();
        async fn exec(&mut self, (): ()) {
            let Some(port) = self.port.take() else { return };
            Stage::Controller.mark();
            let reason = run(
                port.into_controller(),
                |snapshot| {
                    self.shared().link.lock(|link| *link = snapshot);
                },
                || crate::RETRY.swap(false, Ordering::Relaxed),
            )
            .await;
            self.shared()
                .link
                .lock(|link| *link = Link::initial(reason, palette::RED));
            Stage::Published.mark();
        }
    }

    #[task(binds = TIMER5, priority = 3, shared = [panel_state])]
    struct Panel {
        timers: Timer5,
        controls: Cpu0<Controls>,
        leds: Leds,
        meter: scope::PanelMeter,
        indicator: startup::Indicator,
        play: TapHold,
    }
    impl RticTask for Panel {
        fn exec(&mut self) {
            self.meter.observe(cycles());
            self.timers.on_interrupt();
            clock::advance();
            let Some(scan) = self.controls.scan(&self.leds) else {
                return;
            };
            let down = scan.is_down(Button::Play);
            match self
                .play
                .update_scan(Some(()), Button::Play, &scan, fm1::time::ticks())
            {
                Some(Gesture::Tap) => crate::RETRY.store(true, Ordering::Relaxed),
                Some(Gesture::Hold) => enter_download_mode(),
                None => {}
            }
            let fx = scan.is_down(Button::Fx);
            self.indicator.show(&mut self.leds, fm1::time::ticks());
            self.leds.set_play(if down {
                PlayLedState::Red
            } else {
                PlayLedState::Green
            });
            let state = self.meter.state(scan.master(), fx);
            self.shared().panel_state.lock(|v| *v = state);
        }
    }

    #[task(binds = ALNK0, priority = 4, shared = [panel_state, frame])]
    struct Audio {
        output: Output,
        tone: Tone,
        stats: Stats,
        blocks: u32,
    }
    impl RticTask for Audio {
        fn exec(&mut self) {
            let start = cycles();
            let state = self.shared().panel_state.lock(|s| *s);
            let refill = self
                .output
                .render(state.master, |block| self.tone.render(block, state.fx));
            let commit = cycles();
            // Decimate *display updates* only. Take the actual post-gain
            // samples that were submitted to the DAC, never a DMA borrow.
            let mut trace = None;
            if refill == Refill::Written {
                self.blocks = self.blocks.wrapping_add(1);
                if self.blocks % 16 == 1 {
                    trace = Some(scope::capture(self.output.block()));
                }
            }
            let late = self.stats.record_with_refill(start, commit, refill);
            if late || trace.is_some() {
                let stats = self.stats;
                let blocks = self.blocks;
                self.shared().frame.lock(|frame| {
                    if let Some(trace) = trace {
                        frame.trace = trace;
                    }
                    frame.stats = stats;
                    frame.blocks = blocks;
                });
            }
        }
    }

    #[task(binds = SPI1, priority = 1, init = generated)]
    struct SpiDone;
    impl RticTask for SpiDone {
        fn exec(&mut self) {
            on_spi1_interrupt();
        }
    }

    #[async_task(priority = 1, shared = [link, frame, panel_state])]
    struct Draw {
        lcd: Cpu0<Display>,
        delay: Clock,
        grid: &'static mut TextGrid,
        ready: bool,
    }
    impl RticAsyncTask for Draw {
        type SpawnInput = ();
        async fn exec(&mut self, (): ()) {
            Stage::Draw.mark();
            static SCOPE: StaticCell<Waveform<224, 64>> = StaticCell::new();
            let plot = SCOPE.init_with(|| Waveform::new(8, 112).expect("plot fits LCD"));
            if self.ready {
                // Make each handoff visible even if the next await never
                // returns. Let the first SPI1 and TIMER5 wakes complete
                // before starting the host.
                scope::status(self.grid, ("DRAW OK / TEXT DMA", palette::CYAN));
                self.grid.paint(&mut self.lcd).expect("draw status");
                Stage::Text.mark();
                scope::status(self.grid, ("TEXT / WAVEFORM DMA", palette::CYAN));
                self.grid
                    .paint_async(&mut self.lcd, &mut self.delay)
                    .await
                    .expect("test text");
                Stage::Plot.mark();
                let trace = self.shared().frame.lock(|f| f.trace);
                plot.paint_async(&mut self.lcd, &trace, &mut self.delay)
                    .await
                    .expect("test plot");
                scope::status(self.grid, ("DMA OK / WAIT TIMER", palette::CYAN));
                self.grid.paint(&mut self.lcd).expect("timer status");
                Stage::Timer.mark();
                Clock::delay(50.millis()).await;
                scope::status(self.grid, ("STARTING HOST", palette::AMBER));
                self.grid.paint(&mut self.lcd).expect("host status");
                Stage::Queued.mark();
                Wireless::spawn(()).expect("one BLE task");
                // Keep the same startup delay as test B for comparison.
                Clock::delay(10.millis()).await;
            }
            let mut stack = None;
            let mut refresh = 0u8;
            loop {
                let published = startup::published();
                if published {
                    Stage::Draw.mark();
                }
                let link = self.shared().link.lock(|s| *s);
                let frame = self.shared().frame.lock(|f| *f);
                let panel = self.shared().panel_state.lock(|p| *p);
                scope::draw(self.grid, link, &frame, panel, stack, startup::activity());
                if published {
                    Stage::Text.mark();
                }
                self.grid
                    .paint_async(&mut self.lcd, &mut self.delay)
                    .await
                    .expect("text");
                if published {
                    Stage::Plot.mark();
                }
                plot.paint_async(&mut self.lcd, &frame.trace, &mut self.delay)
                    .await
                    .expect("plot");
                // Show the first host snapshot before scanning either stack.
                // The boot LEDs go dark only after that frame is visible.
                if published || !self.ready {
                    Stage::Visible.mark();
                }
                if refresh == 0 {
                    stack = fm1::stack::watermarks();
                }
                refresh = (refresh + 1) % 20;
                Clock::delay(50.millis()).await;
            }
        }
    }
}

#[cfg(target_os = "none")]
static RETRY: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

#[cfg(target_os = "none")]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    fm1::enter_download_mode()
}

#[cfg(not(target_os = "none"))]
fn main() {}

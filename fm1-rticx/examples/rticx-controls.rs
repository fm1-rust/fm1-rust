//! Front-panel diagnostic. Button lamps latch until the next press. Hold both octave buttons for USB.
#![allow(missing_docs, reason = "RTICX generates task traits and initialisers.")]
#![cfg_attr(target_os = "none", no_std)]
#![cfg_attr(target_os = "none", no_main)]

/// Count both directions at the producer. A reversal can hide motion in
/// the signed total, and dropped sweeps do not always contain a turn.
#[cfg(any(target_os = "none", test))]
#[derive(Clone, Copy, Debug, Default)]
pub struct KnobCounts {
    clockwise: u16,
    counterclockwise: u16,
    dropped: u16,
}

#[cfg(any(target_os = "none", test))]
impl KnobCounts {
    fn record(&mut self, delta: i8, full: bool) {
        let distance = u16::from(delta.unsigned_abs());
        let count = if delta < 0 {
            &mut self.counterclockwise
        } else {
            &mut self.clockwise
        };
        *count = count.saturating_add(distance);
        if full {
            self.dropped = self.dropped.saturating_add(distance);
        }
    }
}

#[test]
fn count_motion_before_the_queue_and_only_mark_lost_detents() {
    let mut knob = KnobCounts::default();
    knob.record(3, false);
    knob.record(-3, true);
    knob.record(0, true);
    knob.record(2, true);
    assert_eq!(
        (knob.clockwise, knob.counterclockwise, knob.dropped),
        (5, 3, 5)
    );
    knob.dropped = u16::MAX;
    knob.record(i8::MIN, true);
    assert_eq!((knob.counterclockwise, knob.dropped), (131, u16::MAX));
}

#[cfg(target_os = "none")]
#[fm1_rticx::app(dispatchers = [SOFT0, SOFT1])]
mod app {
    use super::KnobCounts;
    use fm1_controls::{
        Button, Controls, Encoder, Event, Leds, MasterLevel, PianoKey, PlayLedState, QueuedScan,
        ScanQueue, ScanReceiver, ScanSender, Switch, TapHold, TrySendError,
    };
    use fm1_graphics::{TextGrid, palette};
    use fm1_rticx::bsp::Cpu0;
    use fm1_rticx::{
        bsp::{
            Board,
            display::{Display, SIZE, SpiClock},
            enter_download_mode,
            time::{Timers, cycles, ticks},
        },
        time::{Clock, ExtU32, Timebase, Timer5},
    };
    use static_cell::ConstStaticCell;

    const SCAN_CAPACITY: usize = 8;
    const LABELS: [&[u8]; 14] = [
        b"OCT-", b"OCT+", b"FX", b"SEL", b"ENV", b"LFO", b"EDIT", b"GLO", b"HOME", b"SAVE", b"ARP",
        b"SEQ", b"PLAY", b"REC",
    ];

    #[derive(Clone, Copy, Debug, Default)]
    pub struct View {
        leds: Leds,
        held: [bool; 14],
        presses: [u16; 14],
        positions: [i32; 7],
        master: Option<MasterLevel>,
        last_key: Option<PianoKey>,
        peak_dispatch_ticks: u32,
        dropped: u32,
    }
    impl View {
        fn update(&mut self, frame: &QueuedScan, dispatch_ticks: u32) {
            self.peak_dispatch_ticks = self.peak_dispatch_ticks.max(dispatch_ticks);
            let scan = &frame.scan;
            for event in scan.events() {
                match event {
                    Event::Pressed(Switch::Button(button)) => {
                        let i = button as usize;
                        self.held[i] = true;
                        self.presses[i] = self.presses[i].saturating_add(1);
                        if button == Button::Play {
                            self.leds.set_play(match self.leds.play() {
                                PlayLedState::Off => PlayLedState::Green,
                                PlayLedState::Green => PlayLedState::Red,
                                PlayLedState::Red => PlayLedState::Both,
                                PlayLedState::Both => PlayLedState::Off,
                            });
                        } else {
                            self.leds.toggle(button);
                        }
                    }
                    Event::Released(Switch::Button(button)) => self.held[button as usize] = false,
                    Event::Pressed(Switch::Piano(key)) => {
                        self.last_key = Some(key);
                        self.leds.set(key, true);
                    }
                    Event::Released(Switch::Piano(key)) => self.leds.set(key, false),
                    Event::Turned { encoder, detents } => {
                        let count = &mut self.positions[encoder as usize];
                        *count = count.saturating_add(i32::from(detents));
                    }
                    Event::MasterChanged(level) => self.master = level,
                }
            }
            if frame.missed_before != 0 {
                self.dropped = self.dropped.saturating_add(frame.missed_before);
                for button in Button::ALL {
                    self.held[button as usize] = scan.is_down(button);
                }
                for key in PianoKey::all() {
                    self.leds.set(key, scan.is_down(key));
                }
                self.master = scan.master();
            }
        }

        fn show_timing(&self, screen: &mut TextGrid, peak_irq_ticks: u32, knobs: [KnobCounts; 4]) {
            let us = |ticks: u32| ticks.div_ceil(Timers::CRYSTAL_HZ / 1_000_000);
            screen.text(0, 0, b"PANEL TIMING", palette::CYAN);
            for (row, label, value) in [
                (2, &b"IRQ US"[..], us(peak_irq_ticks)),
                (3, b"DISPATCH US", us(self.peak_dispatch_ticks)),
                (4, b"SCAN DROPS", self.dropped),
            ] {
                screen.text(0, row, label, palette::MUTED);
                screen.number(11, row, 9, value, palette::WHITE);
            }
            screen.text(0, 6, b"      CW   CCW  DROP", palette::MUTED);
            for ((row, label), knob) in [(7, b"K1"), (8, b"K2"), (9, b"K3"), (10, b"K4")]
                .into_iter()
                .zip(knobs)
            {
                screen.text(0, row, label, palette::WHITE);
                screen.number(3, row, 5, u32::from(knob.clockwise), palette::CYAN);
                screen.number(9, row, 5, u32::from(knob.counterclockwise), palette::CYAN);
                let ink = if knob.dropped == 0 {
                    palette::MUTED
                } else {
                    palette::AMBER
                };
                screen.number(15, row, 5, u32::from(knob.dropped), ink);
            }
            screen.text(0, 14, b"RELEASE HOME TO EXIT", palette::MUTED);
        }

        fn layout(screen: &mut TextGrid) {
            screen.text(0, 0, b"FM-1 CONTROL TEST", palette::WHITE);
            screen.text(0, 1, b"MASTER", palette::WHITE);
            screen.text(13, 1, b"/1023", palette::MUTED);
            for (row, label) in [(2, &b"SELECT"[..]), (3, b"PRESETS"), (4, b"ALGORITHM")] {
                screen.text(0, row, label, palette::WHITE);
            }
            for (row, label) in [(2, b"K1"), (3, b"K2"), (4, b"K3"), (5, b"K4")] {
                screen.text(14, row, label, palette::WHITE);
            }
            screen.text(0, 5, b"PLAY LED", palette::WHITE);
            screen.text(0, 6, b"HELD", palette::GREEN);
            screen.text(6, 6, b"SEEN", palette::CYAN);
            screen.text(12, 6, b"PRESSES", palette::MUTED);
            screen.text(0, 14, b"OCT-/+ 2S USB", palette::MUTED);
            screen.text(14, 14, b"KEY", palette::MUTED);
        }

        #[allow(
            clippy::arithmetic_side_effects,
            reason = "The fixed layout fits the 20 by 15 character screen."
        )]
        fn show(&self, screen: &mut TextGrid) {
            if let Some(value) = self.master.map(MasterLevel::raw) {
                screen.number(9, 1, 4, u32::from(value), palette::CYAN);
            } else {
                screen.text(9, 1, b" ERR", palette::AMBER);
            }
            for (i, enc) in Encoder::ALL.into_iter().enumerate() {
                let (x, y) = if i < 3 { (9, 2 + i) } else { (16, i - 1) };
                let count = self.positions[enc as usize];
                screen.signed_number(
                    x,
                    y,
                    4,
                    count,
                    if count < 0 {
                        palette::AMBER
                    } else {
                        palette::CYAN
                    },
                );
            }
            let (name, color) = match self.leds.play() {
                PlayLedState::Green => (&b"GREEN"[..], palette::GREEN),
                PlayLedState::Red => (&b"RED  "[..], palette::RED),
                PlayLedState::Both => (&b"BOTH "[..], palette::AMBER),
                PlayLedState::Off => (&b"OFF  "[..], palette::MUTED),
            };
            screen.text(9, 5, name, color);
            for (i, name) in LABELS.into_iter().enumerate() {
                let (x, y) = (10 * (i % 2), 7 + i / 2);
                let ink = if self.held[i] {
                    palette::GREEN
                } else if self.presses[i] != 0 {
                    palette::CYAN
                } else {
                    palette::MUTED
                };
                screen.text(x, y, name, ink);
                let button = Button::ALL[i];
                let lamp = if button == Button::Play {
                    self.leds.play() != PlayLedState::Off
                } else {
                    self.leds.is_on(button)
                };
                screen.text(x + 4, y, if lamp { b"*" } else { b" " }, palette::AMBER);
                screen.number(x + 6, y, 3, u32::from(self.presses[i]), ink);
            }
            if let Some(key) = self.last_key {
                screen.number(18, 14, 2, u32::from(key.index()) + 1, palette::CYAN);
            } else {
                screen.text(18, 14, b"--", palette::MUTED);
            }
        }
    }

    #[shared]
    struct Shared {
        view: View,
        leds: Leds,
        peak_irq_ticks: u32,
        knobs: [KnobCounts; 4],
    }

    #[init]
    fn init() -> (Shared, TaskInits) {
        static SCANS: ConstStaticCell<ScanQueue<SCAN_CAPACITY>> =
            ConstStaticCell::new(ScanQueue::new());
        let (sender, receiver) = SCANS.take().split();
        let board = Board::take().expect("CPU0 board");
        let display = board.display.init_with_clock(SpiClock::Div1).expect("LCD");
        let view = View::default();
        let timer = Clock::start(board.timers.with_panel_scan_rate());
        (
            Shared {
                view,
                leds: view.leds,
                peak_irq_ticks: 0,
                knobs: [KnobCounts::default(); 4],
            },
            TaskInits {
                panel: Panel {
                    timer,
                    controls: board.panel.into_controls().into(),
                    sender,
                    leds: view.leds,
                    refresh_leds: false,
                    peak_irq_ticks: 0,
                    octave_hold: TapHold::new(2 * Timers::TICK_HZ + 1),
                },
                input: Input { receiver },
                draw: Draw {
                    display: display.into(),
                },
            },
        )
    }

    #[post_init]
    fn start() {
        Input::spawn(()).expect("one input task");
        Draw::spawn(()).expect("one screen task");
    }

    #[task(binds = TIMER5, priority = 3, shared = [leds, peak_irq_ticks, knobs])]
    struct Panel {
        timer: Timer5,
        controls: Cpu0<Controls>,
        sender: ScanSender<'static, SCAN_CAPACITY>,
        leds: Leds,
        refresh_leds: bool,
        peak_irq_ticks: u32,
        octave_hold: TapHold,
    }
    impl RticTask for Panel {
        fn exec(&mut self) {
            let started = cycles();
            self.timer.on_interrupt();
            // Pick up feedback after the input task has had a chance to run.
            if self.refresh_leds {
                self.leds = self.shared().leds.lock(|leds| *leds);
                self.refresh_leds = false;
            }
            if let Some(scan) = self.controls.scan(&self.leds) {
                let captured_at = cycles();
                self.refresh_leds = true;
                // USB recovery also works if the input task is stalled.
                let octaves = scan.is_down(Button::OctaveDown) && scan.is_down(Button::OctaveUp);
                if self.octave_hold.update_level(octaves, ticks()) {
                    enter_download_mode();
                }
                // A full queue reports the lost sweeps on the next successful send.
                let deltas = scan.knob_deltas();
                let full = matches!(
                    self.sender.try_send(scan, captured_at),
                    Err(TrySendError::Full(_))
                );
                if deltas != [0; 4] {
                    self.shared().knobs.lock(|knobs| {
                        for (knob, delta) in knobs.iter_mut().zip(deltas) {
                            knob.record(delta, full);
                        }
                    });
                }
            }
            let elapsed = cycles().wrapping_sub(started);
            if elapsed > self.peak_irq_ticks {
                self.peak_irq_ticks = elapsed;
                self.shared().peak_irq_ticks.lock(|peak| *peak = elapsed);
            }
        }
    }

    #[async_task(priority = 2, shared = [leds, view])]
    struct Input {
        receiver: ScanReceiver<'static, SCAN_CAPACITY>,
    }
    impl RticAsyncTask for Input {
        type SpawnInput = ();
        async fn exec(&mut self, (): ()) {
            while let Ok(frame) = self.receiver.recv().await {
                let elapsed = cycles().wrapping_sub(frame.captured_at);
                let leds = self.shared().view.lock(|view| {
                    let previous = view.leds;
                    view.update(&frame, elapsed);
                    (view.leds != previous).then_some(view.leds)
                });
                if let Some(next) = leds {
                    self.shared().leds.lock(|leds| *leds = next);
                }
            }
        }
    }

    #[async_task(priority = 1, shared = [view, peak_irq_ticks, knobs])]
    struct Draw {
        display: Cpu0<Display>,
    }
    impl RticAsyncTask for Draw {
        type SpawnInput = ();
        async fn exec(&mut self, (): ()) {
            let mut screen = TextGrid::new();
            if self.display.fill_rect(0, 0, SIZE, SIZE, 0).is_err() {
                return;
            }
            View::layout(&mut screen);
            let mut timing = false;
            loop {
                let view = self.shared().view.lock(|view| *view);
                let home = view.held[Button::Home as usize];
                if timing != home {
                    for row in 0..TextGrid::ROWS {
                        screen.text(0, row, [b' '; TextGrid::COLUMNS], palette::MUTED);
                    }
                    if !home {
                        View::layout(&mut screen);
                    }
                    timing = home;
                }
                if home {
                    let peak = self.shared().peak_irq_ticks.lock(|peak| *peak);
                    let knobs = self.shared().knobs.lock(|counts| *counts);
                    view.show_timing(&mut screen, peak, knobs);
                } else {
                    view.show(&mut screen);
                }
                if screen.paint(&mut self.display).is_err() {
                    return;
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

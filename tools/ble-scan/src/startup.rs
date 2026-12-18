// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Report startup progress from the panel even if a software task stalls.

use core::sync::atomic::{AtomicU8, AtomicU32, Ordering};
use fm1::panel::{Button, Leds};
use fm1::time::Timers;

// Only Wireless writes this word. The low two bits identify the current
// operation, leaving the upper 30 for completed passes. A single relaxed
// load lets the panel report progress even if the display never runs.
static ACTIVITY: AtomicU32 = AtomicU32::new(0);

#[derive(Clone, Copy)]
#[repr(u32)]
pub(super) enum Phase {
    Waiting,
    Runner,
    Client,
    Snapshot,
}

impl Phase {
    pub fn record(self, completed: u32) {
        ACTIVITY.store((completed << 2) | self as u32, Ordering::Relaxed);
    }
}

pub(super) fn activity() -> (u32, &'static str) {
    let raw = ACTIVITY.load(Ordering::Relaxed);
    let label = ["WAIT", "RUN", "CLIENT", "SNAP"][(raw & 3) as usize];
    (raw >> 2, label)
}

// The panel only needs the checkpoint number. It never reads host or
// display state through this atomic, so no memory fence is required.
static STAGE: AtomicU8 = AtomicU8::new(Stage::Waiting as u8);

#[derive(Clone, Copy)]
#[repr(u8)]
pub(super) enum Stage {
    Waiting,
    Draw,
    Text,
    Plot,
    Timer,
    Queued,
    Controller,
    Build,
    Runner,
    Client,
    Snapshot,
    Published,
    Visible,
}

impl Stage {
    pub fn mark(self) {
        STAGE.store(self as u8, Ordering::Relaxed);
    }
}

// Each stage has one lamp. The normal PLAY indication is independent.
const LAMPS: [(Stage, Button); 12] = [
    (Stage::Waiting, Button::Home),
    (Stage::Draw, Button::Edit),
    (Stage::Text, Button::Seq),
    (Stage::Plot, Button::Arp),
    (Stage::Timer, Button::Glo),
    (Stage::Queued, Button::Save),
    (Stage::Controller, Button::Env),
    (Stage::Build, Button::Lfo),
    (Stage::Runner, Button::Fx),
    (Stage::Client, Button::Sel),
    (Stage::Snapshot, Button::OctaveDown),
    (Stage::Published, Button::OctaveUp),
];

pub(super) fn published() -> bool {
    STAGE.load(Ordering::Relaxed) == Stage::Published as u8
}

#[derive(Default)]
pub(super) struct Indicator {
    previous: Option<u8>,
    sampled: u32,
    completed: u32,
}

impl Indicator {
    pub fn show(&mut self, leds: &mut Leds, tick: u32) {
        let mut stage = STAGE.load(Ordering::Relaxed);
        // A second host poll may run before the frame carrying the
        // previous result. Show where it stopped if it never yields.
        if stage == Stage::Published as u8 {
            stage = host_stage(ACTIVITY.load(Ordering::Relaxed)) as u8;
        }
        self.update(leds, stage);
        if stage != Stage::Visible as u8 && tick.wrapping_sub(self.sampled) >= Timers::TICK_HZ / 4 {
            self.sampled = tick;
            self.sample(leds, activity().0);
        }
    }

    // A blinking REC lamp means the host is still returning from polls.
    // Stop blinking once the first live frame is visible.
    fn sample(&mut self, leds: &mut Leds, completed: u32) {
        if self.completed != completed {
            leds.toggle(Button::Rec);
        } else {
            leds.set(Button::Rec, false);
        }
        self.completed = completed;
    }

    fn update(&mut self, leds: &mut Leds, current: u8) {
        // Avoid rewriting the panel on every sweep after startup.
        if self.previous == Some(current) {
            return;
        }
        self.previous = Some(current);
        if current == Stage::Visible as u8 {
            leds.set(Button::Rec, false);
        }
        for (stage, lamp) in LAMPS {
            leds.set(lamp, current == stage as u8);
        }
    }
}

fn host_stage(raw: u32) -> Stage {
    [
        Stage::Published,
        Stage::Runner,
        Stage::Client,
        Stage::Snapshot,
    ][(raw & 3) as usize]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subsequent_poll_reports_its_stage_independently_of_the_count() {
        for completed in [1, 42, u32::MAX] {
            let base = completed << 2;
            assert_eq!(host_stage(base) as u8, Stage::Published as u8);
            assert_eq!(
                host_stage(base | Phase::Runner as u32) as u8,
                Stage::Runner as u8
            );
            assert_eq!(
                host_stage(base | Phase::Client as u32) as u8,
                Stage::Client as u8
            );
            assert_eq!(
                host_stage(base | Phase::Snapshot as u32) as u8,
                Stage::Snapshot as u8
            );
        }
    }

    #[test]
    fn progress_blinks_until_the_first_frame_and_stops_on_a_stalled_host() {
        let mut leds = Leds::default();
        let mut panel = Indicator::default();
        panel.update(&mut leds, Stage::Published as u8);
        panel.sample(&mut leds, 2);
        assert!(leds.is_on(Button::Rec));
        panel.sample(&mut leds, 2);
        assert!(!leds.is_on(Button::Rec));
        panel.sample(&mut leds, 3);
        assert!(leds.is_on(Button::Rec));
        panel.update(&mut leds, Stage::Visible as u8);
        assert!(!leds.is_on(Button::Rec));
    }

    #[test]
    fn each_checkpoint_has_one_distinct_light_and_leaves_play_alone() {
        let mut leds = Leds::default();
        let mut panel = Indicator::default();
        leds.set(Button::Play, true);
        for (i, (stage, button)) in LAMPS.into_iter().enumerate() {
            assert_eq!(stage as usize, i);
            assert!(LAMPS[..i].iter().all(|(_, other)| *other != button));
            panel.update(&mut leds, stage as u8);
            assert!(leds.is_on(button));
            assert!(leds.is_on(Button::Play));
            assert_eq!(
                LAMPS.iter().filter(|(_, lamp)| leds.is_on(*lamp)).count(),
                1
            );
        }
        panel.update(&mut leds, Stage::Visible as u8);
        assert!(LAMPS.iter().all(|(_, lamp)| !leds.is_on(*lamp)));
    }
}

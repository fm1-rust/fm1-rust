//! Test the labeled controls in the dark, without audio or a display.
//! LFO cycles through steady, blink, and pulse.
//! SEQ changes the master tempo. ARP changes its pulse subdivision.
//! SEL changes its pulse speed. FX blinks while EDIT is available.
//! ENV toggles a slow pulse. GLO toggles a pulse on each master beat.
//! EDIT blinks while held. PLAY pulses and changes color, and REC cycles through its
//! three indications. Hold HOME for two seconds to return to download mode.
#![cfg_attr(target_os = "none", no_std)]
#![cfg_attr(target_os = "none", no_main)]

#[path = "common/scan.rs"]
mod scan;

use fm1_controls::{
    Leds, PlayColor, Scan, TapHold,
    buttons::{
        Animation, Beat, ButtonGroup, ButtonLights, FunctionButtonId::*, FunctionButtons,
        LightTime, Rate, Recording,
    },
};

fm1::entry!(app);

fn app(board: fm1::Board) -> ! {
    let mut lights = ButtonLights::default();
    let mut home = TapHold::<()>::new(200);
    let mut demo = Demo::new();
    let mut clock = DemoClock::default();

    scan::run(board, |input: &Scan, tick| {
        let page = demo.update(input);
        if home.update_level(page[Home].is_down(), tick) {
            fm1::enter_download_mode();
        }
        let mut leds = Leds::default();
        lights.apply(page, &mut leds, clock.sample(tick, page[Seq].pressed()));
        leds
    })
}

// An application would take one position from its existing transport.
// This silent demo advances a single master with the board's 100 Hz tick.
#[derive(Default)]
struct DemoClock {
    last: u32,
    hundredths: u32,
    speed: Speed,
}

#[derive(Default)]
enum Speed {
    #[default]
    Bpm120,
    Bpm60,
    Stopped,
}

impl DemoClock {
    fn sample(&mut self, tick: u32, change: bool) -> LightTime {
        // A tick lasts 1/100 s, so 120 and 60 beats per minute advance
        // two and one hundredths of a beat per tick. Four beats cover
        // every division. Reduce before multiplying to bound the product.
        let elapsed = tick.wrapping_sub(self.last) % 400;
        self.last = tick;
        let delta = match self.speed {
            Speed::Bpm120 => elapsed.wrapping_mul(2),
            Speed::Bpm60 => elapsed,
            Speed::Stopped => 0,
        };
        self.hundredths = self.hundredths.wrapping_add(delta) % 400;

        // Apply the new speed at the current position. Restart at a
        // downbeat after a stop. Without a clock both labels stay lit.
        if change {
            self.speed = match self.speed {
                Speed::Bpm120 => Speed::Bpm60,
                Speed::Bpm60 => Speed::Stopped,
                Speed::Stopped => {
                    self.hundredths = 0;
                    Speed::Bpm120
                }
            };
        }
        if matches!(self.speed, Speed::Stopped) {
            return tick.into();
        }
        LightTime::synced(tick, (self.hundredths << 16) / 100)
    }
}

struct Demo {
    page: FunctionButtons,
    recording: Recording,
}

impl Demo {
    fn new() -> Self {
        let mut page = FunctionButtons::new();
        page.register(Home);
        page.register_toggle(Fx);
        page.register_toggle(Env).pulse(Rate::Slow);
        page.register_toggle(Glo).pulse_on(Beat::Quarter);
        page.register(Lfo);
        page.register(Sel).pulse(Rate::Slow);
        page.register(Play).pulse(Rate::Slow);
        page.register(Seq).pulse_on(Beat::Quarter);
        page.register(Arp).pulse_on(Beat::Half);
        page.register(Rec);

        Self {
            page,
            recording: Recording::Idle,
        }
    }

    fn update(&mut self, input: &Scan) -> &FunctionButtons {
        let page = &mut self.page;
        page.update(input);

        // Leave the action registered. Even a press during the dark
        // interval of the blink advances to the next indication.
        if page[Lfo].pressed() {
            let light = page.register(Lfo);
            match light {
                Animation::Steady | Animation::Dim => light.blink(Rate::Fast),
                Animation::Blink(_) => light.pulse(Rate::Slow),
                Animation::Pulse(_) | Animation::PulseOn(_) | Animation::Modulated => {
                    light.steady()
                }
            }
        }
        if page[Sel].pressed() {
            let light = page.register(Sel);
            let fast = *light == Animation::Pulse(Rate::Slow);
            light.pulse(if fast { Rate::Fast } else { Rate::Slow });
        }

        if page[Arp].pressed() {
            let light = page.register(Arp);
            let half = *light == Animation::PulseOn(Beat::Half);
            light.pulse_on(if half { Beat::Eighth } else { Beat::Half });
        }

        // The FX latch controls both the EDIT action and its label,
        // including during the dark part of the FX blink.
        if page[Fx].is_on() {
            page.register(Edit);
        } else {
            page.unregister(Edit);
        }
        if page[Edit].is_down() {
            page.register(Edit).blink(Rate::Fast);
        } else if page[Edit].released() {
            page.register(Edit).steady();
        }

        let (mut play, mut rec) = page.transport_mut();
        if play.pressed() {
            play.set_color(match play.color() {
                PlayColor::Green => PlayColor::Amber,
                PlayColor::Amber => PlayColor::Green,
            });
        }
        if rec.pressed() {
            self.recording = match self.recording {
                Recording::Idle => Recording::Armed,
                Recording::Armed => Recording::Recording,
                Recording::Recording => Recording::Idle,
            };
            rec.set_recording(self.recording);
        }
        page
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fm1_controls::{Button, PlayLedState, Switch};

    #[test]
    fn tempo_change_preserves_the_beat_and_restart_hits_the_downbeat() {
        let mut clock = DemoClock::default();
        assert_eq!(clock.sample(25, true), LightTime::synced(25, 32768));
        assert_eq!(clock.sample(75, false), LightTime::synced(75, 65536));
        assert_eq!(clock.sample(96, true), 96_u32.into());
        assert_eq!(clock.sample(400, true), LightTime::synced(400, 0));
        assert_eq!(clock.sample(450, false), LightTime::synced(450, 65536));

        clock.last = u32::MAX;
        assert_eq!(clock.sample(49, false), LightTime::synced(49, 131072));
    }

    #[test]
    fn lfo_changes_animation_even_during_the_dark_gap() {
        let key = [Switch::Button(Button::Lfo)];
        let mut demo = Demo::new();
        let mut lights = ButtonLights::default();
        let mut leds = Leds::default();
        let press = Scan::from_switches(&[], &key);
        let release = Scan::from_switches(&key, &[]);
        assert_eq!(demo.page[Lfo].animation(), Some(Animation::Steady));
        lights.apply(demo.update(&press), &mut leds, 60);
        assert!(!leds.is_on(Button::Lfo));
        demo.update(&release);
        assert_eq!(
            demo.update(&press)[Lfo].animation(),
            Some(Animation::Pulse(Rate::Slow))
        );
        demo.update(&release);
        assert_eq!(
            demo.update(&press)[Lfo].animation(),
            Some(Animation::Steady)
        );
    }

    #[test]
    fn fx_controls_both_edit_input_and_its_label() {
        let fx = Switch::Button(Button::Fx);
        let edit = Switch::Button(Button::Edit);
        let mut demo = Demo::new();
        let mut lights = ButtonLights::default();
        let mut leds = Leds::default();

        // Test a held modifier and a simultaneous press while entering
        // and leaving the page. No additional sweep may be needed.
        for (before, now, live) in [
            (&[][..], &[edit][..], false),
            (&[edit], &[fx, edit], true),
            (&[fx, edit], &[edit], true),
            (&[edit], &[fx, edit], false),
            (&[fx, edit], &[], false),
            (&[], &[fx, edit], true),
        ] {
            let scan = Scan::from_switches(before, now);
            let page = demo.update(&scan);
            lights.apply(page, &mut leds, 128);
            assert_eq!(page[Edit].is_down(), live);
            assert_eq!(leds.is_on(Button::Edit), live);
            assert!(leds.is_on(Button::Home));
            assert_eq!(leds.play(), PlayLedState::Red);
        }
    }
}

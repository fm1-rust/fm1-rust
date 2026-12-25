use super::*;
use crate::{PianoKey, Switch};
use FunctionButtonId::*;

#[test]
fn every_position_owns_exactly_one_action_and_lamp() {
    let mut lights = ButtonLights::default();
    let mut leds = Leds::default();
    let piano = PianoKey::WHITE[0];
    leds.set(piano, true);
    leds.set(Button::OctaveDown, true);
    leds.set_play(PlayLedState::Both);

    // Walk the physical buttons in BSP order, skipping the two octaves.
    // This also checks the complete mapping without using it as the oracle.
    assert_eq!(FunctionButtonId::ALL.len() + 2, Button::ALL.len());
    for (index, id) in FunctionButtonId::ALL.into_iter().enumerate() {
        let expected = Button::ALL[index + 2];
        assert_eq!(id as usize, index);
        assert_eq!(Button::from(id), expected);
        let key = [Switch::Button(expected)];
        let press = Scan::from_switches(&[], &key);
        let hold = Scan::from_switches(&key, &key);
        let release = Scan::from_switches(&key, &[]);

        let mut page = FunctionButtons::new();
        for registered in [false, true, false] {
            if registered {
                page.register(id);
            } else {
                page.unregister(id);
            }
            page.update(&press);
            lights.apply(&page, &mut leds, 0);
            assert_eq!(page[id].is_down(), registered);
            assert!(!page[id].released());
            for other in FunctionButtonId::ALL {
                let live = registered && id == other;
                assert_eq!(page[other].available(), live);
                assert_eq!(leds.is_on(Button::from(other)), live);
                assert_eq!(page[other].pressed(), live);
            }
            page.update(&hold);
            assert_eq!(page[id].is_down(), registered);
            assert!(!page[id].pressed());
            page.update(&release);
            assert_eq!(page[id].released(), registered);
            assert!(!page[id].is_down());
            assert!(leds.is_on(piano));
            assert!(leds.is_on(Button::OctaveDown));
            assert!(!leds.is_on(Button::OctaveUp));
            assert_eq!(
                leds.play(),
                if registered && id == Play {
                    PlayLedState::Red
                } else {
                    PlayLedState::Off
                }
            );
        }
    }
}

#[test]
fn only_registered_partners_form_a_chord() {
    let a = Switch::Button(Button::Fx);
    let b = Switch::Button(Button::Edit);
    let mut buttons = FunctionButtons::new();
    for prior in [&[][..], &[a], &[b]] {
        let scan = Scan::from_switches(prior, &[a, b]);
        buttons.update(&scan);
        for mask in 0_u8..4 {
            buttons.unregister(Fx);
            buttons.unregister(Edit);
            if mask & 1 != 0 {
                buttons.register(Fx);
            }
            if mask & 2 != 0 {
                buttons.register(Edit);
            }
            assert_eq!(buttons.chord_pressed(Fx, Edit), mask == 3);
            assert_eq!(buttons.chord_pressed(Edit, Fx), mask == 3);
            assert!(!buttons.chord_pressed(Fx, Fx));
        }
    }
    buttons.update(&Scan::from_switches(&[a, b], &[a, b]));
    assert!(!buttons.chord_pressed(Fx, Edit));
}

#[test]
fn registration_keeps_real_edges_and_preserves_explicit_animation() {
    let mut buttons = FunctionButtons::new();
    let edit = [Switch::Button(Button::Edit)];
    buttons.update(&Scan::from_switches(&edit, &edit));
    assert!(!buttons[Edit].is_down());
    buttons.register(Edit);
    assert!(buttons[Edit].is_down());
    assert!(!buttons[Edit].pressed());
    assert_eq!(buttons[Edit].animation(), Some(Animation::Steady));
    buttons.register(Edit).pulse(Rate::Fast);
    buttons.register(Edit);
    assert_eq!(
        buttons[Edit].animation(),
        Some(Animation::Pulse(Rate::Fast))
    );
    buttons.unregister(Edit);
    assert!(!buttons[Edit].is_down());
    assert_eq!(buttons[Edit].animation(), None);
    buttons.register(Edit);
    assert_eq!(buttons[Edit].animation(), Some(Animation::Steady));
    buttons.update(&Scan::from_switches(&edit, &[]));
    assert!(buttons[Edit].released());
}

#[test]
fn named_transport_controls_share_the_indexed_input_and_light() {
    let mut page = FunctionButtons::new();
    page.update(&Scan::from_switches(&[], &[Switch::Button(Button::Rec)]));
    let (mut play, mut rec) = page.transport_mut();
    play.set_color(PlayColor::Green);
    rec.set_recording(Recording::Armed);
    assert!(!play.available());
    assert!(!rec.pressed());
    page.register(Play).pulse(Rate::Slow);
    page.register(Rec);
    assert!(page.rec().pressed());
    assert!(!page.play().pressed());
    assert_eq!(page.play().color(), PlayColor::Green);
    assert_eq!(page[Play].animation(), Some(Animation::Pulse(Rate::Slow)));
    for (status, animation) in [
        (Recording::Armed, Animation::Blink(Rate::Slow)),
        (Recording::Recording, Animation::Blink(Rate::Fast)),
        (Recording::Idle, Animation::Steady),
    ] {
        page.rec_mut().set_recording(status);
        assert_eq!(page[Rec].animation(), Some(animation));
        assert!(page[Rec].pressed());
    }
}

#[test]
fn a_dark_blink_still_accepts_input_and_unbinding_clears_both_channels() {
    let mut buttons = FunctionButtons::new();
    let mut lights = ButtonLights::default();
    let mut leds = Leds::default();
    let press = Scan::from_switches(&[], &[Switch::Button(Button::Play)]);
    buttons.register(Play).blink(Rate::Fast);
    buttons.play_mut().set_color(PlayColor::Green);
    let mut dark = 0_u8;
    for tick in 0..128 {
        lights.apply(&buttons, &mut leds, tick);
        buttons.update(&press);
        assert!(buttons[Play].pressed());
        if leds.play() == PlayLedState::Off {
            dark = dark.saturating_add(1);
        } else {
            assert_eq!(leds.play(), PlayLedState::Green);
        }
    }
    assert_eq!(dark, 64);
    lights.apply(&buttons, &mut leds, u32::MAX);
    assert_eq!(leds.play(), PlayLedState::Off);
    lights.apply(&buttons, &mut leds, 0);
    assert_eq!(leds.play(), PlayLedState::Green);
    lights.apply(&FunctionButtons::new(), &mut leds, 0);
    assert_eq!(leds.play(), PlayLedState::Off);
}

#[test]
fn blink_halves_keep_their_duration_across_tick_wrap() {
    let mut page = FunctionButtons::new();
    page.register(Edit).blink(Rate::Fast);
    page.register(Env).blink(Rate::Slow);
    let mut lights = ButtonLights::default();
    let mut leds = Leds::default();
    for offset in 0..256_u32 {
        let tick = offset.wrapping_sub(128);
        lights.apply(&page, &mut leds, tick);
        assert_eq!(leds.is_on(Button::Edit), offset % 64 < 32);
        assert_eq!(leds.is_on(Button::Env), offset % 128 < 64);
    }
}

#[test]
fn dim_alternates_touch_phases_without_changing_binding_or_pulse_floor() {
    let mut page = FunctionButtons::new();
    page.register(Sel).dim();
    page.register(Play).pulse_on(Beat::Quarter);
    let mut lights = ButtonLights::with_floor(128).expect("full pulse floor");
    let mut leds = Leds::default();
    let mut pulses = [false; 24];
    let key = Switch::Button(Button::Sel);
    for (sweep, lit) in pulses.iter_mut().enumerate() {
        let down = if sweep == 1 { &[key][..] } else { &[] };
        page.update(&Scan::from_switches(&[], down));
        page.register(Sel).dim();
        lights.apply(&page, &mut leds, LightTime::synced(0, 32768));
        assert_eq!(page[Sel].pressed(), sweep == 1);
        assert!(leds.is_on(Button::Play));
        *lit = leds.is_on(Button::Sel);
        assert_eq!(*lit, sweep % 6 == 0);
    }

    // The dim clock can start in any touch phase. Even with both pressure
    // rows held, every twelve consecutive sweeps must contain a lit slot.
    for start in 0..4 {
        for window in pulses.windows(12) {
            assert!(
                window
                    .iter()
                    .enumerate()
                    .any(|(i, &lit)| lit && (start + i) % 4 >= 2)
            );
        }
    }
    page.register(Sel).steady();
    lights.apply(&page, &mut leds, 0);
    assert!(leds.is_on(Button::Sel));
    page.unregister(Sel);
    lights.apply(&page, &mut leds, 0);
    assert!(!leds.is_on(Button::Sel));
}

#[test]
fn both_lfos_reach_the_calibrated_minimum_and_full_duty() {
    let mut page = FunctionButtons::new();
    page.register(Sel).pulse(Rate::Slow);
    page.register(Glo).pulse(Rate::Fast);
    let mut lights = ButtonLights::default();
    let mut leds = Leds::default();

    // Freeze the 100 Hz clock at the extrema. A 128-sweep window includes
    // all 32 fractional PWM decisions, even at the dimmest level.
    for (tick, slow, fast) in [(0, 5, 5), (64, 67, 128), (128, 128, 5)] {
        let mut lit = [0_u8; 2];
        for _ in 0..128 {
            lights.apply(&page, &mut leds, tick);
            for (count, key) in lit.iter_mut().zip([Button::Sel, Button::Glo]) {
                *count = count.saturating_add(u8::from(leds.is_on(key)));
            }
        }
        assert_eq!(lit, [slow, fast]);
    }
}

#[test]
fn rebuilding_a_page_keeps_pwm_history_at_low_duty() {
    let mut lights = ButtonLights::default();
    let mut leds = Leds::default();
    let mut dark = [0_u8; 2];

    // Cover a slow cycle at the board cadence. Each 11-column sweep
    // advances 11/100 of a tick. Five units per four-sweep pulse pay
    // for a lit sweep (32 units) within ceil(32/5) = 7 pulses, so no
    // run of 28 consecutive sweeps may be entirely dark.
    for sweep in 0..2400_u32 {
        let mut page = FunctionButtons::new();
        page.register(Sel).pulse(Rate::Slow);
        page.register(Play).pulse(Rate::Slow);
        page.play_mut().set_color(PlayColor::Green);
        page.register(Glo).pulse(Rate::Fast);
        lights.apply(&page, &mut leds, sweep.wrapping_mul(11) / 100);
        assert_eq!(leds.is_on(Button::Sel), leds.play() == PlayLedState::Green);
        for (run, key) in dark.iter_mut().zip([Button::Sel, Button::Glo]) {
            *run = if leds.is_on(key) {
                0
            } else {
                run.saturating_add(1)
            };
            assert!(*run < 28);
        }
    }
}

#[test]
fn external_modulation_obeys_the_calibrated_floor_and_is_independent() {
    for floor in 0..5 {
        assert!(ButtonLights::with_floor(floor).is_none());
    }
    assert!(ButtonLights::with_floor(129).is_none());
    let mut page = FunctionButtons::new();
    page.register(Fx).modulate();
    page.register(Edit).modulate();
    let mut leds = Leds::default();
    for floor in [5, 8, 11, 31, 32, 33, 87, 128] {
        let mut lights = ButtonLights::with_floor(floor).expect("valid floor");
        let mut count = 0_u8;
        for _ in 0..128 {
            let mut calls = 0_u8;
            lights.apply_modulated(&page, &mut leds, 0, |id| {
                calls = calls.saturating_add(1);
                if id == Fx { 0 } else { u16::MAX }
            });
            assert_eq!(calls, 2);
            count = count.saturating_add(u8::from(leds.is_on(Button::Fx)));
            assert!(leds.is_on(Button::Edit));
        }
        assert_eq!(count, floor);
    }
}

#[test]
fn modulation_resamples_after_a_hidden_or_steady_sweep() {
    let mut page = FunctionButtons::new();
    page.register(Fx).modulate();
    let mut steady = FunctionButtons::new();
    steady.register(Fx);
    let mut leds = Leds::default();

    // Interrupt after only one of the four sweeps in a pulse. Neither
    // the dark tail nor the lit tail should survive a different binding.
    // At a floor of 16/128 each new pulse earns half a lit sweep, so
    // two interrupted minimum pulses should still light the second one.
    for other in [FunctionButtons::new(), steady] {
        for (before, after, lit) in [(0, 32767, true), (32767, 0, false), (0, 0, true)] {
            let mut lights = ButtonLights::with_floor(16).expect("valid floor");
            lights.apply_modulated(&page, &mut leds, 0, |_| before);
            assert_eq!(leds.is_on(Button::Fx), before != 0);
            lights.apply(&other, &mut leds, 0);
            assert_eq!(leds.is_on(Button::Fx), other[Fx].available());
            lights.apply_modulated(&page, &mut leds, 0, |_| after);
            assert_eq!(leds.is_on(Button::Fx), lit);
        }
    }
}

#[test]
fn note_boundaries_follow_the_master_across_wrap() {
    // Give the period explicitly in Q16 quarter notes. Test the
    // waveform independently of the four-sweep output latch.
    for (beat, period) in [
        (Beat::Whole, 262144_u32),
        (Beat::Half, 131072),
        (Beat::Quarter, 65536),
        (Beat::Eighth, 32768),
        (Beat::Sixteenth, 16384),
    ] {
        assert_eq!(beat.level(0), 32767);
        assert_eq!(beat.level(period / 2), 0);
        assert_eq!(beat.level(period), 32767);
        for position in [0, 1, 5354, 65536, u32::MAX] {
            assert_eq!(
                beat.level(position),
                beat.level(position.wrapping_add(period))
            );
        }
    }
}

#[test]
fn shared_transport_advances_once_and_leaves_other_envelopes_alone() {
    let mut buttons = FunctionButtons::new();
    for id in FunctionButtonId::ALL {
        buttons.register(id).pulse_on(Beat::Quarter);
    }
    buttons.register(Arp).pulse_on(Beat::Half);
    buttons.register(Sel).pulse(Rate::Slow);
    buttons.register(Fx).modulate();

    // One quarter has elapsed. SEQ and every other quarter pulse are at
    // peak while the half note is at its minimum. The board tick is
    // independent and remains at the minimum of the free-running pulse.
    let mut lights = ButtonLights::default();
    let mut leds = Leds::default();
    for (position, quarter, half) in [(65536, 128, 5), (32768, 5, 67), (0, 128, 128)] {
        let mut counts = [0_u8; 4];
        for tick in 0..128_u32 {
            let time = LightTime::synced(tick.wrapping_mul(256), position);
            lights.apply_modulated(&buttons, &mut leds, time, |id| {
                assert_eq!(id, Fx);
                32767
            });
            for (count, key) in counts.iter_mut().zip([Seq, Arp, Sel, Fx]) {
                *count = count.saturating_add(u8::from(leds.is_on(Button::from(key))));
            }
            for id in [Play, Edit, Lfo, Rec] {
                assert_eq!(leds.is_on(Button::from(id)), leds.is_on(Button::Seq));
            }
        }
        assert_eq!(counts, [quarter, half, 5, 128]);
    }
}

#[test]
fn stopped_and_hidden_lamps_resample_on_the_first_sweep_back() {
    let mut page = FunctionButtons::new();
    page.register(Seq).pulse_on(Beat::Quarter);
    let key = [Switch::Button(Button::Seq)];
    page.update(&Scan::from_switches(&[], &key));
    let mut leds = Leds::default();
    for stopped in [false, true] {
        let mut lights = ButtonLights::default();
        lights.apply(&page, &mut leds, LightTime::synced(0, 32768));
        assert!(!leds.is_on(Button::Seq));
        assert!(page[Seq].pressed());
        if stopped {
            lights.apply(&page, &mut leds, 1);
            assert!(leds.is_on(Button::Seq));
        } else {
            lights.apply(
                &FunctionButtons::new(),
                &mut leds,
                LightTime::synced(1, 40000),
            );
            assert!(!leds.is_on(Button::Seq));
        }
        lights.apply(&page, &mut leds, LightTime::synced(2, 0));
        assert!(leds.is_on(Button::Seq));
    }
}

#[test]
fn toggle_latches_each_press_even_in_the_dark_part_of_a_blink() {
    let mut buttons = FunctionButtons::new();
    let mut lights = ButtonLights::default();
    let mut leds = Leds::default();
    let down = &[Switch::Button(Button::Fx)][..];
    let up = &[][..];
    for (before, now, on) in [
        (up, up, false),
        (up, down, true),
        (down, down, true),
        (down, up, true),
        (up, down, false),
        (down, up, false),
    ] {
        buttons.register_toggle(Fx);
        buttons.update(&Scan::from_switches(before, now));
        assert_eq!(buttons[Fx].is_on(), on);
        assert_eq!(buttons[Fx].is_down(), now == down);
        assert_eq!(buttons[Fx].pressed(), before == up && now == down);
        assert_eq!(buttons[Fx].released(), before == down && now == up);

        // Tick 60 falls in the fast blink's dark interval. A disabled
        // effect must still have a lit label throughout that interval.
        lights.apply(&buttons, &mut leds, 60);
        assert_eq!(leds.is_on(Button::Fx), !on);
        lights.apply(&buttons, &mut leds, 64);
        assert!(leds.is_on(Button::Fx));
    }
}

#[test]
fn toggle_animation_survives_redeclaration_and_tracks_application_state() {
    let mut page = FunctionButtons::new();
    page.register_toggle(Env).pulse(Rate::Slow);
    assert_eq!(page[Env].animation(), Some(Animation::Steady));
    page.set_on(Env, true);
    page.register_toggle(Env);
    assert!(!page[Env].pressed());
    assert!(page[Env].is_on());
    assert_eq!(page[Env].animation(), Some(Animation::Pulse(Rate::Slow)));

    page.register_toggle(Env).pulse_on(Beat::Quarter);
    page.set_on(Env, false);
    assert_eq!(page[Env].animation(), Some(Animation::Steady));
    page.set_on(Env, true);
    assert_eq!(
        page[Env].animation(),
        Some(Animation::PulseOn(Beat::Quarter))
    );

    page.unregister(Env);
    page.set_on(Env, true);
    assert!(!page[Env].available());
    assert!(!page[Env].is_on());
    page.register_toggle(Env);
    assert!(!page[Env].is_on());
    page.set_on(Env, true);
    assert_eq!(page[Env].animation(), Some(Animation::Blink(Rate::Fast)));
    page.register(Env);
    page.set_on(Env, true);
    assert!(!page[Env].is_on());
    assert_eq!(page[Env].animation(), Some(Animation::Steady));
}

#[test]
fn a_held_switch_does_not_engage_a_new_toggle() {
    let mut page = FunctionButtons::new();
    let keys = [Switch::Button(Button::Edit), Switch::Button(Button::Play)];
    page.register_toggle(Play);
    page.update(&Scan::from_switches(&[], &keys));
    page.register_toggle(Edit);
    assert!(page.play().is_on());
    assert!(page.chord_pressed(Play, Edit));
    page.update(&Scan::from_switches(&keys, &keys));
    assert!(!page[Edit].is_on());
    assert!(page[Edit].is_down());
    assert!(!page.chord_pressed(Play, Edit));
}

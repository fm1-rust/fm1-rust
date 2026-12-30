use super::*;
use crate::{
    Leds, PlayColor, PlayLedState,
    buttons::{Animation, ButtonLights, FunctionButtonId as Id},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum View {
    Instrument,
    Visual,
    Tuning,
    Fx,
    Slicer,
}
use View::*;

#[test]
fn the_visualizer_preserves_performance_controls_until_explicitly_captured() {
    let mut router = Router::new();
    let playing = Layout::new(Instrument);
    let mut watching = playing;
    watching.capture_all(Visual, [Id::Edit, Id::Fx, Id::Home]);
    let mut editing = watching;
    editing.capture_all(Tuning, Encoder::KNOBS);
    editing.capture(Tuning, Encoder::Algorithm);
    let note = PianoKey::WHITE[8];
    let keys = [note.into(), Button::Sel.into()];
    let press = Scan::from_switches(&[], &keys);
    let held = Scan::from_switches(&keys, &keys);
    let up = Scan::from_switches(&keys, &[]);
    assert!(
        router
            .route(&playing, &press)
            .layer(Instrument)
            .chord_pressed(note, Button::Sel)
    );

    for (layout, edit) in [
        (&watching, false),
        (&editing, true),
        (&watching, false),
        (&playing, false),
    ] {
        let sweep = router.route(layout, &held);
        let player = sweep.layer(Instrument);
        assert!(player.is_down(note) && player.is_down(Button::Sel));
        assert!(!player.pressed(note) && !player.cancelled(note));
        for key in PianoKey::all() {
            assert_eq!(layout.owner(key), Some(Instrument));
        }
        for encoder in Encoder::ALL {
            let borrowed = edit && !matches!(encoder, Encoder::Select | Encoder::Presets);
            for delta in [i8::MIN, -1, 0, 1, i8::MAX] {
                // Scan::from_switches has idle encoders. Exercise the
                // production turn filter with signed hardware values.
                assert_eq!(
                    player.filter(encoder, delta),
                    if borrowed { 0 } else { delta }
                );
                assert_eq!(
                    sweep.layer(Tuning).filter(encoder, delta),
                    if borrowed { delta } else { 0 }
                );
            }
        }
        let reading = Some(MasterLevel::MAX);
        assert_eq!(player.filter(Control::Master, reading), reading);
        assert_eq!(sweep.layer(Tuning).filter(Control::Master, reading), None);
    }
    assert!(router.route(&playing, &up).layer(Instrument).released(note));
}

#[test]
fn fx_reserves_both_colors_and_slicer_borrows_only_the_visible_prefix() {
    let mut layout = Layout::new(Instrument);
    layout.capture_all(Fx, PianoKey::all());
    layout.capture_all(Slicer, PianoKey::WHITE.into_iter().take(4));
    for (index, key) in PianoKey::WHITE.into_iter().enumerate() {
        assert_eq!(layout.owner(key), Some(if index < 4 { Slicer } else { Fx }));
    }
    for key in PianoKey::BLACK {
        assert_eq!(layout.owner(key), Some(Fx));
    }
    assert_eq!(layout.owner(Button::Play), Some(Instrument));

    let mut router = Router::new();
    let note = PianoKey::WHITE[2];
    let keys = [note.into(), Button::Play.into()];
    let press = Scan::from_switches(&[], &keys);
    let sweep = router.route(&layout, &press);
    assert!(sweep.layer(Slicer).pressed(note));
    assert!(sweep.layer(Instrument).pressed(Button::Play));
    assert!(!sweep.layer(Instrument).chord_pressed(note, Button::Play));
    assert!(!sweep.layer(Slicer).chord_pressed(note, Button::Play));
    let held = Scan::from_switches(&keys, &keys);
    let mix = Layout::new(Instrument);
    let sweep = router.route(&mix, &held);
    assert!(sweep.layer(Slicer).cancelled(note));
    assert!(!sweep.layer(Instrument).is_down(note));
    assert!(sweep.layer(Instrument).is_down(Button::Play));
    let up = Scan::from_switches(&keys, &[]);
    assert!(!router.route(&mix, &up).layer(Instrument).released(note));
    assert!(router.route(&mix, &press).layer(Instrument).pressed(note));
}

#[test]
fn every_control_can_be_borrowed_or_blocked_independently() {
    let controls = || {
        Button::ALL
            .into_iter()
            .map(Control::from)
            .chain(PianoKey::all().map(Control::from))
            .chain(Encoder::ALL.map(Control::from))
            .chain([Control::Master])
    };
    for chosen in controls() {
        let mut layout = Layout::new(Instrument);
        layout.capture(Visual, chosen);
        for other in controls() {
            assert_eq!(
                layout.owner(other),
                Some(if chosen == other { Visual } else { Instrument })
            );
        }
        layout.block(chosen);
        for other in controls() {
            assert_eq!(layout.owner(other), (chosen != other).then_some(Instrument));
        }
    }
}

#[test]
fn only_the_winning_page_toggles_and_supplies_the_lamp() {
    let mut base = FunctionButtons::new();
    let mut overlay = FunctionButtons::new();
    for page in [&mut base, &mut overlay] {
        page.register_toggle(Id::Sel);
        page.register(Id::Play);
    }
    base.register(Id::Rec);
    overlay.play_mut().set_color(PlayColor::Green);
    overlay.register_toggle(Id::Sel).dim();
    let mut router = Router::new();
    let mut layout = Layout::new(Instrument);
    layout.capture_all(Fx, [Id::Sel, Id::Play, Id::Rec]);
    let scan = Scan::from_switches(&[], &[Button::Sel.into(), Button::Rec.into()]);
    let input = router.route(&layout, &scan);
    input.layer(Instrument).update_buttons(&mut base);
    input.layer(Fx).update_buttons(&mut overlay);
    assert!(overlay[Id::Sel].is_on());
    assert!(!base[Id::Sel].is_on() && !base[Id::Rec].pressed());
    let page = |owner| if owner == Fx { &overlay } else { &base };
    let feedback = layout.feedback(page);
    assert_eq!(feedback[Id::Sel].animation(), Some(Animation::Dim));
    assert!(!feedback[Id::Sel].pressed());
    let mut lights = ButtonLights::default();
    let mut lamps = Leds::default();
    lights.apply(&feedback, &mut lamps, 0);
    assert!(!lamps.is_on(Button::Rec));
    assert_eq!(lamps.play(), PlayLedState::Green);
    layout.block(Id::Play);
    lights.apply(&layout.feedback(page), &mut lamps, 1);
    assert_eq!(lamps.play(), PlayLedState::Off);
    let restored = Layout::new(Instrument).feedback(page);
    lights.apply(&restored, &mut lamps, 2);
    assert_eq!(lamps.play(), PlayLedState::Red);
    assert_eq!(restored[Id::Sel].animation(), Some(Animation::Steady));
    assert!(lamps.is_on(Button::Rec));
    assert_eq!(overlay[Id::Sel].animation(), Some(Animation::Dim));
}

#[test]
fn lost_sweeps_cancel_taps_even_when_the_next_frame_reports_a_release() {
    let mut router = Router::new();
    let layout = Layout::new(Instrument);
    let mut tap = TapHold::new(10);
    let keys = [Button::Sel.into()];
    let mut step = |before: &[Switch], after: &[Switch], missed_before, now| {
        let frame = QueuedScan {
            scan: Scan::from_switches(before, after),
            missed_before,
            captured_at: now,
        };
        let sweep = router.route_queued(&layout, &frame);
        let player = sweep.layer(Instrument);
        (
            player.cancelled(Button::Sel),
            player.gesture(&mut tap, Some(()), Button::Sel, now),
        )
    };
    assert_eq!(step(&[], &keys, 0, 0), (false, None));
    assert_eq!(step(&keys, &[], 1, 1), (true, None));
    assert_eq!(step(&[], &keys, 0, 2), (false, None));
    assert_eq!(step(&[], &keys, 3, 20), (true, None));
    assert_eq!(step(&keys, &[], 0, 21), (false, Some(Gesture::Tap)));
}

#[test]
fn a_press_never_migrates_even_when_the_same_page_returns_before_release() {
    // Enumerate every owner at press, hold and release, including
    // deliberate blocking. Only a continuous owner earns a release.
    let layouts = [Some(Instrument), Some(Fx), None].map(|owner| {
        let mut layout = Layout::new(Instrument);
        match owner {
            Some(view) => layout.capture(view, Button::OctaveDown),
            None => layout.block(Button::OctaveDown),
        }
        (owner, layout)
    });
    let key = Button::OctaveDown;
    let keys = [key.into()];
    let press = Scan::from_switches(&[], &keys);
    let hold = Scan::from_switches(&keys, &keys);
    let up = Scan::from_switches(&keys, &[]);
    for (first, start) in &layouts {
        for (second, middle) in &layouts {
            for (third, end) in &layouts {
                let mut router = Router::new();
                let sweep = router.route(start, &press);
                for view in [Instrument, Fx] {
                    assert_eq!(sweep.layer(view).pressed(key), *first == Some(view));
                }
                let sweep = router.route(middle, &hold);
                for view in [Instrument, Fx] {
                    let input = sweep.layer(view);
                    let accepted = *first == Some(view);
                    assert_eq!(input.is_down(key), accepted && first == second);
                    assert_eq!(input.cancelled(key), accepted && first != second);
                    assert!(!input.pressed(key) && !input.released(key));
                }
                let sweep = router.route(end, &up);
                for view in [Instrument, Fx] {
                    let input = sweep.layer(view);
                    let continuing = *first == Some(view) && first == second;
                    assert_eq!(input.released(key), continuing && first == third);
                    assert_eq!(input.cancelled(key), continuing && first != third);
                    assert!(!input.is_down(key));
                }
            }
        }
    }
}

#[test]
fn returning_to_a_hidden_handler_never_completes_its_old_tap() {
    let mut router = Router::new();
    let base = Layout::new(Instrument);
    let mut overlay = base;
    overlay.capture(Visual, Id::Sel);
    let mut tap = TapHold::new(50);
    let keys = [Button::Sel.into()];
    let press = Scan::from_switches(&[], &keys);
    let held = Scan::from_switches(&keys, &keys);
    let up = Scan::from_switches(&keys, &[]);
    let first = router.route(&base, &press);
    assert_eq!(
        first
            .layer(Instrument)
            .gesture(&mut tap, Some(()), Button::Sel, 1),
        None
    );
    let over = router.route(&overlay, &held);
    assert!(over.layer(Instrument).cancelled(Button::Sel));
    // The parent does not poll the gesture while covered.
    let back = router.route(&base, &up);
    assert_eq!(
        back.layer(Instrument)
            .gesture(&mut tap, Some(()), Button::Sel, 4),
        None
    );
}

#[test]
fn a_held_key_at_startup_does_not_retrigger_or_release() {
    let mut router = Router::new();
    let base = Layout::new(Instrument);
    let note = PianoKey::BLACK[3];
    let keys = [note.into()];
    for after in [&keys[..], &[]] {
        let scan = Scan::from_switches(&keys, after);
        let sweep = router.route(&base, &scan);
        let input = sweep.layer(Instrument);
        assert!(!input.pressed(note) && !input.is_down(note));
        assert!(!input.released(note) && !input.cancelled(note));
    }
}

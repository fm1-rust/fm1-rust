//! Hold a candidate PWM floor or test the three-second button fade above it.

use fm1_controls::{
    Button, Column, Controls, LedPwm, Leds, PlayLedState, Scan, TapHold,
    buttons::{ButtonGroup, ButtonLights, FunctionButtonId, FunctionButtons},
};

// Use the same 2728 sweeps as button-lights. At 100 us per column and
// eleven columns per sweep, the two equal halves last 3.0008 s together.
const HALF: u32 = (3 * Controls::SCAN_HZ).div_ceil(2 * Column::COUNT as u32);
const PERIOD: u32 = 2 * HALF;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct View {
    pub(super) floor: u8,
    pub(super) fade: bool,
}

impl View {
    // Start at the minimum used by the ordinary function buttons.
    pub(super) const INITIAL: Self = Self {
        floor: ButtonLights::DEFAULT_FLOOR,
        fade: true,
    };

    fn level(self, phase: u32) -> u16 {
        let level = if self.fade {
            // Map a turn into Q16 phase. Scale the unipolar Q15 sine to
            // the remaining distance to full duty, retaining a smooth
            // turn at the floor instead of clipping the bottom of the fade.
            let angle = ((phase << 16).wrapping_add(HALF)) / PERIOD;
            LedPwm::sine(u16::try_from(angle).expect("less than one turn"))
        } else {
            0
        };
        LedPwm::scale_from_floor(self.floor, level)
    }
}

#[derive(Default)]
struct Repeat {
    direction: i8,
    last: u32,
    delay: u32,
}

impl Repeat {
    fn step(&mut self, down: bool, up: bool, now: u32) -> i8 {
        // Simultaneous directions cancel. One tap gives one unit, then
        // allow 450 ms to release before repeating every 80 ms at 100 Hz.
        let direction = i8::from(up).saturating_sub(i8::from(down));
        if direction != self.direction {
            self.direction = direction;
            self.last = now;
            self.delay = 45;
        } else if direction != 0 && now.wrapping_sub(self.last) >= self.delay {
            self.last = now;
            self.delay = 8;
        } else {
            return 0;
        }
        direction
    }
}

pub(super) struct Calibration {
    pub(super) view: View,
    buttons: FunctionButtons,
    controls: Leds,
    all: Leds,
    repeat: Repeat,
    home: TapHold,
    phase: u32,
    pwm: LedPwm,
}

impl Calibration {
    pub(super) fn new() -> Self {
        // Keep all four usable actions legible even at zero. Only the
        // other ten labeled lamps are optical samples. None accepts input.
        let mut buttons = FunctionButtons::new();
        buttons.register(FunctionButtonId::Sel);
        buttons.register(FunctionButtonId::Home);
        // OCT is a separate pair on the left. Both keys adjust the
        // diagnostic throughout its lifetime, including at zero duty.
        let mut controls = Leds::default();
        controls.set(Button::OctaveDown, true);
        controls.set(Button::OctaveUp, true);
        ButtonLights::default().apply(&buttons, &mut controls, 0);
        let mut all = controls;
        for id in FunctionButtonId::ALL {
            if !buttons[id].available() {
                all.set(Button::from(id), true);
            }
        }
        all.set_play(PlayLedState::Green);
        Self {
            view: View::INITIAL,
            buttons,
            controls,
            all,
            repeat: Repeat::default(),
            home: TapHold::new(200),
            phase: 0,
            pwm: LedPwm::new(),
        }
    }

    pub(super) fn update(&mut self, scan: &Scan, tick: u32) -> bool {
        let down = scan.is_down(Button::OctaveDown);
        let up = scan.is_down(Button::OctaveUp);
        self.buttons.update(scan);
        let toggle = self.buttons[FunctionButtonId::Sel].pressed();
        let home = self.buttons[FunctionButtonId::Home].is_down();
        self.adjust(down, up, toggle, tick);
        self.home.update_level(home, tick)
    }

    fn adjust(&mut self, down: bool, up: bool, toggle: bool, tick: u32) {
        let step = self.repeat.step(down, up, tick);
        let floor = self.view.floor.saturating_add_signed(step).min(128);
        if toggle || floor != self.view.floor {
            self.view = View {
                floor,
                fade: self.view.fade ^ toggle,
            };
            // Audition the new minimum immediately. Keep the PWM remainder
            // so rapid adjustments cannot repeatedly truncate a short pulse.
            self.phase = 0;
        }
    }

    pub(super) fn next_sweep(&mut self) -> Leds {
        let lit = self.pwm.sample(self.view.level(self.phase));
        self.phase = self.phase.wrapping_add(1);
        if self.phase == PERIOD {
            self.phase = 0;
        }
        if lit { self.all } else { self.controls }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fm1_controls::PianoKey;

    #[test]
    fn every_displayed_floor_is_exact_over_128_sweeps() {
        let mut cal = Calibration::new();
        assert!(cal.view.fade);
        assert_eq!(cal.view.floor, 5);
        assert!(!cal.update(&Scan::default(), 0));
        cal.adjust(false, false, true, 1);
        assert!(!cal.view.fade);
        for floor in 0..=128 {
            cal.view.floor = floor;
            let mut lit = 0_u8;
            for _ in 0..128 {
                let frame = cal.next_sweep();
                let sample = frame.is_on(Button::Fx);
                lit = lit.saturating_add(u8::from(sample));
                for button in Button::ALL {
                    match button {
                        Button::OctaveDown | Button::OctaveUp | Button::Sel | Button::Home => {
                            assert!(frame.is_on(button));
                        }
                        Button::Play => assert_eq!(frame.play() == PlayLedState::Green, sample),
                        other => assert_eq!(frame.is_on(other), sample),
                    }
                }
                assert!(!PianoKey::all().any(|key| frame.is_on(key)));
            }
            assert_eq!(lit, floor);
        }
    }

    #[test]
    fn fade_never_crosses_the_selected_floor() {
        for floor in 0..=128 {
            let view = View { floor, fade: true };
            let minimum = (u16::from(floor) << 8).min(32767);
            assert_eq!(view.level(0), minimum);
            assert_eq!(view.level(HALF), 32767);
            for phase in 0..PERIOD {
                assert!((minimum..=32767).contains(&view.level(phase)));
            }
        }
    }

    #[test]
    fn single_steps_repeat_after_a_delay_and_stop_at_both_ends() {
        let mut cal = Calibration::new();
        cal.view.floor = 32;
        let start = u32::MAX - 5;
        cal.adjust(true, false, false, start);
        assert_eq!(cal.view.floor, 31);
        for elapsed in 1..45 {
            cal.adjust(true, false, false, start.wrapping_add(elapsed));
            assert_eq!(cal.view.floor, 31);
        }
        cal.adjust(true, false, false, start.wrapping_add(45));
        assert_eq!(cal.view.floor, 30);
        cal.adjust(true, false, false, start.wrapping_add(53));
        assert_eq!(cal.view.floor, 29);
        for tick in 48..500 {
            cal.adjust(true, false, false, tick);
        }
        assert_eq!(cal.view.floor, 0);
        for tick in 500..2000 {
            cal.adjust(false, true, false, tick);
        }
        assert_eq!(cal.view.floor, 128);
        cal.adjust(true, true, false, 2000);
        cal.adjust(false, false, false, 2001);
        assert_eq!(cal.view.floor, 128);
    }

    #[test]
    fn preview_restarts_at_the_selected_floor_and_preserves_it_on_exit() {
        let mut cal = Calibration::new();
        cal.adjust(false, true, false, 1);
        assert_eq!(
            cal.view,
            View {
                floor: 6,
                fade: true
            }
        );
        for _ in 0..HALF {
            cal.next_sweep();
        }
        assert_eq!(cal.phase, HALF);
        cal.adjust(false, false, false, 151);
        cal.adjust(false, true, false, 152);
        assert_eq!(cal.phase, 0);
        assert_eq!(cal.view.level(cal.phase), 7 << 8);
        cal.adjust(false, false, true, 153);
        assert_eq!(
            cal.view,
            View {
                floor: 7,
                fade: false
            }
        );
    }
}

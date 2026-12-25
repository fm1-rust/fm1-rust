//! Fade all 14 FM-1 button lamps together. PLAY alternates green and warm
//! each cycle. This optical test ignores input, leaves piano lamps dark,
//! and starts neither audio nor storage. Hold REC at power-on to reflash.
//!
//! A raised cosine sets the requested brightness. PWM selects
//! whole lit sweeps, so no column gets a different duty cycle from its peers.
#![cfg_attr(target_os = "none", no_std)]
#![cfg_attr(target_os = "none", no_main)]

#[path = "common/scan.rs"]
mod scan;
use fm1_controls::{Button, Column, Controls, LedPwm, Leds, PlayLedState};

// The 10 kHz timer advances one of 11 columns. Round a 1.5 s half-cycle
// up to 1,364 whole sweeps. The two equal halves take 3.0008 s in total.
const HALF: u32 = (3 * Controls::SCAN_HZ).div_ceil(2 * Column::COUNT as u32);
const PERIOD: u32 = 2 * HALF;

/// Map one cycle of sweep indices to brightness in 0..=32767.
fn level(phase: u32) -> u16 {
    // One turn has 65536 steps. Round to the nearest phase so the
    // two half-cycles follow the same path in reverse.
    let step = ((phase << 16).wrapping_add(HALF)) / PERIOD;
    LedPwm::sine(u16::try_from(step).expect("less than one turn"))
}

struct Fade {
    phase: u32,
    pwm: LedPwm,
    lit: Leds,
}

impl Fade {
    fn new() -> Self {
        // A lamp diagnostic has no button actions. Exercise the physical
        // LEDs directly, with one PLAY channel selected at a time.
        let mut lit = Leds::default();
        for button in Button::ALL {
            lit.set(button, true);
        }
        lit.set_play(PlayLedState::Green);
        Self {
            phase: 0,
            pwm: LedPwm::new(),
            lit,
        }
    }

    // Share the initial and subsequent sweep code. Inlining both copies
    // cost 220 bytes with pi32v2 Rust 1.100.1-3 and firmware LTO.
    #[cfg_attr(target_os = "none", inline(never))]
    fn next_sweep(&mut self) -> Leds {
        let frame = if self.pwm.sample(level(self.phase)) {
            self.lit
        } else {
            Leds::default()
        };
        self.phase = self.phase.wrapping_add(1);
        if self.phase == PERIOD {
            self.phase = 0;
            self.lit
                .set_play(if self.lit.play() == PlayLedState::Green {
                    PlayLedState::Red
                } else {
                    PlayLedState::Green
                });
        }
        frame
    }
}

fm1::entry!(app);

fn app(board: fm1::Board) -> ! {
    let mut fade = Fade::new();
    scan::run(board, |_, _| fade.next_sweep())
}

#[cfg(test)]
mod tests {
    use super::*;
    use fm1_controls::PianoKey;

    #[test]
    fn one_fade_takes_three_seconds_to_within_one_sweep() {
        let columns = u32::from(Column::COUNT);
        let elapsed = PERIOD.checked_mul(columns).expect("column count");
        assert!(elapsed.abs_diff(3 * Controls::SCAN_HZ) < columns);
        assert_eq!(level(0), 0);
        assert_eq!(level(HALF), 32767);
        for phase in 0..PERIOD {
            let angle = core::f64::consts::TAU * f64::from(phase) / f64::from(PERIOD);
            let ideal = 16383.5 * (1.0 - angle.cos());
            assert!((f64::from(level(phase)) - ideal).abs() < 22.0);
        }
    }

    #[test]
    fn both_colors_drive_every_label_together_and_leave_keys_dark() {
        let mut fade = Fade::new();
        for color in [PlayLedState::Green, PlayLedState::Red, PlayLedState::Green] {
            let mut on = 0_u32;
            for phase in 0..PERIOD {
                let frame = fade.next_sweep();
                let lit = frame.play() != PlayLedState::Off;
                if lit {
                    assert_eq!(frame.play(), color);
                    on = on.saturating_add(1);
                }
                if phase == 0 || phase == HALF {
                    assert_eq!(lit, phase == HALF);
                }
                for button in Button::ALL {
                    if button != Button::Play {
                        assert_eq!(frame.is_on(button), lit);
                    }
                }
                for key in PianoKey::WHITE.into_iter().chain(PianoKey::BLACK) {
                    assert!(!frame.is_on(key));
                }
            }
            assert!(on.abs_diff(HALF) <= 1);
        }
    }
}

//! The twelve FM-1 function buttons (manual sections 3.2 and 3.3).
//!
//! Register interest in the buttons available on a page. Each
//! [`FunctionButton`] combines its latest debounced input with its lamp
//! request. Registration enables both. Only unregistration removes both.
//!
//! ```
//! use fm1_controls::{Leds, Scan, buttons::*};
//! use FunctionButtonId::{Edit, Fx, Home};
//!
//! let mut buttons = FunctionButtons::new();
//! buttons.register(Home);
//! buttons.register(Fx).pulse(Rate::Slow);
//! buttons.update(&Scan::default());
//! if buttons[Fx].pressed() {
//!     buttons.register(Edit);
//! }
//! assert!(buttons[Home].available());
//! assert!(!buttons[Edit].available());
//! let mut lights = ButtonLights::default();
//! lights.apply(&buttons, &mut Leds::default(), 0);
//! ```
//!
//! Keep the scanner's [`ButtonLights`] when a different page takes over.
//! No handler, allocation, or audio clock is required.
//!
//! Octave buttons cannot index this group. A function button's identity
//! cannot be used as a raw switch or its sampled input overwritten.
//!
//! ```compile_fail
//! use fm1_controls::{Button, buttons::*};
//! FunctionButtons::new().register(Button::OctaveUp);
//! ```
//! ```compile_fail
//! use fm1_controls::{Scan, buttons::FunctionButtonId};
//! Scan::default().pressed(FunctionButtonId::Fx);
//! ```
//! ```compile_fail
//! use fm1_controls::buttons::{FunctionButtonId::*, *};
//! let mut buttons = FunctionButtons::new();
//! buttons[Edit] = buttons[Fx];
//! ```
//! ```compile_fail
//! use fm1_controls::buttons::*;
//! *FunctionButtons::new().register(FunctionButtonId::Edit) = Animation::Off;
//! ```

use crate::{Button, LedPwm, Leds, PlayColor, PlayLedState, Scan};
use core::ops::{Deref, Index};

/// A button in the two rows of six to the right of the display.
/// OCT- and OCT+ are separate controls on the left of the screen.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum FunctionButtonId {
    /// FX.
    Fx,
    /// SEL.
    Sel,
    /// ENV.
    Env,
    /// LFO.
    Lfo,
    /// EDIT.
    Edit,
    /// GLO.
    Glo,
    /// HOME.
    Home,
    /// SAVE.
    Save,
    /// ARP.
    Arp,
    /// SEQ.
    Seq,
    /// PLAY/STOP.
    Play,
    /// REC.
    Rec,
}

impl FunctionButtonId {
    /// Physical order, top row followed by bottom row.
    pub const ALL: [Self; 12] = [
        Self::Fx,
        Self::Sel,
        Self::Env,
        Self::Lfo,
        Self::Edit,
        Self::Glo,
        Self::Home,
        Self::Save,
        Self::Arp,
        Self::Seq,
        Self::Play,
        Self::Rec,
    ];
}

impl From<FunctionButtonId> for Button {
    fn from(id: FunctionButtonId) -> Self {
        match id {
            FunctionButtonId::Fx => Self::Fx,
            FunctionButtonId::Sel => Self::Sel,
            FunctionButtonId::Env => Self::Env,
            FunctionButtonId::Lfo => Self::Lfo,
            FunctionButtonId::Edit => Self::Edit,
            FunctionButtonId::Glo => Self::Glo,
            FunctionButtonId::Home => Self::Home,
            FunctionButtonId::Save => Self::Save,
            FunctionButtonId::Arp => Self::Arp,
            FunctionButtonId::Seq => Self::Seq,
            FunctionButtonId::Play => Self::Play,
            FunctionButtonId::Rec => Self::Rec,
        }
    }
}

/// Timing at the board's 100 Hz logical tick rate.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Rate {
    /// Blink for 640 ms per half-cycle or fade over 2.56 seconds.
    Slow,
    /// Blink for 320 ms per half-cycle or fade over 1.28 seconds.
    Fast,
}

/// The duration of one pulse in musical time. Each pulse peaks at the
/// start of the note. A quarter note is one master beat in every meter.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Beat {
    /// Four beats.
    Whole,
    /// Two beats.
    Half,
    /// One beat.
    Quarter,
    /// Half a beat.
    Eighth,
    /// A quarter of a beat.
    Sixteenth,
}

impl Beat {
    const COUNT: usize = Self::Sixteenth as usize + 1;

    #[allow(
        clippy::cast_possible_truncation,
        reason = "Only the fractional part of a turn addresses the waveform"
    )]
    fn level(self, quarters_q16: u32) -> u16 {
        // A whole note spans four quarter notes. Each subdivision doubles
        // the frequency, so division d completes 2^d / 4 turns per beat.
        // Q16 puts a full turn at 65536. Keep the low 16 bits after
        // scaling. Discarding high bits of the product cannot affect them.
        let turn = (quarters_q16.wrapping_shl(self as u32) >> 2) as u16;

        // The free-running curve starts dark. Shift by half a turn so
        // the downbeat is the brightest point of a synchronized pulse.
        LedPwm::sine(turn.wrapping_add(32768))
    }
}

/// One snapshot for the whole panel. Pass a plain 100 Hz tick to
/// [`ButtonLights::apply`] when there is no running transport. In that
/// case synchronized labels stay steadily lit.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LightTime {
    tick: u32,
    quarters_q16: Option<u32>,
}

impl LightTime {
    /// Combine the 100 Hz board tick with the master's running position
    /// in quarter notes. Each quarter note advances `quarters_q16` by
    /// 65536. Include the whole beat count so slower pulses stay aligned.
    /// The position wraps after 65536 beats, a multiple of every period.
    ///
    /// For a master counting 32 ticks per quarter note, pass
    /// `musical_ticks.wrapping_mul(2048)`. Supply position directly so
    /// seeks, tempo changes, and missed frames follow the master clock.
    #[must_use]
    pub const fn synced(tick: u32, quarters_q16: u32) -> Self {
        Self {
            tick,
            quarters_q16: Some(quarters_q16),
        }
    }
}

impl From<u32> for LightTime {
    fn from(tick: u32) -> Self {
        Self {
            tick,
            quarters_q16: None,
        }
    }
}

/// The indication on a registered label. A page can change this value
/// without changing which inputs it accepts. There is no steady-off mode.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Animation {
    /// Full brightness.
    #[default]
    Steady,
    /// A dim label at one sixth of full duty.
    Dim,
    /// Alternate equal intervals of full light and darkness.
    Blink(Rate),
    /// Raised-cosine fade from the calibrated minimum to full duty and back.
    Pulse(Rate),
    /// Pulse in sync with the master position in [`LightTime`].
    PulseOn(Beat),
    /// Use a custom unipolar Q15 envelope from [`ButtonLights::apply_modulated`].
    Modulated,
}

impl Animation {
    /// Restore the default indication.
    pub fn steady(&mut self) {
        *self = Self::Steady;
    }

    /// Keep a disabled setting visible without changing the pulse floor.
    pub fn dim(&mut self) {
        *self = Self::Dim;
    }

    /// Select a square wave with equal on and off intervals.
    pub fn blink(&mut self, rate: Rate) {
        *self = Self::Blink(rate);
    }

    /// Select a smooth periodic envelope.
    pub fn pulse(&mut self, rate: Rate) {
        *self = Self::Pulse(rate);
    }

    /// Peak on each selected note boundary in the master transport.
    pub fn pulse_on(&mut self, beat: Beat) {
        *self = Self::PulseOn(beat);
    }

    /// Select a caller-supplied envelope.
    pub fn modulate(&mut self) {
        *self = Self::Modulated;
    }
}

/// REC has one lamp. Its rhythm distinguishes these states.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Recording {
    /// Ready to record.
    #[default]
    Idle,
    /// Waiting for a trigger.
    Armed,
    /// Capturing.
    Recording,
}

/// The four possible pairs of debounced level and edge in one sweep.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum Input {
    #[default]
    Up,
    Pressed,
    Held,
    Released,
}

/// Availability and the latched value belong to the page. The physical
/// input remains independent so a toggle can still take part in a chord.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum Mode {
    #[default]
    Hidden,
    Momentary,
    Toggle(bool),
}

/// One physical button. Its latest input and its requested light belong
/// to the same slot. An unregistered slot reports no input.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct FunctionButton {
    input: Input,
    mode: Mode,
    animation: Animation,
}

impl FunctionButton {
    const EMPTY: Self = Self {
        input: Input::Up,
        mode: Mode::Hidden,
        animation: Animation::Steady,
    };

    /// A registered button stays available throughout a blink or fade.
    #[must_use]
    pub const fn available(&self) -> bool {
        !matches!(self.mode, Mode::Hidden)
    }

    /// Whether this toggle is engaged. Momentary and hidden buttons
    /// return false. Use [`Self::is_down`] for the physical switch.
    #[must_use]
    pub const fn is_on(&self) -> bool {
        matches!(self.mode, Mode::Toggle(true))
    }

    /// Current lamp request. A disengaged toggle keeps its label lit
    /// steadily, reserving the selected animation for the engaged state.
    #[must_use]
    pub const fn animation(&self) -> Option<Animation> {
        match self.mode {
            Mode::Hidden => None,
            Mode::Toggle(false) => Some(Animation::Steady),
            Mode::Momentary | Mode::Toggle(true) => Some(self.animation),
        }
    }

    /// The scanner accepted a new press on this sweep.
    #[must_use]
    pub const fn pressed(&self) -> bool {
        self.available() && matches!(self.input, Input::Pressed)
    }

    /// The button is down, including the first sweep of a press.
    #[must_use]
    pub const fn is_down(&self) -> bool {
        self.available() && matches!(self.input, Input::Pressed | Input::Held)
    }

    /// The scanner accepted a release on this sweep.
    #[must_use]
    pub const fn released(&self) -> bool {
        self.available() && matches!(self.input, Input::Released)
    }
}

/// A page of illuminated controls. Each group chooses its own identifier
/// and indexed button type. Interest describes availability, leaving
/// action dispatch and gesture recognition to the application.
pub trait ButtonGroup: Index<Self::Id> {
    /// Identifiers accepted by this group.
    type Id: Copy + Eq;

    /// Register a momentary action with a steady lamp. Repeating this
    /// preserves its animation. Switching modes resets the previous binding.
    fn register(&mut self, id: Self::Id) -> &mut Animation;

    /// Register a toggle before [`Self::update`]. Each debounced press
    /// flips it once. It starts off with steady light and blinks when on.
    /// The returned animation controls the on state. Repeating this
    /// registration preserves both the state and the chosen animation.
    fn register_toggle(&mut self, id: Self::Id) -> &mut Animation;

    /// Hide the label, stop reporting input, and forget its animation.
    fn unregister(&mut self, id: Self::Id);

    /// Replace the input snapshot with a completed sweep. Never synthesize
    /// edges from registration changes or gaps between sweeps.
    fn update(&mut self, scan: &Scan);

    /// Two distinct registered buttons are down and at least one is new.
    #[must_use]
    fn chord_pressed(&self, a: Self::Id, b: Self::Id) -> bool;
}

/// PLAY/STOP has one switch and two lamp channels. Both channels use
/// the same binding and animation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PlayStopButton {
    button: FunctionButton,
    color: PlayColor,
}

impl PlayStopButton {
    /// Selected color even when the output is briefly dark.
    #[must_use]
    pub const fn color(&self) -> PlayColor {
        self.color
    }
}

impl Deref for PlayStopButton {
    type Target = FunctionButton;
    fn deref(&self) -> &Self::Target {
        &self.button
    }
}

/// REC can use any animation, or display the recorder's status.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct RecButton(FunctionButton);

impl Deref for RecButton {
    type Target = FunctionButton;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

/// Read a transport button and change only its lamp feedback.
///
/// A mutable reference to the whole slot would also let a caller restore
/// a press from an earlier sweep. Shared dereferencing keeps the button's
/// queries available without exposing the slot for assignment.
#[derive(Debug)]
pub struct Feedback<'a, T> {
    button: &'a mut T,
}

impl<T> Deref for Feedback<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        self.button
    }
}

impl Feedback<'_, PlayStopButton> {
    /// Select PLAY or STOP without changing the binding or pulse.
    pub fn set_color(&mut self, color: PlayColor) {
        self.button.color = color;
    }
}

impl Feedback<'_, RecButton> {
    /// Show recorder status only when this page listens for REC.
    pub fn set_recording(&mut self, state: Recording) {
        if self.available() {
            self.button.0.animation = match state {
                Recording::Idle => Animation::Steady,
                Recording::Armed => Animation::Blink(Rate::Slow),
                Recording::Recording => Animation::Blink(Rate::Fast),
            };
        }
    }
}

/// One page of controls in the two rows of six. The typed transport
/// accessors and the index operator address the same physical buttons.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FunctionButtons {
    ordinary: [FunctionButton; 10],
    play: PlayStopButton,
    rec: RecButton,
}

impl Default for FunctionButtons {
    fn default() -> Self {
        Self::new()
    }
}

impl FunctionButtons {
    /// Start with no registrations. PLAY defaults to the STOP color.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            ordinary: [FunctionButton::EMPTY; 10],
            play: PlayStopButton {
                button: FunctionButton::EMPTY,
                color: PlayColor::Amber,
            },
            rec: RecButton(FunctionButton::EMPTY),
        }
    }

    /// Read PLAY/STOP and its color.
    #[must_use]
    pub const fn play(&self) -> &PlayStopButton {
        &self.play
    }

    /// Choose a PLAY/STOP color without replacing the sampled switch.
    ///
    /// ```compile_fail,E0594
    /// use fm1_controls::{Scan, buttons::{ButtonGroup, FunctionButtons}};
    /// let mut page = FunctionButtons::new();
    /// let previous = *page.play();
    /// page.update(&Scan::default());
    /// *page.play_mut() = previous;
    /// ```
    pub fn play_mut(&mut self) -> Feedback<'_, PlayStopButton> {
        Feedback {
            button: &mut self.play,
        }
    }

    /// Read REC and its indication.
    #[must_use]
    pub const fn rec(&self) -> &RecButton {
        &self.rec
    }

    /// Choose a recorder indication without resetting its registration.
    ///
    /// ```compile_fail,E0594
    /// use fm1_controls::buttons::{FunctionButtons, RecButton};
    /// let mut page = FunctionButtons::new();
    /// *page.rec_mut() = RecButton::default();
    /// ```
    pub fn rec_mut(&mut self) -> Feedback<'_, RecButton> {
        Feedback {
            button: &mut self.rec,
        }
    }

    /// Borrow both lamps for one update while keeping both inputs read-only.
    ///
    /// ```compile_fail,E0594
    /// use fm1_controls::buttons::FunctionButtons;
    /// let mut page = FunctionButtons::new();
    /// let (play, _) = page.transport_mut();
    /// *play = *FunctionButtons::new().play();
    /// ```
    pub fn transport_mut(&mut self) -> (Feedback<'_, PlayStopButton>, Feedback<'_, RecButton>) {
        (
            Feedback {
                button: &mut self.play,
            },
            Feedback {
                button: &mut self.rec,
            },
        )
    }

    /// Restore a toggle from application state without creating a press.
    /// This leaves momentary and unregistered buttons alone.
    pub fn set_on(&mut self, id: FunctionButtonId, on: bool) {
        if let Mode::Toggle(value) = &mut self.slot_mut(id).mode {
            *value = on;
        }
    }

    // Sample even hidden buttons. A modifier can make another control
    // available during this sweep. Only a fresh press flips a toggle.
    pub(crate) fn sample(&mut self, read: impl Fn(Button) -> (bool, bool, bool)) {
        for id in FunctionButtonId::ALL {
            let (pressed, down, released) = read(Button::from(id));
            let button = self.slot_mut(id);
            button.input = if pressed {
                if let Mode::Toggle(on) = &mut button.mode {
                    *on = !*on;
                }
                Input::Pressed
            } else if released {
                Input::Released
            } else if down {
                Input::Held
            } else {
                Input::Up
            };
        }
    }

    fn slot_mut(&mut self, id: FunctionButtonId) -> &mut FunctionButton {
        match id {
            FunctionButtonId::Play => &mut self.play.button,
            FunctionButtonId::Rec => &mut self.rec.0,
            _ => &mut self.ordinary[id as usize],
        }
    }
}

impl Index<FunctionButtonId> for FunctionButtons {
    type Output = FunctionButton;
    fn index(&self, id: FunctionButtonId) -> &Self::Output {
        match id {
            FunctionButtonId::Play => &self.play,
            FunctionButtonId::Rec => &self.rec,
            _ => &self.ordinary[id as usize],
        }
    }
}

impl ButtonGroup for FunctionButtons {
    type Id = FunctionButtonId;

    fn register(&mut self, id: Self::Id) -> &mut Animation {
        let button = self.slot_mut(id);
        if button.mode != Mode::Momentary {
            button.mode = Mode::Momentary;
            button.animation = Animation::Steady;
        }
        &mut button.animation
    }

    fn register_toggle(&mut self, id: Self::Id) -> &mut Animation {
        let button = self.slot_mut(id);
        if !matches!(button.mode, Mode::Toggle(_)) {
            button.mode = Mode::Toggle(false);
            button.animation = Animation::Blink(Rate::Fast);
        }
        &mut button.animation
    }

    fn unregister(&mut self, id: Self::Id) {
        let button = self.slot_mut(id);
        button.mode = Mode::Hidden;
        button.animation = Animation::Steady;
    }

    fn update(&mut self, scan: &Scan) {
        self.sample(|key| (scan.pressed(key), scan.is_down(key), scan.released(key)));
    }

    fn chord_pressed(&self, a: Self::Id, b: Self::Id) -> bool {
        a != b && self[a].is_down() && self[b].is_down() && (self[a].pressed() || self[b].pressed())
    }
}

/// One sweep's square-wave and raised-cosine outputs for one rate.
struct Waveforms {
    blink: bool,
    pulse: bool,
}

impl Rate {
    fn sample(self, pwm: &mut LedPwm, tick: u32, floor: u8) -> Waveforms {
        // At 100 Hz each tick is 10 ms. Bit 5 changes every 32 ticks
        // (320 ms), bit 6 every 64 (640 ms). Both start lit and keep
        // equal halves across tick wrap, even if a sweep arrives late.
        let half_period = match self {
            Self::Slow => 64_u8,
            Self::Fast => 32_u8,
        };
        let t = tick.to_le_bytes()[0];
        let blink = t & half_period == 0;

        // A smooth rise and fall take twice the blink period. One turn
        // is 65536 phase units, so 256 ticks require steps of 256 and
        // 128 ticks require steps of 512. Both divide the wrapping clock.
        // All labels at this rate share one envelope and one PWM clock.
        let pulse = pwm.sample_with(|| {
            let phase = u16::from(t)
                << match self {
                    Self::Slow => 8,
                    Self::Fast => 9,
                };
            LedPwm::scale_from_floor(floor, LedPwm::sine(phase))
        });
        Waveforms { blink, pulse }
    }
}

/// Sweep clock for [`Animation::Dim`]. [`ButtonLights`] normally owns it.
/// If another task supplies lamp images asynchronously, keep this clock
/// with the scanner so reusing an image never stretches a dim pulse.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct DimPwm(u8);

impl DimPwm {
    /// Advance once per physical sweep and share the result across dim lamps.
    #[inline]
    #[must_use]
    pub fn sample(&mut self) -> bool {
        // One lit slot every six 1.1 ms sweeps gives 6.6 ms between
        // pulses (about 152 Hz). A sustained 5/128 fade minimum would
        // average only 36 pulses per second and can visibly flicker.
        //
        // A held pressure key can blank its column in phase 0 or 1 of
        // the four-sweep touch scan. Six modulo four is two, so requests
        // alternate between opposite phases. Even if both pressure keys
        // share the column, at least one request in each pair survives.
        let lit = self.0 == 0;
        self.0 = if self.0 == 5 {
            0
        } else {
            self.0.wrapping_add(1)
        };
        lit
    }
}

/// Scanner-owned brightness history. Keep this when replacing a page.
/// One PWM clock per built-in rate keeps matching labels in phase.
/// Each external envelope gets its own fractional pulse accumulator.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ButtonLights {
    floor: u8,
    dim: DimPwm,
    slow: LedPwm,
    fast: LedPwm,
    synced: [LedPwm; Beat::COUNT],
    external: [LedPwm; FunctionButtonId::ALL.len()],
}

impl Default for ButtonLights {
    fn default() -> Self {
        Self::new(Self::DEFAULT_FLOOR)
    }
}

impl ButtonLights {
    /// Minimum pulse and modulation floor in lit sweeps per 128. The FM-1
    /// fade test found 5/128 low enough for contrast while still readable.
    /// Some flicker can be visible near the bottom of the fade.
    pub const MIN_FLOOR: u8 = 5;

    /// Start at the calibrated minimum. A page can opt into a brighter floor.
    pub const DEFAULT_FLOOR: u8 = Self::MIN_FLOOR;

    const fn new(floor: u8) -> Self {
        Self {
            floor,
            dim: DimPwm(0),
            slow: LedPwm::new(),
            fast: LedPwm::new(),
            synced: [LedPwm::new(); Beat::COUNT],
            external: [LedPwm::new(); FunctionButtonId::ALL.len()],
        }
    }

    /// Set the pulse and modulation floor from [`Self::MIN_FLOOR`] through
    /// 128 inclusive. [`Animation::Dim`] has its own fixed duty.
    /// The calibration diagnostic can still use the full range via [`LedPwm`].
    #[must_use]
    pub const fn with_floor(floor: u8) -> Option<Self> {
        if floor < Self::MIN_FLOOR || floor > 128 {
            return None;
        }
        Some(Self::new(floor))
    }

    /// Update the function lamps once per sweep. Pass the board tick
    /// or [`LightTime::synced`]. An absent source gives steady light.
    pub fn apply(
        &mut self,
        buttons: &FunctionButtons,
        leds: &mut Leds,
        time: impl Into<LightTime>,
    ) {
        self.apply_modulated(buttons, leds, time, |_| 32767);
    }

    /// Supply an independent unipolar Q15 envelope (0..=32767) for each
    /// modulated button. The callback runs once per participating button
    /// per sweep. Use a shared tick or a precomputed value for a common LFO.
    /// After a sweep outside [`Animation::Modulated`], the next pulse starts
    /// at the current level and retains any fractional brightness credit.
    pub fn apply_modulated(
        &mut self,
        buttons: &FunctionButtons,
        leds: &mut Leds,
        time: impl Into<LightTime>,
        mut level: impl FnMut(FunctionButtonId) -> u16,
    ) {
        let LightTime { tick, quarters_q16 } = time.into();
        // TODO(copex): Measure worst-case sweep time with all rates and
        // subdivisions active. Sharing each waveform and evaluating it
        // only every fourth sweep may already make the cosine cheap.
        let slow = Rate::Slow.sample(&mut self.slow, tick, self.floor);
        let fast = Rate::Fast.sample(&mut self.fast, tick, self.floor);

        let dim = self.dim.sample();

        // Sample only requested divisions and advance each PWM driver
        // once per sweep, even when all twelve labels follow one beat.
        let mut pulses = [None; Beat::COUNT];

        for id in FunctionButtonId::ALL {
            let animation = buttons[id].animation();
            let external = &mut self.external[id as usize];
            // A hidden label or a different animation interrupts this
            // button's pulse. Drop its remaining width before it returns.
            if !matches!(animation, Some(Animation::Modulated)) {
                external.unlatch();
            }
            let on = match animation {
                None => false,
                Some(Animation::Steady) => true,
                Some(Animation::Blink(Rate::Slow)) => slow.blink,
                Some(Animation::Blink(Rate::Fast)) => fast.blink,
                Some(Animation::Dim) => dim,
                Some(Animation::Pulse(Rate::Slow)) => slow.pulse,
                Some(Animation::Pulse(Rate::Fast)) => fast.pulse,
                Some(Animation::PulseOn(beat)) => match quarters_q16 {
                    None => true,
                    Some(position) => {
                        let i = beat as usize;
                        *pulses[i].get_or_insert_with(|| {
                            self.synced[i].sample_with(|| {
                                LedPwm::scale_from_floor(self.floor, beat.level(position))
                            })
                        })
                    }
                },
                Some(Animation::Modulated) => {
                    external.sample(LedPwm::scale_from_floor(self.floor, level(id)))
                }
            };

            // PLAY's two channels share a binding. Replace both together
            // so a page or color change cannot leave the other lamp on.
            if id == FunctionButtonId::Play {
                leds.set_play(if on {
                    buttons.play().color().into()
                } else {
                    PlayLedState::Off
                });
            } else {
                leds.set(Button::from(id), on);
            }
        }

        // A division that was absent on this sweep must sample the
        // current position when it returns. Otherwise a restart could
        // reuse the dark end of a pulse from the previous run.
        for (pwm, pulse) in self.synced.iter_mut().zip(pulses) {
            if pulse.is_none() {
                pwm.unlatch();
            }
        }
    }
}

#[cfg(test)]
mod tests;

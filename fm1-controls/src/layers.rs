//! Share a panel between a performance page and its overlays.
//!
//! Build a [`Layout`] from the bottom up. A view claims only the controls
//! it changes. An empty view therefore preserves even a held chord.
//! Rebuild from the parent when a view closes. Keep one [`Router`] for
//! the panel across all those changes.
//!
//! Route once per completed sweep, then give each handler its [`Input`].
//! A change of owner cancels an outstanding press. The new owner has to
//! wait for a fresh edge, even if the old view returns before key-up.
//! Always process cancellations for the outgoing view before retiring it.
//! Process board-wide recovery gestures separately on the original scan.

use crate::{
    Button, Encoder, Gesture, MasterLevel, PianoKey, QueuedScan, Scan, Switch, TapHold,
    buttons::{ButtonGroup, FunctionButtonId, FunctionButtons},
};

const SWITCHES: usize = Button::ALL.len() + PianoKey::COUNT as usize;
const MASTER: usize = SWITCHES + Encoder::ALL.len();

/// One physical input. Both PLAY lamp channels belong to the same button.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Control {
    /// A labeled button or a piano key.
    Switch(Switch),
    /// A relative rotary encoder.
    Encoder(Encoder),
    /// The absolute master level.
    Master,
}

impl From<Switch> for Control {
    fn from(switch: Switch) -> Self {
        Self::Switch(switch)
    }
}

impl From<Button> for Control {
    fn from(button: Button) -> Self {
        Self::Switch(button.into())
    }
}

impl From<FunctionButtonId> for Control {
    fn from(id: FunctionButtonId) -> Self {
        Button::from(id).into()
    }
}

impl From<PianoKey> for Control {
    fn from(key: PianoKey) -> Self {
        Self::Switch(key.into())
    }
}

impl From<Encoder> for Control {
    fn from(encoder: Encoder) -> Self {
        Self::Encoder(encoder)
    }
}

fn switch_index(key: Switch) -> usize {
    match key {
        Switch::Button(button) => button as usize,
        Switch::Piano(key) => Button::ALL.len().saturating_add(usize::from(key.index())),
    }
}

impl Control {
    fn index(self) -> usize {
        match self {
            Self::Switch(key) => switch_index(key),
            Self::Encoder(encoder) => SWITCHES.saturating_add(encoder as usize),
            Self::Master => MASTER,
        }
    }
}

/// One resolved owner per physical input. Use a small application enum
/// for `L`. Give distinct gestures distinct identities, even on one page.
///
/// Start with the playing instrument. Each successive overlay can capture
/// or block a subset. The last explicit decision wins for that control.
/// Keep this value while the same layers are active.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Layout<L> {
    owners: [Option<L>; MASTER + 1],
}

impl<L: Copy> Layout<L> {
    /// Give the full panel to the base layer.
    #[must_use]
    pub const fn new(base: L) -> Self {
        Self {
            owners: [Some(base); MASTER + 1],
        }
    }

    /// Transfer one input and its indicator to this layer.
    pub fn capture(&mut self, layer: L, control: impl Into<Control>) {
        self.owners[control.into().index()] = Some(layer);
    }

    /// Transfer a group such as [`Encoder::KNOBS`] or [`PianoKey::all`].
    pub fn capture_all<C: Into<Control>>(
        &mut self,
        layer: L,
        controls: impl IntoIterator<Item = C>,
    ) {
        for control in controls {
            self.capture(layer, control);
        }
    }

    /// Reserve a control without giving it to any handler. For example,
    /// the first page of a file browser can block OCT-.
    pub fn block(&mut self, control: impl Into<Control>) {
        self.owners[control.into().index()] = None;
    }

    /// The owner for a fresh gesture and its feedback. Use this same
    /// lookup to choose the source of piano or octave lamps.
    #[must_use]
    pub fn owner(&self, control: impl Into<Control>) -> Option<L> {
        self.owners[control.into().index()]
    }

    /// Select the current animation of each function button for one
    /// [`ButtonLights`](crate::buttons::ButtonLights) pass. Both PLAY colors
    /// follow the same owner. Blocked or unregistered buttons stay dark.
    ///
    /// This snapshot contains only feedback. Keep toggle state and read
    /// gestures on each layer's own page via [`Input::update_buttons`].
    #[must_use]
    pub fn feedback<'a>(&self, mut page: impl FnMut(L) -> &'a FunctionButtons) -> FunctionButtons {
        let mut output = FunctionButtons::new();
        for id in FunctionButtonId::ALL {
            if let Some(owner) = self.owner(id) {
                let source = page(owner);
                if let Some(animation) = source[id].animation() {
                    *output.register(id) = animation;
                    if id == FunctionButtonId::Play {
                        output.play_mut().set_color(source.play().color());
                    }
                }
            }
        }
        output
    }
}

/// Press ownership across consecutive sweeps. Keep one per panel, even
/// while the application replaces or hides individual layers.
#[derive(Debug)]
pub struct Router<L> {
    held: [Option<L>; SWITCHES],
}

impl<L> Default for Router<L> {
    fn default() -> Self {
        Self::new()
    }
}

impl<L> Router<L> {
    /// Start with no accepted presses. Keys already held at startup
    /// need a fresh press before any layer sees them.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            held: [const { None }; SWITCHES],
        }
    }
}

impl<L: Copy + Eq> Router<L> {
    /// Route one direct scan with a single layout for the entire sweep.
    pub fn route<'a>(&'a mut self, layout: &'a Layout<L>, scan: &'a Scan) -> Sweep<'a, L> {
        self.advance(layout, scan, false)
    }

    /// Lost sweeps cancel outstanding gestures. Fresh edges in the first
    /// good sweep still count, including a new press of the same control.
    pub fn route_queued<'a>(
        &'a mut self,
        layout: &'a Layout<L>,
        frame: &'a QueuedScan,
    ) -> Sweep<'a, L> {
        self.advance(layout, &frame.scan, frame.missed_before != 0)
    }

    fn advance<'a>(&'a mut self, layout: &'a Layout<L>, scan: &'a Scan, gap: bool) -> Sweep<'a, L> {
        let mut ended = [None; SWITCHES];
        for key in Button::ALL
            .into_iter()
            .map(Switch::Button)
            .chain(PianoKey::all().map(Switch::Piano))
        {
            let i = switch_index(key);
            let held = &mut self.held[i];
            if scan.pressed(key) {
                // A fresh press can follow a missing release. End the old
                // gesture first, even when both presses have the same owner.
                ended[i] = core::mem::replace(held, layout.owner(key));
            } else if held.is_some() && (gap || !scan.is_down(key) || *held != layout.owner(key)) {
                ended[i] = held.take();
            }
        }
        Sweep {
            scan,
            layout,
            held: &self.held,
            ended,
            gap,
        }
    }
}

/// A single dispatch decision shared by all handlers in one sweep.
#[derive(Debug)]
pub struct Sweep<'a, L> {
    scan: &'a Scan,
    layout: &'a Layout<L>,
    held: &'a [Option<L>; SWITCHES],
    ended: [Option<L>; SWITCHES],
    gap: bool,
}

impl<L: Copy + Eq> Sweep<'_, L> {
    /// Restrict input to a single layer. Read the outgoing layer too
    /// when it has pending gestures or sounding notes to stop.
    #[must_use]
    pub fn layer(&self, owner: L) -> Input<'_, L> {
        Input { sweep: self, owner }
    }
}

/// One layer's switches, relative turns and absolute level. A captured
/// switch cannot contribute to a chord in a different layer.
#[derive(Clone, Copy, Debug)]
pub struct Input<'a, L> {
    sweep: &'a Sweep<'a, L>,
    owner: L,
}

impl<L: Copy + Eq> Input<'_, L> {
    /// A new press accepted by this layer.
    #[must_use]
    pub fn pressed(&self, switch: impl Into<Switch>) -> bool {
        let key = switch.into();
        self.is_down(key) && self.sweep.scan.pressed(key)
    }

    /// A press this layer still owns, including its first sweep.
    #[must_use]
    pub fn is_down(&self, switch: impl Into<Switch>) -> bool {
        self.sweep.held[switch_index(switch.into())] == Some(self.owner)
    }

    /// A physical release delivered to the layer that accepted the press.
    #[must_use]
    pub fn released(&self, switch: impl Into<Switch>) -> bool {
        let key = switch.into();
        self.sweep.ended[switch_index(key)] == Some(self.owner)
            && !self.sweep.gap
            && self.sweep.layout.owner(key) == Some(self.owner)
            && self.sweep.scan.released(key)
    }

    /// Stop sustained work without firing a tap or release action. Handle
    /// this before a possible fresh press after a queue gap.
    #[must_use]
    pub fn cancelled(&self, switch: impl Into<Switch>) -> bool {
        let key = switch.into();
        self.sweep.ended[switch_index(key)] == Some(self.owner) && !self.released(key)
    }

    /// Both partners must belong to this layer and at least one must be new.
    #[must_use]
    pub fn chord_pressed(&self, a: impl Into<Switch>, b: impl Into<Switch>) -> bool {
        let (a, b) = (a.into(), b.into());
        self.is_down(a) && self.is_down(b) && self.sweep.scan.chord_pressed(a, b)
    }

    // Relative turns and the absolute pot have no press lifetime.
    // Their neutral values are zero detents and no reading respectively.
    fn filter<T: Default>(&self, control: impl Into<Control>, value: T) -> T {
        if self.sweep.layout.owner(control) == Some(self.owner) {
            value
        } else {
            T::default()
        }
    }

    /// Detents for this layer, or zero when another layer owns the encoder.
    #[must_use]
    pub fn encoder_delta(&self, encoder: Encoder) -> i8 {
        self.filter(encoder, self.sweep.scan.encoder_delta(encoder))
    }

    /// K1 to K4, with unowned turns suppressed individually.
    #[must_use]
    pub fn knob_deltas(&self) -> [i8; 4] {
        Encoder::KNOBS.map(|k| self.encoder_delta(k))
    }

    /// The absolute MASTER reading when owned and available.
    #[must_use]
    pub fn master(&self) -> Option<MasterLevel> {
        self.filter(Control::Master, self.sweep.scan.master())
    }

    /// Update just this layer's function button bindings and toggles.
    /// Call once per sweep in place of [`ButtonGroup::update`].
    pub fn update_buttons(&self, buttons: &mut FunctionButtons) {
        buttons.sample(|key| (self.pressed(key), self.is_down(key), self.released(key)));
    }

    /// Update a layer's tap or hold recognizer without turning a lost
    /// press into a tap. For queued input, pass [`QueuedScan::captured_at`].
    pub fn gesture<T: Copy + Eq>(
        &self,
        gesture: &mut TapHold<T>,
        target: Option<T>,
        switch: impl Into<Switch>,
        now: u32,
    ) -> Option<Gesture> {
        let key = switch.into();
        // A hidden handler may have missed its cancellation sweep. Only
        // an actual release of its own press can complete a pending tap.
        let down = self.is_down(key);
        if !down && !self.released(key) {
            gesture.cancel();
            return None;
        }
        gesture.update(target, self.pressed(key), down, now)
    }
}

#[cfg(test)]
mod tests;

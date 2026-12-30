# FM-1 Controls

[![crates.io][crate-badge]][crate]
[![docs.rs][docs-badge]][docs]
[![Build status][ci-badge]][ci]
[![Project Chat][chat-image]][chat-link]

Allocation-free front-panel input for the M-VAVE FM-1.

## About

The crate re-exports the BSP's panel types, including `Controls`, `Scan`,
`Event` and `Leds`.

Split a `ScanQueue<N>` during startup. In the panel timer interrupt, call
`Controls::scan(&leds)` once per 100 µs. When it returns a complete sweep
(every 11 columns), call `sender.try_send(scan, fm1::time::cycles())`. In the
input task, process `frame.scan.events()` for each `Ok(frame)` returned by
`receiver.recv().await`. It returns `Err(ReceiveError::NoSender)` once the
sender has been dropped and the queue is empty.
The queue uses the application's `critical-section` implementation.

Import `ReceiveError` and `TrySendError` from `fm1_controls`. In v0.3 the
scan queue and RTICX channels use distinct error types with the same variants.

The FIFO preserves button edges and signed encoder deltas in order while it
has space. If the consumer falls behind, the producer drops new sweeps and
the next accepted frame reports their count in `missed_before`. The consumer
can recover current switch levels and MASTER from that frame. Presses and
detents that occurred entirely in a gap cannot be reconstructed.

The [`rticx-controls` example][example] uses eight slots, about 8.8 ms of
sweeps from an empty queue at the standard scan rate. Hold HOME to compare
clockwise and counterclockwise detents on each knob with the number
discarded when the queue filled.

## Borrow just the controls a view needs

Opening a visualizer can leave the player free to choose patterns,
change channels, select presets, and turn all four knobs. When the
player enters visualizer EDIT, borrow K1 to K4 and ALGORITHM. SELECT
and PRESETS still reach the instrument.

Build a `layers::Layout` from the instrument up. Each view adds its
own claims. Leaving a control alone preserves the previous binding.
The last explicit claim wins. Use `block` when a control must do
nothing, such as OCT- on the first page of a file picker.

```rust
use fm1_controls::{Button, Encoder, PianoKey, Scan, buttons::FunctionButtonId as Id};
use fm1_controls::layers::{Layout, Router};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum View { Instrument, Visualizer, Tuning }
use View::*;

let instrument = Layout::new(Instrument);
let mut visual = instrument;
visual.capture_all(Visualizer, [Id::Home, Id::Fx, Id::Edit]);
let mut edit = visual;
edit.capture_all(Tuning, Encoder::KNOBS);
edit.capture(Tuning, Encoder::Algorithm);

assert_eq!(visual.owner(Encoder::Knob1), Some(Instrument));
assert_eq!(edit.owner(Encoder::Knob1), Some(Tuning));
assert_eq!(edit.owner(Encoder::Presets), Some(Instrument));

// Keep one router for the life of the panel. A simultaneous note
// and EDIT press can go to two different handlers.
let mut router = Router::new();
let note = PianoKey::WHITE[3];
let keys = [note.into(), Button::Edit.into()];
let press = Scan::from_switches(&[], &keys);
let sweep = router.route(&visual, &press);
assert!(sweep.layer(Visualizer).pressed(Button::Edit));
assert!(sweep.layer(Instrument).pressed(note));

// Apply the new layout on the next sweep. The note keeps sounding.
let hold = Scan::from_switches(&keys, &keys);
let sweep = router.route(&edit, &hold);
let player = sweep.layer(Instrument);
assert!(player.is_down(note) && !player.pressed(note));
let parameters = sweep.layer(Tuning).knob_deltas();
let presets = player.encoder_delta(Encoder::Presets);
```

Nested views work the same way. A DJ's FX panel can capture the whole
keyboard, then let a four-step Slicer edit just the first four white
keys. The rest stay with FX, so they cannot accidentally scrub a deck.

```rust
use fm1_controls::{Button, PianoKey, layers::Layout};
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum View { Decks, Fx, Slicer }
use View::*;

let mut layout = Layout::new(Decks);
layout.capture_all(Fx, PianoKey::all());
layout.capture_all(Slicer, PianoKey::WHITE.into_iter().take(4));
assert_eq!(layout.owner(PianoKey::WHITE[3]), Some(Slicer));
assert_eq!(layout.owner(PianoKey::WHITE[4]), Some(Fx));
assert_eq!(layout.owner(Button::Play), Some(Decks));
```

Route each scan once. Use stable layer identities and restore the parent
layout when an overlay closes. A switch that changes owners while held
reports `cancelled` once to its old owner. Stop any sustained note or
scrub on either `released` or `cancelled`. Only a release can finish a
tap. Handle cancellations even for a view that just closed. A fresh
press is required before the new owner can use that switch.

For queued input, `route_queued` cancels outstanding presses across a
gap. Handle cancellations before fresh presses in the same sweep.
Use `Input::gesture` with a separate `TapHold` per layer and switch.
Keep board-wide recovery checks on the original scan.

Each layer can keep its own `FunctionButtons`. Call `Input::update_buttons`
once per layer instead of sending the raw scan to each page. Combine
their animations with `Layout::feedback`, then call `ButtonLights::apply`
once on the result. Use `Layout::owner` to pick the source for the
piano and octave lamps. Blocking a control makes it dark.

## Light every available button

Use `buttons::FunctionButtons` for the twelve buttons to the right of the
display, in the two rows listed in sections 3.2 and 3.3 of the
[FM-1 manual](https://manualf.oss-cn-hongkong.aliyuncs.com/manual/MIDI-KEYBOARD/FM-1-manual.pdf).
The scanner still owns the physical matrix. OCT- and OCT+ and the piano
lamps keep their separate feedback.

The opt-in `ButtonGroup` interface ties input to illumination. Each
`FunctionButton` holds one debounced input and its requested animation.
Register the actions available on the current page, including modifiers.
A fresh registration lights the label steadily. Repeating it keeps any
animation you chose. Unregistering turns the lamp off, suppresses input,
and clears the animation.

```rust
use fm1_controls::{Leds, PlayColor, Scan, buttons::*};
use FunctionButtonId::{Edit, Fx, Home, Play, Sel};

let mut buttons = FunctionButtons::new();
buttons.register(Home);
buttons.register(Fx);
buttons.register(Sel).pulse(Rate::Slow);
buttons.register(Play).pulse(Rate::Fast);
buttons.play_mut().set_color(PlayColor::Green);

let mut lights = ButtonLights::default();
let mut leds = Leds::default();

// Repeat for each completed sweep with its 100 Hz tick.
let (scan, tick) = (Scan::default(), 0);
buttons.update(&scan);
if buttons[Fx].is_down() {
    buttons.register(Edit).blink(Rate::Fast);
} else {
    buttons.unregister(Edit);
}
let edit = buttons[Edit].pressed();
lights.apply(&buttons, &mut leds, tick);
assert!(!edit);
```

Call `update` before reading the page. It samples all twelve positions,
so a newly visible button can join a chord on the same sweep. Holding
a button across a page change does not generate a new press. Read
`pressed()`, `is_down()`, and `released()` through the index, or use
`buttons.chord_pressed(Fx, Edit)` for two registered buttons. These
queries still work during a blink's dark interval.

Use `play_mut()` and `rec_mut()` to change transport feedback. These
handles also expose the button's read-only queries. Updating a lamp
cannot replace the sampled input or the button's registration. To
borrow both lamps together, bind each handle with `mut`.

```rust
use fm1_controls::{PlayColor, buttons::*};

let mut buttons = FunctionButtons::new();
buttons.register(FunctionButtonId::Play);
buttons.register(FunctionButtonId::Rec);
let (mut play, mut rec) = buttons.transport_mut();
play.set_color(PlayColor::Green);
rec.set_recording(Recording::Armed);
assert!(play.available() && rec.available());
```

Keep one `ButtonLights` in the scanner across page changes. Call
`lights.apply` once per completed sweep. Blink alternates equal
intervals of light and darkness. Each half lasts 320 ms at
`Rate::Fast` or 640 ms at `Rate::Slow`. Pulse follows a raised cosine over
2.56 s or 1.28 s. Lamps at the same rate share a clock. The built-in
waveforms use integer arithmetic and need no audio engine.

Use `buttons.register(Sel).dim()` to show a setting that is off but
can still be turned on. Call `steady()` for full brightness when on.
Dim requests one lit sweep in six (16.7% duty), independently of the
pulse floor. At 1.1 ms per sweep the pulses are 6.6 ms apart. They
alternate between opposite phases of the four-sweep touch scan.
Even when two pressure keys share the column, they can suppress
at most one of every two consecutive requests.
If a scanner repeats images from a slower task, send the dim setting
with the image and sample one scanner-owned `DimPwm` per sweep for
all dim lamps, even when the image has not changed.

The pulse minimum defaults to 5/128 (3.9% duty), chosen on an FM-1
during a three-second fade. Some flicker is visible near the minimum.
Use `ButtonLights::with_floor` to choose a floor from 5 through 128.
The calibration diagnostic can still reach zero.

### Toggle an effect

Register a toggle before its first sweep. A steady label means the
effect is available and off. Each press flips the effect once, even
during a blink. Choose an animation for the on state or leave the
default fast blink.

```rust
use fm1_controls::{Scan, buttons::*};
use FunctionButtonId::{Env, Fx, Glo};

let mut buttons = FunctionButtons::new();
buttons.register_toggle(Fx);
buttons.register_toggle(Env).pulse(Rate::Slow);
buttons.register_toggle(Glo).pulse_on(Beat::Quarter);

buttons.set_on(Fx, true); // Load a preset without a press.
buttons.update(&Scan::default());
assert!(buttons[Fx].is_on());
assert!(!buttons[Fx].is_down());
```

Keep the page between sweeps and call `update` once per scan.
`is_on()` reads the latch. The physical edges, held level, and chord
queries still work. Repeating `register_toggle` preserves the latch and
animation. Switching to `register` or calling `unregister` clears both.
When rebuilding a page, restore the effect's state with `set_on`.

### Follow a master tempo

Declare the pulse length on the button. Pass one position from the
transport to the whole panel. Synchronized pulses peak on the beat and
fade to the calibrated floor halfway through their period. The free
rates still use the board tick.

```rust
use fm1_controls::{Leds, buttons::*};
use FunctionButtonId::{Arp, Seq};

let mut buttons = FunctionButtons::new();
buttons.register(Seq).pulse_on(Beat::Quarter);
buttons.register(Arp).pulse_on(Beat::Half);
let mut lights = ButtonLights::default();
let mut leds = Leds::default();

// This example master has 32 ticks per quarter note. One tick
// advances the Q16 position by 65536 / 32 = 2048 units.
let (board_tick, musical_ticks) = (50, 32_u32);
let time = LightTime::synced(board_tick, musical_ticks.wrapping_mul(2048));
lights.apply(&buttons, &mut leds, time);
```

Use the master's running position, including its whole beat count.
Multiplying the current tempo by total elapsed time would jump at a
tempo change. Supply a plain board tick when stopped to keep the labels
lit. To pause at a particular brightness, repeat the same position.
The PWM driver samples a running envelope every four sweeps (4.4 ms).

### Supply a custom envelope

For an external LFO call `modulate()` on a registered button and supply a
unipolar Q15 sample per participating button through `apply_modulated`.
The callback can use an existing LFO or beat clock. Do not advance a
shared oscillator once per button.

If a sweep hides the label or selects another animation, the old pulse
ends. When modulation resumes, the first sweep samples the current level.
The driver keeps the fractional credit it uses for low brightness levels.

```rust
use fm1_controls::{Leds, buttons::*};
use FunctionButtonId::{Fx, Sel};

let mut buttons = FunctionButtons::new();
buttons.register(Fx).modulate();
buttons.register(Sel).modulate();
let mut lights = ButtonLights::default();
let mut leds = Leds::default();
let level = 8192_u16;
lights.apply_modulated(&buttons, &mut leds, 0, |id| {
    if id == Fx { level } else { 32767 - level }
});
```

Build `./fm1/scripts/build-example.sh button-panel` to test this in the
dark. Tap LFO to cycle through steady, blink, and pulse. SEL changes
its fade speed. FX blinks while EDIT is available. ENV toggles a slow
pulse. GLO toggles a quarter-note pulse while the master is running.
Hold EDIT to blink it. SEQ pulses on quarter notes. Tap it to cycle
from 120 BPM to 60 BPM, stop, and restart. ARP alternates between half
and eighth notes. PLAY switches between warm and green. REC cycles
through ready, armed, and recording indications without capturing audio.
Hold HOME for two seconds to return to download mode.

## Fade the labeled lamps

Run `./fm1/scripts/build-example.sh button-lights` from the workspace root.
The app-only diagnostic in `target/firmware/button-lights.fwsc` fades all
14 button lamps from dark to full and back in about three seconds. PLAY
alternates green and warm on successive cycles. The piano keys stay dark.
The demo has no actions, display, or audio. Hold REC while powering on to
return to the bootloader.

For a custom envelope, pass a unipolar Q15 sample to `LedPwm::sample`
after each completed panel sweep. Keep one driver per independent envelope.
Use the result for every lamp that follows the same curve. At 10,000 column
updates per second, 11 columns and four sweeps per pulse give a carrier of
about 227 Hz. The driver carries fractions between pulses. At very low
brightness some periods are entirely dark, which can make flicker visible.

## Encoder steps

Use `turn_bounded` to move a position between two stops. Keep the position
in fine units and choose the step for the active page. Changing the step
does not round the current value to a multiple of the new step.

```rust
use fm1_controls::turn_bounded;

// Positions represent 10 ms each. Use ten positions per click for live
// sweeps and one for fine edits.
let position = turn_bounded(33, 1, 10, 5..=200);
assert_eq!(position, 43);
assert_eq!(turn_bounded(position, -1, 1, 5..=200), 42);
```

## Taps, holds, and modifiers

Use one `TapHold` per switch. A short press produces a tap on release. Holding
the switch through the threshold produces one hold and consumes the release.
Use `Some(())` for a fixed target, or pass the current page or channel so a
press cannot carry over to a different control. Passing `None` makes a new
press act immediately as a tap.

For queued scans, `update_queued` measures time from capture and cancels any
pending gesture after dropped sweeps. At 24 MHz, 600 ms is 14,400,000 cycles.

```rust
use fm1_controls::{Button, Gesture, QueuedScan, TapHold};

fn select(sel: &mut TapHold<u8>, frame: &QueuedScan, channel: u8) -> Option<Gesture> {
    sel.update_queued(Some(channel), Button::Sel, frame)
}

let mut sel = TapHold::new(14_400_000);
# let frame = QueuedScan { scan: Default::default(), captured_at: 0, missed_before: 0 };
# assert_eq!(select(&mut sel, &frame, 1), None);
```

For direct scans, pass the switch, scan, and wrapping timestamp to
`update_scan`. Here an encoder turn while GLO is down activates the modifier
immediately, even on the first sweep. Otherwise, the hold threshold is
35 ticks at 100 Hz.

```rust
use fm1_controls::{Button, Gesture, Scan, TapHold};

fn mixer(glo: &mut TapHold, scan: &Scan, tick: u32) -> (bool, bool) {
    let action = glo.update_scan(Some(()), Button::Glo, scan, tick);
    if scan.any_encoder_turned() {
        glo.activate();
    }
    (action == Some(Gesture::Tap), glo.is_held())
}

let mut glo = TapHold::new(35);
# assert_eq!(mixer(&mut glo, &Scan::default(), 0), (false, false));
```

Use `cancel` to discard a gesture when another action takes priority.
For a level alone, such as both octave buttons held together, `update_level`
returns true only while the switches remain down past the threshold.

## License

Licensed under the [MIT License][mit].

The panel scanner re-exported by this crate includes MPL-2.0 code. See the
[BSP license section][bsp-license] for its upstream sources.

### Contribution

Unless you explicitly state otherwise, you license contributions you
intentionally submit to this crate under the [MIT License][mit].

[crate-badge]: https://img.shields.io/crates/v/fm1-controls?logo=rust
[crate]: https://crates.io/crates/fm1-controls
[docs-badge]: https://docs.rs/fm1-controls/badge.svg
[docs]: https://docs.rs/fm1-controls/
[ci-badge]: https://github.com/fm1-rust/fm1-rust/actions/workflows/fm1-controls.yml/badge.svg?branch=main&event=push
[ci]: https://github.com/fm1-rust/fm1-rust/actions/workflows/fm1-controls.yml
[chat-image]: https://img.shields.io/badge/discord-join_chat-blue.svg
[chat-link]: https://discord.gg/2yUMXqcHpk
[example]: https://github.com/fm1-rust/fm1-rust/blob/main/fm1-rticx/examples/rticx-controls.rs
[mit]: https://github.com/fm1-rust/fm1-rust/blob/main/fm1-controls/LICENSE
[bsp-license]: https://github.com/fm1-rust/fm1-rust/blob/main/fm1/README.md#license

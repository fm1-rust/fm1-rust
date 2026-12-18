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

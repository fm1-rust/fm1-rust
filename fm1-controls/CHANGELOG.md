# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## 0.3.2 (2026-12-30)

### Added

- Use `layers::Layout` and `layers::Router` to let overlays borrow individual
  panel controls. Unclaimed controls keep playing through view changes.
  An ownership change cancels a held press until the player presses again.
  Each function button's lamp follows its current owner.

## 0.3.1 (2026-12-25)

### Added

- Register actions on a `buttons::FunctionButtons` page with `ButtonGroup`.
  Each `FunctionButton` combines its input and lamp. Registration lights
  the label steadily by default. Try the `button-panel` example for
  blinking, pulsing, PLAY colors, and REC status.
- Use `register_toggle` for a steady label when off and a selectable
  animation when on. The default is a fast blink.
- Use `pulse_on` and `LightTime::synced` to follow a master position
  at whole, half, quarter, eighth, or sixteenth note intervals.
- Use `Animation::Dim` for a label lit one sweep in six. Blink now
  spends equal time on and off, 320 ms or 640 ms per half-cycle.
- Drive individual labels from an external envelope with `modulate`
  and `apply_modulated`. Returning to a modulated label samples its
  current level on the first sweep.
- Drive lamp brightness with `LedPwm` and try the `button-lights` example.

## 0.3.0 (2026-12-23)

### Changed

- Use `fm1` 0.3 for the re-exported panel types and scanner.
- [BREAKING] Import `ReceiveError` and `TrySendError` from `fm1_controls`.
  The scan queue now defines its own errors and no longer depends on
  `rtic-sync`. The variants are unchanged. RTICX channels have separate
  error types.

## 0.2.1 (2026-12-12)

### Added

- Apply signed encoder detents to a bounded position with `turn_bounded`.
  Choose the step size per control or page, including for batched turns.
- Recognize taps, holds, and momentary modifiers with `TapHold` and `Gesture`.
  Scope a press to its original target, handle wrapping timestamps, and cancel
  gestures across gaps in the scan queue.

### Changed

- Set the minimum supported Rust version to 1.95.

## 0.2.0 (2026-11-24)

### Changed

- Use the v0.2 BSP for the front-panel types re-exported by `fm1-controls`.

## 0.1.1 (2026-11-21)

### Changed
- [BREAKING] `ScanReceiver` is now a concrete type. Replace explicit
  `rticx_async::channel::Receiver` annotations with `fm1_controls::ScanReceiver`.
  Import `ReceiveError` and `TrySendError` from `fm1_controls`. Their underlying
  types now come from `rtic-sync`.

### Fixed
- Cancelling a pending panel receive releases its task's registered waker.

## 0.1.0 (2026-11-21) [YANKED]

Yanked because the panel queue's `rticx-async` 0.2.0 channel retained the
waker of a cancelled `recv()`. A later scan could wake a task that was no
longer waiting for input.

Initial release. Re-exports the BSP front-panel types and adds an allocation-free
queue that delivers timestamped panel scans to async tasks and reports dropped sweeps.

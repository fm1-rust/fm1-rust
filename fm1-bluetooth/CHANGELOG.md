# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## 0.3.1 (2026-12-26)

### Added

- Inspect completed AES operations and the first accelerator error with
  `BleMidi::aes_status`.

### Changed

- With the default `fm1` feature, use `fm1` 0.3.4 or later in the 0.3
  series. Replace `board.bluetooth` with `board.radio.bluetooth()`.
- **Breaking** Use WL82 hardware AES for pairing, key derivation, and
  RustCrypto CCM. There is no software fallback.
  A local hardware fault closes the link and disables AES until reset.
  Custom radios need `Radio::with_aes` for encrypted links. The default
  simulated radio supports open links outside unit tests.

### Fixed

- Commit queued fragments and local termination only after successful
  packet protection. Preserve the saved bond on a local AES timeout.
- Continue bonded reconnect after a rejected length exchange and limit
  the overall time spent waiting for encryption. Cancel that deadline
  when a rejected resume starts a fresh pairing exchange.
- Check GATT response ranges and reject overlapping characteristics
  across pages before writing a notification descriptor.
- Validate incoming access addresses and connection update windows.
- Report `SetupError::Hardware` on local AES failure through the HCI
  setup report, including after a successful handoff.

## 0.3.0 (2026-12-23)

### Added

- Initial release of the safe, `no_std` Bluetooth LE stack for `fm1` 0.3.1 or later in the 0.3 series.
  The built-in host supports one BLE MIDI connection as a central or
  peripheral, with optional LE Legacy Pairing.
- Encode and decode timestamped BLE MIDI messages, including running
  status and System Exclusive data. Disable default features to use the
  codec or implement `Radio` without the FM-1 BSP.
- Expose an experimental in-process `bt-hci` controller through `hci`.
  The `hci-pairing` feature supports pairing as a central.
- Use TrouBLE 0.8 with the optional `trouble` MIDI client or
  `trouble-peripheral` GATT server.

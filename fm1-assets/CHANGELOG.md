# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## 0.3.0 (2026-12-23)

### Added

- Place up to 60 KiB of optional samples in the high flash bank with
  `high_flash_asset!`. Call `HighAsset::get()` during setup to verify the
  installed bytes against their compile-time CRC-32. A mismatch returns
  `None` so the application can fall back to a built-in sample.
- Include the bank in a firmware package with `fm1 package --high-assets`
  from `fm1-cli` 0.3.0. Back up the device before installing the package.
  Writing this bank can replace stock sounds.

## 0.2.1 (2026-12-12)

### Added

- Skip packed PCM1 groups with `Iterator::nth`. Add `pcm::encode_delta`
  and `PackedPcm16::delta_samples` for lossless second differences with
  independent 128-frame predictor blocks.

### Changed

- Raise the minimum supported Rust version from 1.88 to 1.95.
- Package linked ELFs with `fm1 package <ELF>`. This replaces the bundled asset packager.

## 0.2.0 (2026-11-24)

### Added

- Embed read-only assets in FM-1 flash with `flash_asset!` and the
  `fm1-assets.ld` linker script. The ELF packager includes the assets in
  emulator and M-Flasher images.
- Stream packed mono PCM16 from flash with `pcm::PackedPcm16`. The optional
  `encode` feature adds a host-side encoder.
- Stream mono FLAC with the optional `flac` feature.

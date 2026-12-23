# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## 0.3.0 (2026-12-23)

### Changed

- Use `fm1` 0.3 for the display handles passed to text and waveform rendering.

## 0.2.1 (2026-12-12)

### Added

- Render changed cells with a custom font or display using `TextGrid::pending`.
- Repaint part of a grid with `TextGrid::invalidate_rect`.

### Changed

- Store characters and RGB565 colors separately to save 300 bytes per grid.
- Set the minimum supported Rust version to 1.95.

## 0.2.0 (2026-11-24)

### Added

- Optional `embedded-graphics` integration with `Drawable` support for `TextGrid`.
  Enable `bsp-display` to also expose the BSP framebuffer and ST7789 draw target.

### Changed

- Use the v0.2 BSP display driver for `TextGrid` and `Waveform`.
- Enforce `#![forbid(unsafe_code)]` throughout the graphics crate.

## 0.1.0 (2026-11-21)

Initial release. `TextGrid` and `Waveform` repaint changed regions of the FM-1
display without allocating. Enable `async-display` to await SPI1 DMA completion
when painting either widget.

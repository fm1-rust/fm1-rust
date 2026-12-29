# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## 0.3.2 (2026-12-29)

### Removed

- Remove `--cfg pi32v2_legacy_copex`. On pi32v2, the `copex` module now
  requires the `copex` target feature of pi32v2 Rust 1.101.0-1 or later.
  Select the `ac791n` or `r3` CPU and remove the old flag from firmware
  builds. Host builds still support Rust 1.95.

## 0.3.1 (2026-12-25)

### Added

- Store signed halfword pairs in a word-aligned `dsp::I16x2` and compute
  two saturating dot products with paired, reversed, or scalar weights.

## 0.3.0 (2026-12-25)

### Added

- Initial release of the allocation-free, `no_std` library for JieLi
  pi32v2 cores. Issue `nop`, `idle`, `csync`, and `ssync`, and read the
  core number, interrupt configuration, and stack pointers.
- Compute signed dot products with a wrapping 64-bit accumulator.
  Multiply pairs of signed 16-bit samples and saturate each 32-bit
  lane independently when adding, subtracting, or accumulating.
- Use the AC791N's COPEX instruction for approximate `f32` math. Choose
  inline functions for inputs in the documented ranges or `copex::full`
  for functions that handle special values.
- Compare native and portable implementations on an FM-1 with
  `dot-bench`, `dsp-bench`, and `copex-bench`.

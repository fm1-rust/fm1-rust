# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## 0.3.2 (2026-12-12)

### Added

- Queue two pre-rendered stereo mixes with `queue::PcmQueue`. A consumer
  can check once per successful, current refill whether both slots have
  filled again soon enough to attempt a short background operation.

## 0.3.1 (2026-12-26)

### Added

- Add `resample::FractionalDelay` for stereo and mono decks that supply
  their own fractional playback position, including reverse motion.
- Enable `resample` for streaming mono and stereo PCM16 to Q23 conversion.
  Select exact 44.1 kHz or the nominal FM-1 DAC clock per stream.
  The default `dsp` feature fuses stereo filter rows on AC791N. The
  silent `resample-bench` checks both channels, the drained tail, and
  block timing over a full 44.1 kHz clock correction cycle.
- Fold both 48 kHz coefficient banks, saving 17,408 bytes of flash.
  AC791N stereo loads two taps per word. Enable `resample-dac-ram` to
  place the shared 8,064-byte DAC bank in SRAM on the FM-1.
- Submit stereo PCM16 jobs to a supplied JL_SRC controller through
  `resample::jl_src`. Controllers can reject unsupported rates before
  reserving the engine. The BSP hardware driver is still pending.

## 0.3.0 (2026-12-23)

### Changed

- **Breaking**. Use `fm1` 0.3 for the re-exported audio types and
  `MasterLevel`. Replace `Stream<'a, N>` with `Stream<N>` and use
  `AudioPort::into_stream` or `AudioPort::into_stream_with_frames`.
  `Output::start(board.audio)` is unchanged.
- **Breaking**. Remove the `I24` re-export and accept signed Q23 planes
  as `&[i32; N]` in `copy_stereo`, `mix_stereo`, and `stage_capture`.
  For a WaveGraph `plane: &[I24; N]`, use
  `I24::as_i32_slice(plane).try_into().expect("same length")` to borrow
  the words in place. Converting to full-scale PCM32 would shift the
  signal left by eight bits.
- Route `mix_stereo` through the same saturating backend as `mix::planar_q23`.

## 0.2.3 (2026-12-12)

### Changed

- **Breaking**. `fm1_audio::I24` now re-exports `wavegraph-sample` 0.2's
  sample type. The PCM layout and scale are unchanged, but Rust treats
  `I24` from 0.1 and 0.2 as distinct types. Use `fm1_audio::I24` or
  upgrade direct `wavegraph-sample` dependencies to 0.2 when passing
  sample planes to `copy_stereo`, `mix_stereo`, or `stage_capture`.

## 0.2.2 (2026-12-12)

### Added

- Report individual refill deadlines and DMA, worker, or service misses.
  Detect output starvation and reset timing across intentional pauses.
- Interleave planar I24 output with `copy_stereo` and stage a capture
  tail in caller-owned storage with `stage_capture`.

### Changed

- Set the minimum supported Rust version to 1.95.

## 0.2.1 (2026-11-24)

### Added

- Add gain-controlled PCM16 mono and stereo mixing and unity-gain interleaved
  and planar Q23 mixing. The layout is public and the FM-1 uses DSP kernels.
- Add the `mix-bench` firmware example to check the kernels against scalar Rust
  and compare ticks per 128-frame block on the LCD.

### Changed

- Reduce branching in the existing FM-1 planar `I24` mixer.

## 0.2.0 (2026-11-24)

### Added

- Add `Output::render_with_interval` so a sequencer can recognize missed DAC
  halves before choosing the next block of samples.

### Changed

- `Output` now holds its DMA stream in `fm1::Cpu0`, so an RTICX interrupt
  task can own the audio output under the new `Send` requirement.

## 0.1.0 (2026-11-21)

Initial release. Re-exports the `fm1::audio` API and adds 128-frame stereo
output, Q23 mixing, MASTER gain ramps, and audio interrupt timing statistics.

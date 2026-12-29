# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## 0.3.7 (2026-12-29)

### Added

- Add opt-in USB0 mass storage reads with interrupt-driven bulk IN,
  whole-command eight-sector READ(10) and one queued successor. Keep
  DMA in the controller arena. A queued read borrows one permanent
  cache page and reuses the existing stage.
- Allow the reader to withdraw interest and finish an issued read
  through status validation before reusing a healthy attachment.
  A transport failure still ends the attachment.

## 0.3.6 (2026-12-27)

### Added

- Add `AsyncDisplay::write_rect_rows` to render RGB565 pixels directly into
  SPI1's DMA strip. Each nonempty rectangle uses one ST7789 window. Up to
  1,920 pixels fit in one pixel transfer. Larger draws alternate between
  the two halves of the strip.

## 0.3.5 (2026-12-27)

### Added

- Rotate one record through a dedicated range of flash slots with
  `Store::journal`. Prepare copies while stopped. Each `Save::try_step`
  attempts at most one read or program and never erases a sector.

### Fixed

- Confirm flash records before selecting or erasing a copy. A single
  incorrect read could hide a valid commit, make a damaged commit look
  valid, or cause a changed save to be skipped.

## 0.3.4 (2026-12-26)

### Added

- Add experimental USB role detection under `usb-host`. Wait for either
  peer with `UsbPort::probe`, monitor MIDI with `poll_for_disconnect`, and
  recover the port from either driver with `into_port`. The `usb-role`
  diagnostic exercises both directions without rebooting.
- Let Bluetooth handlers borrow the CPU0 radio's WL82 AES engine.
  Track the first accelerator error until reset.
- Add optional `bluetooth-trace` snapshots of the discovery handoff.
- Add the optional `fft` driver for in-place integer real and complex
  transforms, with a single claim and bounded completion polling. Leave
  the 10-point complex inverse and 960-point real forward disabled
  pending scaling measurements.
- Add `fft-smoke` to check in-place results and DMA guards on the FM-1.

### Changed

- **Breaking** With the `bluetooth` feature, replace `board.bluetooth`
  with `board.radio.bluetooth()`. Selecting Bluetooth consumes the WL82
  radio port. Calibration still runs when starting the Bluetooth driver.
- **Breaking** Call `Radio::conn_start` once inside the current
  `Handler::connection_request` callback. The driver ignores deferred
  calls and calls after stopping or restarting the link.
- Keep USB capture packets at 44 or 45 stereo frames while correcting
  clock drift. Increase the FIFO from 384 to 512 frames to accommodate
  brief polling gaps with 128-frame DAC blocks.

### Fixed

- Retire discovery completions separately in both roles and preserve
  packet order across late flags, initial RX errors, and retransmissions.
  Deliver a final expected packet even when no later packet follows.
- Count a valid connected report once for supervision when its filled
  flag first becomes visible, including retransmissions held for ordering.
- Recognize a fresh peripheral connection request when its flag arrives
  after sampling the advertising toggle for a previous scan.
- Stop radio startup if RF SPI stalls, including on the final command.
  Preserve the panel ADC bit during calibration and order SRAM writes
  before enabling radio DMA.
- Keep USB MIDI session numbers distinct across driver replacements so
  retained services discard stale update requests and queued replies.
  Detect removal during unconfigured suspend and preserve the last
  physical attachment across USB probe faults.

## 0.3.3 (2026-12-25)

### Added

- Simulate debounced switch input with `Scan::from_switches` to test
  button handling and simultaneous key presses without hardware.

### Changed

- Move the private WL82 radio modules directly under `bluetooth`.
  Public import paths stay the same.

## 0.3.2 (2026-12-23)

### Added

- Start a persistent CPU1 worker after board setup with
  `cpu1::start_with_timers(&board.timers)`. The handshake leaves TIMER4
  running. If CPU0 has claimed cache RAM, the call returns
  `BootStatus::CacheRamInUse` and leaves CPU1 held.

### Changed

- Clarify that CPU0 can still stop a worker after `cpu1::ready` returns
  on CPU1. Wait for `BootStatus::Passed` on CPU0 before publishing work.
  A hardware hold leaves ownership of the worker's buffers unchanged.

### Fixed

- Wait for CPU0 to accept the CPU1 launch before sending the first
  command in the `flash-store-cpu1` example.

## 0.3.1 (2026-12-23)

### Fixed

- Fix BLE central connection timeouts when the WL82 advances the RX
  toggle without setting a filled bit during initiation.

## 0.3.0 (2026-12-22)

### Added

- Enable `bluetooth` for the WL82 BLE radio, including calibration,
  scanning, advertising, and connections. The separate `fm1-bluetooth`
  crate provides the protocol stack and BLE MIDI.
- Enable `usb-embassy` for Embassy USB device support on CPU0. The
  `usb-check` tool switches between MIDI with stereo capture and logs,
  a CDC-ACM serial console, and a read-only FAT16 export. A recording
  session can borrow its own `CaptureBuffer` and reuse it after shutdown.
- Enable `usb-host` for a powered USB storage device. The separate
  `fm1-fat32` crate defaults to read-only access. Its experimental
  `usb-write` feature enables `usb-host-write` for explicitly authorized
  sector runs and cache flushes. The USB diagnostic can record a stereo WAV
  to a marked scratch drive and verify it after a power cycle.
- Add `Board::take_cache_ram` to use up to 28 KiB of the data cache as
  ordinary memory on CPU0 while CPU1 is held. The words are tested and
  zeroed. If restoring the original masks fails after a fault, the
  port stays unavailable until reset.
- Report the successful P33 supply setup attempt or the final bridge
  error in `Board::supply_setup`. Board startup still returns after three
  failed attempts.
- Add experimental, read-only support for the m-card adapter. The
  opt-in `m-card` feature changes LCD startup and adds `display::sd::SdSpi`,
  an asynchronous `SpiDevice` that shares SPI1 with the display for one
  transaction at a time. This port still needs testing on the adapter.
- Allow `Cpu0` to transfer the Bluetooth foreground handle from startup
  to an interrupt task while the radio handlers remain bound to CPU0.
- Expose `time::ns_to_cycles` so blocking and async drivers can share
  the same rounding rule for the 24 MHz crystal.

### Changed

- Port the USB window capture and stack survey to Rust. All BSP features
  now build from Rust and assembly.
- Port the SRAM flash driver and CPU1 checkpoint to Rust. Execute the
  linked CPU0 code against a scripted SPI NOR and peer, including timeouts,
  while keeping the existing store and firmware update formats.
- Port CPU0's CPU1 startup, stack limit handling, and shutdown to Rust.
  A persistent start that rejects a stack sample now stays failed even
  if a later read looks correct after CPU1 has been held.
- Stop BLE link setup if the WL82 stays busy. Keep the DMA slots
  reserved until reset and notify the handler through `stop_failed`.
  Foreground operations restore each radio interrupt's prior enable bit.
- Update the optional USB host implementation to `embassy-usb-driver` 0.3
  for use with `embassy-usb` 0.7.
- Port the first-stage Firmware Hub updater to Rust. Keep the existing
  `FirmwareUpdate` API and error codes. Check the USB session deadline
  during retries and reject inconsistent loader headers before erasing NOR.
- Skip repeated DATA levels when shifting a panel column. A sweep now
  takes 36 DATA writes instead of 176, with all 16 clocks per column.
- Use `wl82-hal` GPIO pins for the panel selector, headphone switch,
  display, and codec. The board still sets idle levels and controls
  when each driver enables its outputs.
- [BREAKING] `Timers::on_interrupt()` now returns whether the 100 Hz
  tick advanced. Callers that only need to acknowledge TIMER5 can
  discard the result with a semicolon. The BSP now uses the WL82
  HAL for TIMER4 and TIMER5 configuration.
- [BREAKING] Replace `board.timers.take_alarm().expect("TIMER2")` with
  `board.timer2.into_alarm()`. The independent handle moves once, even
  after moving `board.timers` into the panel clock. The alarm now lives
  in `wl82-hal` and remains available as `fm1::time::Alarm`.
- Use the `wl82-hal` SPI1 transmitter for the display. The BSP keeps
  ownership of the DMA strip, including across cancellation and timeout.
  The display and USB copy engine now share a wraparound timeout check.
- [BREAKING] The audio stream now owns the HAL's ALNK0 transmitter and
  the codec pins. Replace `board.audio.start()` with
  `board.audio.into_stream()`, `start_with_frames::<N>()` with
  `into_stream_with_frames::<N>()`, and `Stream<'a, N>` with `Stream<N>`.
  The port and DMA storage stay reserved until reset.
- [BREAKING] Replace `board.take_trs_midi().expect("UART1")` with
  `board.trs_midi.into_rx()`. Starting the receiver consumes the port.
  Dropping the receiver requests a stop. The port and its DMA ring stay
  reserved until reset.
- Move CPU1 hold, UART1 receive, SPI1 DMA setup, and interrupt-masked
  register updates to Rust. The default BSP now builds without C sources.
- Give applications one 496 KiB SRAM region (`0x01c00000..0x01c7c000`) in
  place of 240 KiB by default and three optional areas of 80, 64 and 64 KiB.
  The default stacks leave up to 480 KiB for statics. Startup neither
  copies nor clears `.fm1_uninit`. `fm1-xip-ram.x` is no longer needed
  and stays as an empty script. Its section names still link, but no longer
  have fixed addresses.
- Change the development Bluetooth radio API to take a `Scan` configuration
  and complete advertising slices. `Handler::transmit` returns the packet
  slice or `None` when there is nothing to send.
- Use the shared TIMER4 timebase and an interrupt-masked clock selector
  for WL82 radio startup and timing.
- Encode and apply the 68-byte WL82 calibration record in safe Rust.
  The optional Bluetooth driver uses a table-free CRC-16/XMODEM checksum.
- Move to the `wl82-pac` ownership model for the radio, timers, and display.
  Use `Board::take()` or the board passed to the firmware entry point.
  `Board` is now non-exhaustive. Use `..` in destructuring patterns so
  applications can accept new peripherals and different feature sets.
- With `bluetooth` enabled, move `board.bluetooth` into the radio driver.
  This replaces `board.take_bluetooth()` in development builds.
- The owned registers change the auto traits of timer handles. `Alarm`
  no longer implements `Sync`. `Board`, `Timers`, and `Alarm` no longer
  implement `RefUnwindSafe`.

### Fixed

- Return `StartError::SupplySetup` before radio calibration if P33
  setup failed. Reject truncated connection requests and stale
  advertising completions, and deliver event 65535 on counter wrap.
- Reject direct references from the SRAM flash driver back into flash
  at link time, including compiler-generated calls in size-optimized builds.
- Hold the I2S data line low while starting audio DMA so PC6 agrees
  with the initial silent buffers.
- Keep CPU1 flash parking off the stack. A bad SRAM read when restoring
  `r4` could change a pointer used by the worker after it resumed.
- Sample time before starting or restarting UART1 RX DMA so preemption
  immediately after enabling reception cannot hide a wrapped byte count.
- Stop at `fm1_board_claim_halted` on a duplicate reset claim. Reject
  invalid SPI1 DMA lengths and attempts to reuse a busy or failed strip
  before publishing it to hardware.
- Allow voltage and regulator steps to settle before retrying a timed-out
  P33 write that may already have taken effect.
- Reject invalid WL82 trim lists before the affected write. Report the
  bad instruction through the radio program's existing error path.
- Save the m-bootloader identity before clearing RAM, align both ends of
  the startup `.data` copy, and preserve the `.fm1_stage`, `.fm1_plugins`,
  and `.fm1_app` output names for linker scripts that use `SIZEOF`.
- Keep Bluetooth buffers first in SRAM regardless of the order in which
  the linker sees application buffers in `.fm1_stage` and its subsections.
- Set the core supplies up as the stock firmware does at board startup.
  With the bootloader's settings the Bluetooth calibration could freeze
  the FM-1, or fail after reading its code and tables wrong from flash.
- Read C#5 through G5 on the sweeps where PA6 stays an input. A missed
  switch reading during the velocity probe or an unfinished ADC conversion
  can no longer suppress a press in `TouchControls`.

## 0.2.7 (2026-12-12)

### Fixed

- Keep stack painting opt-in when linking without LTO. An unused stack
  reader could pull in the startup prefix and fail a normal `-Tfm1.ld`
  link with an undefined `__fm1_paint_cpu0` symbol.

## 0.2.6 (2026-12-12)

### Added

- Expose the white and black keys in physical order through `PianoKey::WHITE`
  and `PianoKey::BLACK`. Add `is_black`, `midi_note`, and `from_midi_note`
  for the untransposed F3 to G5 keyboard.
- Iterate over pressed, released, and held piano keys on a `Scan`, and recognize
  a two-switch chord in either press order with `chord_pressed`.
- Read all four numbered knobs with `Scan::knob_deltas`, iterate over
  `Encoder::KNOBS`, and detect turns on any encoder with `Scan::any_encoder_turned`.
- Read the chip, core, and m-bootloader IDs through `identity`. Inspect the
  first USB copy fault and the live DMA status from a panic handler.
- Assemble and packetize USB-MIDI SysEx frames without allocation. Keep
  pending replies across polls with `SysExTx`. The Firmware Hub updater
  and USB log use the shared packetizer.
- Expose the fixed CPU1 probe, worker lifecycle, and terminal fault
  reporting through `cpu1`.
- Opt in to stack watermarks with `fm1-stack-watermark.x` and up to 208 KiB
  of additional uninitialized SRAM for XIP firmware with `fm1-xip-ram.x`.

## 0.2.5 (2026-12-09)

### Changed

- Honor Cargo size profiles for the FM-1 C runtime

## 0.2.4 (2026-12-02)

### Added

- Add the opt-in `fm1-cpu1-stack.x` linker script for CPU1 workers. The BSP
  installs the application's user stack and its own supervisor stack, verifies
  both sets of bounds before entering user mode, and records faults in SRAM
  without using the faulting stack.
- Add the `stack-test` example and `cpu1-stack-test` feature. On the FM-1,
  a single push at the stack floor changed the adjacent word and raised a
  stack exception. A worker must still fit its allocated stack.

## 0.2.3 (2026-12-01)

### Added

- Add the opt-in `firmware-update` feature for Firmware Hub updates over
  USB-MIDI. `FirmwareUpdate` reports the release ID set by `FM1_PRODUCT_ID`
  and verifies the staged loader before rebooting. The `firmware-update`
  example shows how to integrate the service.

### Changed

- Declare Rust 1.95 as the minimum supported Rust version.
- Update the crate license metadata to `MIT AND MPL-2.0` to account for the
  Felucca code included in the BSP.

## 0.2.2 (2026-11-29)

### Changed

- Allow firmware to reserve multiple sectors per flash record and configure the
  slot count at link time. `Store::slot_count` and `Store::max_len` report the
  capacity. The `F1S2` on-flash format binds a record to its layout. Applications
  upgrading from `F1S1` can reclaim the partition and seed their defaults.
- The example build scripts now use `fm1 package --app-only` to produce
  flashable firmware and raw emulator images.

## 0.2.1 (2026-11-26)

### Added

- Add `usb-audio-capture` to stream stereo 16-bit PCM at 44.1 kHz to a USB
  host alongside MIDI. On a qualified FM-1, `UsbPort::into_midi_with_audio_capture`
  provides a nonblocking writer for the instrument's stereo mix.
- Add `Board::take_trs_midi` for raw MIDI input on UART1 with explicit overrun
  reporting. Enable `embedded-io` for blocking reads or `midly` for decoded events.
- Add opt-in battery sampling to both panel scanners. `battery_low()` reports
  the low-battery warning with hysteresis.
- Add `Power` to read the 5 V detector and on-chip charger flags, inspect the
  boot reset cause, reboot normally and control the hardware watchdog.
- Add opt-in `flash-storage` support for saving and restoring two small
  application records. The `flash-store` example initializes its reserved
  sectors with a default synth patch and MIDI phrase and restores saved
  variations on later boots.
- Add `storage::cpu1_checkpoint` so a running worker can cooperate with
  CPU0 flash operations between jobs. The `flash-store-cpu1` example
  checks timeout, patch readback and worker resumption.

### Fixed

- Return through the link register on an idle CPU1 flash checkpoint. This
  avoids reloading the return address from SRAM on units prone to read errors.

## 0.2.0 (2026-11-24)

### Added

- Add the opt-in `usb-midi-copy` feature and
  `UsbPort::into_midi_with_dma_copy`. On a qualified FM-1, this unsafe
  constructor keeps USB endpoint addresses fixed and copies packets through
  private staging. The safe constructor still reports
  `UsbError::DmaProtectionUnavailable` on AC791N.
- Add `AsyncDisplay::fill_rect` for interrupt-driven RGB565 fills using one
  panel window and the BSP's existing SRAM strip.
- Add `audio::Stream::try_write_with_interval` to estimate how many DAC halves
  elapsed before a refill and report ambiguous counts explicitly.
- Add `Cpu0<T>` for passing an owned BSP peripheral between tasks on CPU0.
  Access, extraction and drop check which core is executing.
- Add the opt-in `cpu1-probe` boot example and linker support for a fixed
  SRAM worker on CPU1.
- Add `usb-dma-probe` and `usb-dma-stress` firmware support for measuring
  EP1 OUT writes on a qualified board.
- Add the opt-in `usb-window` example for measuring EP0 SETUP and EP1 OUT
  writes across an internal SRAM boundary on a qualified board.
  On the black FM-1, USB0 wrote the full packet and CRC past the slot-7
  limit on all eight crossing trials.
  [Probe protocol and black FM-1 evidence](../docs/usb-dma/window.md)

### Changed

- [BREAKING] `UsbPort::into_midi` now panics if the BSP cannot guarantee receive
  DMA bounds and buffer ownership. Use `UsbPort::try_into_midi` to keep running
  without USB. On AC791N it detaches USB0 and returns
  `UsbError::DmaProtectionUnavailable` before arming receive DMA. Bench firmware
  that upholds the port's DMA contract can start MIDI with
  `unsafe { port.assume_midi_dma() }.into_midi(identity)`.

### Fixed

- Give EP0 and normal EP1 OUT separate, guarded 2 KiB receive buffers. On the
  black FM-1, EP1 DMA wrote beyond the former 68-byte allocation. The maximum
  write extent remains a board qualification requirement.
  [Hardware measurements](../docs/usb-dma/README.md#fix-and-remaining-hardware-contract)
- Acknowledge EP1 OUT during a diagnostic trial without reading the live
  payload. Gate and retarget DMA, allow the old destination to drain, then
  take the snapshot. Deferred acknowledgements and capture deadlines now
  make progress even on a quiet bus.

## 0.1.3 (2026-11-21)

### Added
- Add `usb_midi::UsbLog` behind the `usb-log` feature. It keeps complete ASCII
  lines in a 44-byte buffer. The accompanying host tool reads a snapshot over USB-MIDI SysEx.

### Fixed
- Drop the unused waker outside the critical section when USB0 has already
  signalled activity.
- Give the USB controller buffers and the SPI display staging buffer an
  explicit layout so their byte arrays start at the four-byte-aligned DMA address.

## 0.1.2 (2026-11-21)
### Added
- Add typed front-panel scanning for buttons, piano keys, encoders, LEDs, and the
  MASTER potentiometer. `TouchControls` reports strike velocity on all 27 piano
  keys and polyphonic aftertouch on the lower 20.
- Add bidirectional USB-MIDI 1.0 device support with host session tracking.
  Enable `async-usb` to await USB0 interrupts.
- Add buffered ST7789 rectangle writes, solid-color fills, and selectable SPI
  clocks. Enable `async-display` to await SPI1 DMA completion or
  `embedded-graphics` to draw directly to the LCD or into a framebuffer.
- Add configurable audio DMA half-buffers of 1–256 stereo frames and
  `Stream::try_write_with` to render when a half-buffer becomes available.
- Expose the 24 MHz cycle counter through `time::cycles`, add an independent
  TIMER2 alarm, and support 100 µs panel scans while preserving the 10 ms tick.

### Fixed
- Avoid reporting an SPI timeout when DMA completed while the caller was
  preempted.

## 0.1.1 (2026-11-20)
### Added
- `Board::take`, `Timers::on_interrupt`, and `time::ticks` for interrupt-driven
  applications.
- `AudioPort::into_stream` so an audio task can own its DMA stream.
- Support both PLAY/STOP indicator colors with `PlayLed::set_color`.

## 0.1.0 (2026-11-20)
Initial release

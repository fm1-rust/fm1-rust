# FM-1 Rust

[![Workspace build status][workspace-build]][workspace-ci]
[![Project Chat][chat-image]][chat-link]

The [`fm1` crate](fm1/) is a bare-metal Rust board support package for the
M-VAVE FM-1 synthesizer. It runs on CPU0 of the JieLi AC791N, uses
`embedded-hal` 1.0 and needs no allocator.

## Waveform demo

The [`rticx-waveform` example](fm1-rticx/examples/rticx-waveform.rs) scans the
front panel and streams stereo audio via DMA while an async RTICX task plots
the samples on the LCD. Tap a piano key to set the pitch and turn **PRESETS**
to cycle through sine, triangle, sawtooth and square waves. With **SEL DAC**
on screen, press **FX** to halve the output level and watch the trace shrink.

[![FM-1 emulator LCD showing a green A4 sine wave with the DAC output selected](docs/images/rticx-waveform.png)][example-tour]

*LCD capture from [fm1-emu](https://github.com/joakimeriksson/fm1-emu).* [Check out `fm1-rticx` examples for more advanced functionality][example-tour], or [WaveGraph] for an advanced pure Rust DSP application built on `fm1-rticx`.

[Build the example locally](fm1-rticx/README.md#examples) or get
`rticx-waveform.fwsc` from the `fm1-rticx-firmware` artifact on a
[successful CI run][fm1-rticx-ci].

## Crates

| Crate | Description | crates.io | Documentation | Build status |
| --- | --- | --- | --- | --- |
| [`fm1`](fm1/) | Board support and peripheral drivers | [![crates.io][fm1-version]][fm1-crate] | [![docs.rs][fm1-docs-badge]][fm1-docs] | [![Build status][fm1-build]][fm1-ci] |
| [`fm1-assets`](fm1-assets/) | Flash layout, firmware packaging and allocation-free packed PCM16 playback | [![crates.io][fm1-assets-version]][fm1-assets-crate] | [![docs.rs][fm1-assets-docs-badge]][fm1-assets-docs] | [![Build status][fm1-assets-build]][fm1-assets-ci] |
| [`fm1-audio`](fm1-audio/) | Stereo output, mixing, resampling, and interrupt timing | [![crates.io][fm1-audio-version]][fm1-audio-crate] | [![docs.rs][fm1-audio-docs-badge]][fm1-audio-docs] | [![Build status][fm1-audio-build]][fm1-audio-ci] |
| [`fm1-bluetooth`](fm1-bluetooth/) | BLE MIDI central and peripheral roles, with an optional TrouBLE host | [![crates.io][fm1-bluetooth-version]][fm1-bluetooth-crate] | [![docs.rs][fm1-bluetooth-docs-badge]][fm1-bluetooth-docs] | [![Build status][fm1-bluetooth-build]][fm1-bluetooth-ci] |
| [`fm1-cli`](fm1-cli/) | The `fm1` command for firmware packaging, USB logs and timing reports | [![crates.io][fm1-cli-version]][fm1-cli-crate] | [![CLI guide on docs.rs][fm1-cli-docs-badge]][fm1-cli-docs] | [![Build status][fm1-cli-build]][fm1-cli-ci] |
| [`fm1-controls`](fm1-controls/) | Front-panel input and async scan delivery | [![crates.io][fm1-controls-version]][fm1-controls-crate] | [![docs.rs][fm1-controls-docs-badge]][fm1-controls-docs] | [![Build status][fm1-controls-build]][fm1-controls-ci] |
| [`fm1-fat32`](fm1-fat32/) | Async FAT32 reads from USB and microSD, with optional USB writes | [![crates.io][fm1-fat32-version]][fm1-fat32-crate] | [![docs.rs][fm1-fat32-docs-badge]][fm1-fat32-docs] | [![Build status][fm1-fat32-build]][fm1-fat32-ci] |
| [`fm1-graphics`](fm1-graphics/) | Text grids and waveform plots over the BSP display | [![crates.io][fm1-graphics-version]][fm1-graphics-crate] | [![docs.rs][fm1-graphics-docs-badge]][fm1-graphics-docs] | [![Build status][fm1-graphics-build]][fm1-graphics-ci] |
| [`fm1-rticx`](fm1-rticx/) | RTICX tasks and clocks for the FM-1 | [![crates.io][fm1-rticx-version]][fm1-rticx-crate] | [![docs.rs][fm1-rticx-docs-badge]][fm1-rticx-docs] | [![Build status][fm1-rticx-build]][fm1-rticx-ci] |
| [`fm1-usb`](fm1-usb/) | Computer-side USB discovery, bidirectional MIDI, and log snapshots | [![crates.io][fm1-usb-version]][fm1-usb-crate] | [![docs.rs][fm1-usb-docs-badge]][fm1-usb-docs] | [![Build status][fm1-usb-build]][fm1-usb-ci] |
| [`pi32v2`](pi32v2/) | CPU instructions, register reads, signed dot products, two-lane integer DSP, and fast `f32` math with the AC791N's CORDIC unit | [![crates.io][pi32v2-version]][pi32v2-crate] | [![docs.rs][pi32v2-docs-badge]][pi32v2-docs] | [![Build status][pi32v2-build]][pi32v2-ci] |
| [`rticx-pi32v2`](rticx-pi32v2/) | RTICX runtime for AC791N CPU0 | [![crates.io][rticx-pi32v2-version]][rticx-pi32v2-crate] | [![docs.rs][rticx-pi32v2-docs-badge]][rticx-pi32v2-docs] | [![Build status][rticx-pi32v2-build]][rticx-pi32v2-ci] |
| [`rticx-pi32v2-macro`](rticx-pi32v2-macro/) | Application macros for the pi32v2 runtime and FM-1 board crate | [![crates.io][macro-version]][macro-crate] | [![docs.rs][macro-docs-badge]][macro-docs] | [![Build status][macro-build]][macro-ci] |
| [`wl82-hal`](wl82-hal/) | AES-128 block encryption, GPIO pins, SPI1 byte and DMA transfers, UART1 receive DMA, ALNK0 stereo output, TIMER2 alarm, TIMER4 counter, and TIMER5 periodic interrupts | [![crates.io][wl82-hal-version]][wl82-hal-crate] | [![docs.rs][wl82-hal-docs-badge]][wl82-hal-docs] | [![Build status][wl82-hal-build]][wl82-hal-ci] |
| [`wl82-pac`](wl82-pac/) | Owned peripheral handles generated from the [WL82 SVD](wl82-pac/wl82.svd) | [![crates.io][wl82-pac-version]][wl82-pac-crate] | [![docs.rs][wl82-pac-docs-badge]][wl82-pac-docs] | [![Build status][wl82-pac-build]][wl82-pac-ci] |

## Examples

The BSP builds on Julius Vitkauskas’s [`fm1-blink-rust` proof of concept][blink-origin].
His example demonstrated the timer-driven PLAY LED, the ST7789 display and a
return to USB download mode on a physical FM-1.

| Example | What to look or listen for |
| --- | --- |
| [`blink`](fm1/examples/blink.rs) | The PLAY LED turns on for half a second and off for half a second. |
| [`cpu1-probe`](fm1/README.md#cpu1-boot-probe) | Runs a Rust computation on the second core at boot and reports the result on PLAY. |
| [`display`](fm1/examples/display.rs) | Three vertical bars fill the screen in red, green and blue. |
| [`fft-smoke`](fm1/README.md#fft-hardware) | Check in-place real and complex FFT results and DMA guards. |
| [`graphics`](fm1/examples/graphics.rs) | RGB swatches with the label ST7789. Hold PLAY at startup for the framebuffer version of the card. |
| [`tone`](fm1/examples/tone.rs) | A quiet, continuous square wave at about 441 Hz. |
| [`copex-bench`](pi32v2/examples/copex-bench.rs) | Compare `libm`, compiler-rt, and inline COPEX math, then display the core number, interrupt configuration, and stack pointers. |
| [`dot-bench`](pi32v2/examples/dot-bench.rs) | Check 64-bit dot products and compare Rust and AC791N timings for six audio predictor lengths. |
| [`dsp-bench`](pi32v2/examples/dsp-bench.rs) | Check both lanes of five packed integer operations against portable Rust and compare their timings. |
| [`resample-bench`](fm1-audio/README.md#measuring-conversion-cost) | Compare stereo conversion with coefficients in flash or SRAM. |
| [`rticx-lamp-cal`](fm1-rticx/README.md#find-the-button-brightness-floor) | Adjust the minimum brightness of the function buttons during a fade or hold it steady. |
| [`ccm-check`](tools/ccm-check/) | Compare RustCrypto AES-CCM with software AES and the WL82 hardware engine. |
| [`sd-card`](fm1-fat32/README.md#microsd-card) | List and check a microSD card on the m-card adapter while drawing on the LCD. |
| [`usb-check`](tools/usb-check/) | Switch among MIDI with stereo recording and logs, a serial console, a read-only disk, and a powered OTG stick check with optional WAV recording. |
| [`usb-role`](tools/usb-check/#usb-role-detection) | Swap a powered FAT32 stick and a computer without rebooting. Read the root directory or answer Firmware Hub identity queries over USB MIDI. |
| [`usb-browser`](fm1-fat32/README.md#usb-browser) | Browse a FAT32 stick through a powered OTG adapter and view rekordbox ANLZ waveforms and beat grids. |
| [`usb-diagnostic`](fm1-fat32/README.md#usb-diagnostic) | Compare 512-byte and 4 KiB reads, inspect USB errors, and switch to the browser with HOME. |
| [`usb66-stress`](docs/usb-dma/usb66.md) | Compare data-only and whole-command IRQ reads, missed notifications and cancellation on expendable media. |
| [`usb-queue-stress`](docs/usb-dma/usb66q.md) | Check one queued successor, withdrawal at packet boundaries and the next read on expendable media. |

The blink, display and tone examples have been observed on an FM-1 running M-Bootloader
`2.4-395E6CC`. Start with the [firmware build and flashing instructions](fm1/README.md#build-and-flash).

For interrupt-driven applications, [`fm1-rticx`](fm1-rticx/) adds priority-based
hardware and async tasks, shared resources and a 100 Hz clock. Its examples
schedule the PLAY LED and button independently, and refill audio DMA while
repainting the LCD.

For development on a host, run `cargo test --workspace --all-features` with
Rust 1.95 or newer. Building firmware uses the community pi32v2 toolchain.
Downstream projects can cross-build with the [reusable GitHub Actions workflow](fm1/README.md#github-actions-ci).

The BSP uses the published `wl82-hal` and `wl82-pac` crates. To test local
driver changes in firmware, override both crates together with
`[patch.crates-io]` so the BSP and HAL share the same peripheral handles.

After changing local crate versions, run `./tools/update-lockfiles.sh` once.
It refreshes the workspace and standalone tools while keeping compatible
third-party dependencies pinned. Use `./tools/update-lockfiles.sh --locked`
to check for stale lockfiles without writing them.

Run `./tools/check-dependencies.sh` with `cargo-deny` installed to check
direct and transitive dependencies in every workspace. Use `wl82-pac`
for peripheral registers and `heapless` for fixed-capacity collections.
The [ban list](deny.toml) applies to optional features, build dependencies,
development dependencies, and target-specific dependencies.

The [USB OUT DMA investigation](docs/usb-dma/README.md) records the physical
FM-1 measurements, the receiver's safety requirements and how to reproduce them.

## License

Most crates use the [MIT License](fm1/LICENSE). See each crate’s `Cargo.toml`
for its SPDX expression and its README for attribution.
Julius Vitkauskas’s [blink example][blink-origin] is licensed under MIT-0.
The `fm1` BSP incorporates MPL-2.0 code from Felucca’s C headers and USB driver
and from the `fm1-base` piano touch library. See the [BSP license section](fm1/README.md#license)
for the upstream sources and credits.

The [CLI](fm1-cli/README.md#license) and [Bluetooth stack](fm1-bluetooth/README.md#license)
include components with separate terms. The [PAC](wl82-pac/README.md#license)
offers a choice of MIT or Apache-2.0.

[workspace-build]: https://github.com/fm1-rust/fm1-rust/actions/workflows/workspace.yml/badge.svg?branch=main&event=push
[workspace-ci]: https://github.com/fm1-rust/fm1-rust/actions/workflows/workspace.yml
[chat-image]: https://img.shields.io/badge/discord-join_chat-blue.svg
[chat-link]: https://discord.gg/2yUMXqcHpk
[fm1-version]: https://img.shields.io/crates/v/fm1?logo=rust
[fm1-crate]: https://crates.io/crates/fm1
[fm1-docs-badge]: https://docs.rs/fm1/badge.svg
[fm1-docs]: https://docs.rs/fm1/
[fm1-build]: https://github.com/fm1-rust/fm1-rust/actions/workflows/fm1.yml/badge.svg?branch=main&event=push
[fm1-ci]: https://github.com/fm1-rust/fm1-rust/actions/workflows/fm1.yml
[fm1-assets-version]: https://img.shields.io/crates/v/fm1-assets?logo=rust
[fm1-assets-crate]: https://crates.io/crates/fm1-assets
[fm1-assets-docs-badge]: https://docs.rs/fm1-assets/badge.svg
[fm1-assets-docs]: https://docs.rs/fm1-assets/
[fm1-assets-build]: https://github.com/fm1-rust/fm1-rust/actions/workflows/fm1-assets.yml/badge.svg?branch=main&event=push
[fm1-assets-ci]: https://github.com/fm1-rust/fm1-rust/actions/workflows/fm1-assets.yml
[fm1-audio-version]: https://img.shields.io/crates/v/fm1-audio?logo=rust
[fm1-audio-crate]: https://crates.io/crates/fm1-audio
[fm1-audio-docs-badge]: https://docs.rs/fm1-audio/badge.svg
[fm1-audio-docs]: https://docs.rs/fm1-audio/
[fm1-audio-build]: https://github.com/fm1-rust/fm1-rust/actions/workflows/fm1-audio.yml/badge.svg?branch=main&event=push
[fm1-audio-ci]: https://github.com/fm1-rust/fm1-rust/actions/workflows/fm1-audio.yml
[fm1-bluetooth-version]: https://img.shields.io/crates/v/fm1-bluetooth?logo=rust
[fm1-bluetooth-crate]: https://crates.io/crates/fm1-bluetooth
[fm1-bluetooth-docs-badge]: https://docs.rs/fm1-bluetooth/badge.svg
[fm1-bluetooth-docs]: https://docs.rs/fm1-bluetooth/
[fm1-bluetooth-build]: https://github.com/fm1-rust/fm1-rust/actions/workflows/fm1-bluetooth.yml/badge.svg?branch=main&event=push
[fm1-bluetooth-ci]: https://github.com/fm1-rust/fm1-rust/actions/workflows/fm1-bluetooth.yml
[fm1-controls-version]: https://img.shields.io/crates/v/fm1-controls?logo=rust
[fm1-controls-crate]: https://crates.io/crates/fm1-controls
[fm1-controls-docs-badge]: https://docs.rs/fm1-controls/badge.svg
[fm1-controls-docs]: https://docs.rs/fm1-controls/
[fm1-controls-build]: https://github.com/fm1-rust/fm1-rust/actions/workflows/fm1-controls.yml/badge.svg?branch=main&event=push
[fm1-controls-ci]: https://github.com/fm1-rust/fm1-rust/actions/workflows/fm1-controls.yml
[fm1-fat32-version]: https://img.shields.io/crates/v/fm1-fat32?logo=rust
[fm1-fat32-crate]: https://crates.io/crates/fm1-fat32
[fm1-fat32-docs-badge]: https://docs.rs/fm1-fat32/badge.svg
[fm1-fat32-docs]: https://docs.rs/fm1-fat32/
[fm1-fat32-build]: https://github.com/fm1-rust/fm1-rust/actions/workflows/fm1-fat32.yml/badge.svg?branch=main&event=push
[fm1-fat32-ci]: https://github.com/fm1-rust/fm1-rust/actions/workflows/fm1-fat32.yml
[fm1-graphics-version]: https://img.shields.io/crates/v/fm1-graphics?logo=rust
[fm1-graphics-crate]: https://crates.io/crates/fm1-graphics
[fm1-graphics-docs-badge]: https://docs.rs/fm1-graphics/badge.svg
[fm1-graphics-docs]: https://docs.rs/fm1-graphics/
[fm1-graphics-build]: https://github.com/fm1-rust/fm1-rust/actions/workflows/fm1-graphics.yml/badge.svg?branch=main&event=push
[fm1-graphics-ci]: https://github.com/fm1-rust/fm1-rust/actions/workflows/fm1-graphics.yml
[fm1-rticx-version]: https://img.shields.io/crates/v/fm1-rticx?logo=rust
[fm1-rticx-crate]: https://crates.io/crates/fm1-rticx
[fm1-rticx-docs-badge]: https://docs.rs/fm1-rticx/badge.svg
[fm1-rticx-docs]: https://docs.rs/fm1-rticx/
[fm1-rticx-build]: https://github.com/fm1-rust/fm1-rust/actions/workflows/fm1-rticx.yml/badge.svg?branch=main&event=push
[fm1-rticx-ci]: https://github.com/fm1-rust/fm1-rust/actions/workflows/fm1-rticx.yml
[example-tour]: fm1-rticx/README.md#example-tour
[wavegraph]: https://github.com/wavegraph-audio/wavegraph
[pi32v2-version]: https://img.shields.io/crates/v/pi32v2?logo=rust
[pi32v2-crate]: https://crates.io/crates/pi32v2
[pi32v2-docs-badge]: https://docs.rs/pi32v2/badge.svg
[pi32v2-docs]: https://docs.rs/pi32v2/
[pi32v2-build]: https://github.com/fm1-rust/fm1-rust/actions/workflows/pi32v2.yml/badge.svg?branch=main&event=push
[pi32v2-ci]: https://github.com/fm1-rust/fm1-rust/actions/workflows/pi32v2.yml
[rticx-pi32v2-version]: https://img.shields.io/crates/v/rticx-pi32v2?logo=rust
[rticx-pi32v2-crate]: https://crates.io/crates/rticx-pi32v2
[rticx-pi32v2-docs-badge]: https://docs.rs/rticx-pi32v2/badge.svg
[rticx-pi32v2-docs]: https://docs.rs/rticx-pi32v2/
[rticx-pi32v2-build]: https://github.com/fm1-rust/fm1-rust/actions/workflows/rticx-pi32v2.yml/badge.svg?branch=main&event=push
[rticx-pi32v2-ci]: https://github.com/fm1-rust/fm1-rust/actions/workflows/rticx-pi32v2.yml
[macro-version]: https://img.shields.io/crates/v/rticx-pi32v2-macro?logo=rust
[macro-crate]: https://crates.io/crates/rticx-pi32v2-macro
[macro-docs-badge]: https://docs.rs/rticx-pi32v2-macro/badge.svg
[macro-docs]: https://docs.rs/rticx-pi32v2-macro/
[macro-build]: https://github.com/fm1-rust/fm1-rust/actions/workflows/rticx-pi32v2-macro.yml/badge.svg?branch=main&event=push
[macro-ci]: https://github.com/fm1-rust/fm1-rust/actions/workflows/rticx-pi32v2-macro.yml
[blink-origin]: https://github.com/jvitkauskas/pi32v2-isa/tree/701a76faf103d1889d9bdf67987b872899c27257/examples/fm1-blink-rust

[fm1-cli-version]: https://img.shields.io/crates/v/fm1-cli?logo=rust
[fm1-cli-crate]: https://crates.io/crates/fm1-cli
[fm1-cli-docs-badge]: https://img.shields.io/badge/docs.rs-CLI%20guide-blue
[fm1-cli-docs]: https://docs.rs/crate/fm1-cli/latest
[fm1-cli-build]: https://github.com/fm1-rust/fm1-rust/actions/workflows/fm1-cli.yml/badge.svg?branch=main&event=push
[fm1-cli-ci]: https://github.com/fm1-rust/fm1-rust/actions/workflows/fm1-cli.yml

[fm1-usb-version]: https://img.shields.io/crates/v/fm1-usb?logo=rust
[fm1-usb-crate]: https://crates.io/crates/fm1-usb
[fm1-usb-docs-badge]: https://docs.rs/fm1-usb/badge.svg
[fm1-usb-docs]: https://docs.rs/fm1-usb/
[fm1-usb-build]: https://github.com/fm1-rust/fm1-rust/actions/workflows/fm1-usb.yml/badge.svg?branch=main&event=push
[fm1-usb-ci]: https://github.com/fm1-rust/fm1-rust/actions/workflows/fm1-usb.yml

[wl82-pac-version]: https://img.shields.io/crates/v/wl82-pac?logo=rust
[wl82-pac-crate]: https://crates.io/crates/wl82-pac
[wl82-pac-docs-badge]: https://docs.rs/wl82-pac/badge.svg
[wl82-pac-docs]: https://docs.rs/wl82-pac/
[wl82-pac-build]: https://github.com/fm1-rust/fm1-rust/actions/workflows/wl82-pac.yml/badge.svg?branch=main&event=push
[wl82-pac-ci]: https://github.com/fm1-rust/fm1-rust/actions/workflows/wl82-pac.yml

[wl82-hal-version]: https://img.shields.io/crates/v/wl82-hal?logo=rust
[wl82-hal-crate]: https://crates.io/crates/wl82-hal
[wl82-hal-docs-badge]: https://docs.rs/wl82-hal/badge.svg
[wl82-hal-docs]: https://docs.rs/wl82-hal/
[wl82-hal-build]: https://github.com/fm1-rust/fm1-rust/actions/workflows/wl82-hal.yml/badge.svg?branch=main&event=push
[wl82-hal-ci]: https://github.com/fm1-rust/fm1-rust/actions/workflows/wl82-hal.yml

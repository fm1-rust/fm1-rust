# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## 0.3.0 (2026-12-23)

### Added

- Use `fm1 package --high-assets` to include the high flash bank as a
  separate `res.bin` resource. This requires an M-Flasher build with
  [resource support](https://github.com/jvitkauskas/m-flasher/pull/90)
  and can replace stock sounds. By default the bank stays untouched.
- Verify the resource when running `fm1 unpack` on a package that includes
  one. The command still extracts only the application.

### Fixed

- Accept USB DMA window captures from the lower 256 KiB of SRAM when
  replaying diagnostics from firmware using the expanded SRAM layout.

## 0.2.3 (2026-12-01)

### Added

- Select a firmware package identity with `fm1 package --product-id`.
  The CLI accepts `FM-1_` followed by 3 to 8 decimal digits and rejects an
  override that conflicts with the firmware's embedded `FM1_PRODUCT_ID`.
  `fm1 unpack` reports the ID stored in the package.
- Build a two-stage Firmware Hub package with `fm1 package --firmware-hub <FELUCCA_BSP>`.
  The CLI uses the ID embedded in the linked ELF and builds the Felucca loader
  to fit the application, including XIP assets and any seeded storage.
  `fm1 unpack` verifies both package members and extracts the application.

### Changed

- Move `fm1 dma-probe`, `fm1 dma-stress`, and `fm1 dma-window` to
  `fm1 dma probe`, `fm1 dma stress`, and `fm1 dma window`.
- Set the minimum supported Rust version to 1.95.
- Update the crate's license metadata to cover the bundled Apache-2.0 boot
  area and MPL-2.0 loader changes. The CLI source is MIT-licensed.

## 0.2.1 (2026-11-30)

### Added

- Add `fm1 package <ELF>` to build emulator and M-Flasher images for firmware with XIP assets.
- Seed writable BSP storage slots from linked ELF sections with `fm1 package --storage-seed OWNER:SECTION`.
- Support ordinary BSP firmware with `fm1 package --app-only` and extract verified
  application bytes with `fm1 unpack`.
- Install with `--no-default-features` to use the packaging commands without
  USB or MIDI system libraries.
- Replay RXD3 reports with `fm1 dma-probe --replay` and saved Feather serial
  transcripts with `fm1 feather-replay`.

## 0.2.0 (2026-11-24)

### Added

- Add `fm1 dma-window` to capture, recover and replay the EP0/EP1 write-range experiments, including WND1 archives and WND3 destination checks in SRAM.
  Export one or more completed runs as a single JSON file with `--pack`, and pass the file to `--replay` for offline verification.

- Add the `fm1` host command. Use `fm1 log` for a firmware log snapshot or
  diagnostic trial history, and `fm1 timing` for the board's timing report.
- Add `fm1 dma-probe` and `fm1 dma-stress` to run EP1 OUT trials and save
  the evidence. Use `dma-stress --replay` to check saved captures offline.
- Require changed bytes in frozen SRAM before reporting a write for a
  nonempty RXD3 trial. A quiet control with an EP1 RX interrupt is
  inconclusive. A crossing of the historical 68-byte boundary is retained
  even when the host transfer reports an error.

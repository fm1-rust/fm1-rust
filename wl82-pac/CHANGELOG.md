# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## 0.3.1 (2026-12-25)

### Added

- Describe the shared FFT and vector engine control and descriptor
  address registers in the SVD and generated PAC.
- Add an owned `Aes` handle for the WL82 control register, write-only
  input ports, and read-only encryption and decryption result words.

## 0.3.0 (2026-12-19)

### Added

- Initial release of the partial WL82 (AC791N) register map, generated
  from the included SVD.
- Borrow register views from peripheral handles and access hardware with
  raw volatile loads and stores, without creating references to device memory.
- Require `unsafe` for all register writes, including `modify` and
  `from_modify`. Peripheral ownership alone cannot guarantee DMA buffer
  validity.
- Claim the mapped peripherals once per reset with `wl82_pac::take()`
  on pi32v2. `Peripherals::steal()` records the same atomic claim.
  On other targets, `take()` returns `None`.
- Allow new peripheral handles and interrupt sources in compatible
  releases with non-exhaustive `Peripherals` and `Interrupt` types.

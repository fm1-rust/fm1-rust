# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## 0.3.1 (2026-12-29)

### Added

- Expose whole-command reads and one queued successor on the USB
  adapter with the optional `usb-command` and `usb-queue` features.
- Add the read-only USB66 and USB66Q hardware stress example.

## 0.3.0 (2026-12-23)

### Added

- Initial release of the asynchronous FAT32 library for the FM-1.
  Browse directories and stream files from a powered USB drive.
  The default configuration is read-only.
- Enable experimental USB writes with `usb-write`. Applications must
  explicitly obtain a writable drive before mounting it.
- Enable experimental read-only microSD access with `m-card`. The
  adapter still needs hardware validation.

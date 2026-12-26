# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## 0.3.2 (2026-12-25)

### Added

- Prepare one AES-128 key and encrypt blocks through an exclusive,
  CPU-local handle. Stop using the engine on stale status or timeout.

## 0.3.1 (2026-12-21)

### Added

- Exchange full-duplex bytes, select a nonzero SPI1 clock divisor, and
  receive into a board-owned DMA buffer. Resume interrupt notifications
  without clearing a pending completion.

## 0.3.0 (2026-12-20)

### Added

- Initial release of the allocation-free, `no_std` WL82 (AC791N) drivers
  built on `wl82-pac` 0.3.0.
- Split GPIO banks into individual pins implementing the `embedded-hal`
  digital traits. Keep the board's synchronization policy on each pin.
- Use TIMER2 as an alarm, TIMER4 as a free-running crystal counter, and
  TIMER5 as a periodic interrupt source.
- Transmit bytes and DMA buffers with SPI1. The interrupt handler can
  mask the completion interrupt while the transmitter retains ownership
  of the DONE acknowledgement.
- Receive into a fixed UART1 DMA ring. Capture the byte count and
  watermark together, and restart with the original ring bounds.
- Stream stereo output with ALNK0. Check the active DMA half and pending
  events before and after each refill.

# FM-1 Bluetooth

[![Build status][ci-badge]][ci]
[![Project Chat][chat-image]][chat-link]

This `no_std` crate contains a Rust translation of the Bluetooth Low Energy
MIDI central and peripheral stack for the M-VAVE FM-1's WL82 radio. It
builds as a library. The stack is private and still uses unsafe code and
shared state. Its callbacks use the Rust ABI. Firmware must supply the
interrupt entry points, platform hooks, and MIDI queues.

The stack uses RustCrypto's [`aes`](https://crates.io/crates/aes) and
[`ccm`](https://crates.io/crates/ccm) without default features. Each
encrypted link shares one expanded AES-128 key between the two directions
and tracks their packet counters separately. The stack still implements
the BLE nonce, header mask, byte order, and LE Legacy Pairing procedures.

## Testing

Run `cargo test --locked -p fm1-bluetooth --all-features` on the host.
Tests live beside the code they exercise in `src/stack/`. For example,
the GATT tests simulate a peer through service discovery, subscription,
and MIDI exchange. The shared test harness in `simulation.rs` serializes
access to the single link and substitutes a radio, clock, and callbacks.

The host tests also exercise discovery and subscription with the ATT
codec from [TrouBLE](https://crates.io/crates/trouble-host). The MIDI
tests send packets in both directions between this stack and
[`zmidi-ble`](https://crates.io/crates/zmidi-ble). They compare messages
and sender timestamps because running status and packet boundaries can
differ. Both reference codecs are host-only test dependencies.

The tests cover selected cases from the [upstream suite][tests], including
packet primitives, cryptography, and MIDI encoding. Pairing, bond storage,
and radio timing still need separate integration and hardware testing.

## Source history

The immediate source for the BLE stack was [`fm1-base/bt/ble` at `a62027d`][ble].
The translation uses C2Rust 0.22.1 and includes no proprietary JieLi Bluetooth
library.

Henri David (hdavid) wrote the stack for **Optimist**. At Charles Vestal's
request, David [offered the Bluetooth sources and radio headers][offer]
under either GPL-3.0-only or MPL-2.0. Vestal imported those files from
Optimist `3274ce5` into two repositories under MPL-2.0.

## License

The crate's SPDX expression is `MPL-2.0 AND Apache-2.0`. See the
[`fm1-base` credits][credits] and [`felucca-bsp` notices][notice].

- [MPL-2.0][mpl] covers the BLE stack and radio headers, copyright (C)
  2026 Henri David, and platform code by Leo Kuroshita (Hügelton Instruments)
  and Charles Vestal, copyright (C) 2026. The dual-license offer applies
  to the specified files. Optimist as a whole remains GPL-3.0-only.
- [Apache-2.0][apache] covers the [startup table][table] and
  [calibration code][cal]. Optimist recorded and packed the radio writes
  from M-VAVE's FM-1 V15 firmware, copyright (c) 2026 Zhuhai Shengke / M-VAVE.
  The radio initialization and calibration originate in the JieLi AC79
  AIoT SDK, copyright (c) 2024-2026 Zhuhai Jieli Technology Co., Ltd.
  Charles Vestal rewrote the calibration in C, copyright (C) 2026.
  The Rust port translates the packed table and uses an unsigned right
  shift for a constant division by four in the calibration data.

[ci-badge]: https://github.com/fm1-rust/fm1-rust/actions/workflows/fm1-bluetooth.yml/badge.svg?branch=main&event=push
[ci]: https://github.com/fm1-rust/fm1-rust/actions/workflows/fm1-bluetooth.yml
[chat-image]: https://img.shields.io/badge/discord-join_chat-blue.svg
[chat-link]: https://discord.gg/2yUMXqcHpk
[ble]: https://github.com/charlesvestal/fm1-base/tree/a62027dd80f663e1bec8e22662c8343872d76cb8/bt/ble
[tests]: https://github.com/charlesvestal/fm1-base/tree/a62027dd80f663e1bec8e22662c8343872d76cb8/tests/bt
[offer]: https://github.com/w0ts/optimist/commit/3274ce561fcf95c77fecdb1cbb6b838d1fbe7ee3
[credits]: https://github.com/charlesvestal/fm1-base/blob/a62027dd80f663e1bec8e22662c8343872d76cb8/LICENSING.md#L37-L39
[notice]: https://github.com/hugelton/felucca-bsp/blob/135fe4ba3ae1c7988a0c95e41eda4cf22d556844/NOTICE#L72-L84
[table]: https://github.com/hugelton/felucca-bsp/blob/135fe4ba3ae1c7988a0c95e41eda4cf22d556844/chip/ble_rf_tables_v15.h
[cal]: https://github.com/hugelton/felucca-bsp/blob/135fe4ba3ae1c7988a0c95e41eda4cf22d556844/chip/fm1_rf_cal.h
[mpl]: https://www.mozilla.org/MPL/2.0/
[apache]: https://www.apache.org/licenses/LICENSE-2.0

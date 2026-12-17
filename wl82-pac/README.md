# wl82-pac

A partial, community-maintained peripheral access crate for the JieLi WL82
(AC791N) in the M-VAVE FM-1. It covers 16 Bluetooth LE baseband registers
at `0x28000` and two random source words at `0x13b00`. Firmware builds
use the checked-in Rust code and depend only on `vcell`.

## Ownership

On pi32v2, `wl82_pac::take()` gives the first caller a `Peripherals` value
with separate `baseband` and `rng` handles. Dropping them leaves the claim
in place until reset. On other architectures `take()` returns `None`.
A single atomic flag arbitrates the claim without requiring a firmware
critical-section implementation. The generated `Peripherals::take` is
disabled so there is only one safe way to acquire the handles.

If using the FM-1 BSP, let it claim the peripherals. The BSP manages CPU
affinity, interrupt exclusion, and ordering between register accesses.
Reading a column, for instance, requires a synchronization instruction
between writing `COLCMD` and reading `COLRES`. Acquiring a PAC handle
alone does not enforce those sequences. Unsafe `steal` calls bypass the
atomic claim and must exclude all competing access.

## Register evidence

The [SVD](wl82.svd) is hand-written. [Optimist's hardware notes][facts]
(sections 1, 2.1, and 2.3) describe the observed addresses and operations.
The baseband names follow [Felucca's radio header][radio]. Access modes
reflect the [FM-1 driver's register operations][driver].

The [JieLi SDK header][rand] defines the RNG as two read-only 32-bit
words, `R64L` and `R64H`. It does not describe the BLE baseband in the
same detail. Check new definitions against the chip documentation, SDK
accesses, and known working firmware. Record disagreements here and add
an independent test for each corrected offset, width, or field.

- The command layout implies a four-bit operation and space for six link
  bits below the column index. These widths describe the encoding.
  The number of implemented links is unknown.
- The timing words `T0C`, `T10`, `T14`, `T18`, and `T34` appear as
  read/write in the notes. This map exposes only the writes the driver
  uses. It omits unverified reset values and the low-power registers.
- `IACK` is write-one-to-clear. Use a direct write of the desired mask.
  `G2EN` combines enables and acknowledgements, so preserving a bit read
  from this register can acknowledge an interrupt.

## Regeneration

From the repository root, edit `wl82-pac/wl82.svd` and run the following
commands with Rust and rustfmt installed.

```sh
cargo run --locked --manifest-path tools/wl82-pac-gen/Cargo.toml
cargo test --locked -p wl82-pac
```

The standalone generator pins `svd2rust` 0.37.1 and uses strict parsing,
target `none`, Rust 2024, and module output. Review the resulting
`src/generated.rs` diff alongside SVD changes. The host tests check layout,
claiming, and compile-time restrictions without touching hardware.

[facts]: https://github.com/w0ts/optimist/blob/3274ce561fcf95c77fecdb1cbb6b838d1fbe7ee3/docs/BLE-HW-FACTS.md#L22-L89
[radio]: https://github.com/hugelton/felucca-bsp/blob/135fe4ba3ae1c7988a0c95e41eda4cf22d556844/chip/fm1_ble.h#L22-L91
[rand]: https://github.com/msr002/fw-AC79_AIoT_SDK/blob/e30b1ee375d1f2993fc23bf92c8b99006a6e5f9d/include_lib/driver/cpu/wl82/asm/WL82.h#L778-L785
[driver]: https://github.com/fm1-rust/fm1-rust/blob/5cb745cb304160c63ffab1316a3c631c51382417/fm1/src/bluetooth/hardware/registers.rs

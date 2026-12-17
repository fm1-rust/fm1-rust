# wl82-pac

A partial, community-maintained peripheral access crate for the JieLi WL82
(AC791N) in the M-VAVE FM-1. It covers the BLE baseband, RNG, timers,
GPIO, SPI, UART, ALNK0, and the DMA and DCP blocks. Firmware builds use
the checked-in Rust code and depend only on `vcell`.

## Ownership

On pi32v2, `wl82_pac::take()` gives the first caller a `Peripherals` value
with an owned handle for each mapped peripheral. Dropping the handles leaves
the claim in place until reset. On other architectures `take()` returns `None`.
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

### Timers and GPIO

[WL82.h][wl82-addresses] defines each group as 64 four-byte slots.
The [six timers][wl82-timers] start at `0x10400` with a stride of
`0x100` bytes. The [eight GPIO ports][wl82-gpio] start at `0x50000`
with a stride of `0x40` bytes. The SDK specifies 32-bit read/write
registers throughout these blocks except for the read-only GPIO input
register, exposed as `in_()`. The [FM-1 BSP][wl82-bsp-gpio] corroborates
the first eight offsets for ports A, B, C, and H. The remaining port
addresses and `DIEH` come from the SDK. The map makes no assumptions
about which pins are bonded out or available on the FM-1 board.

The [SDK timer example][wl82-timer-example] uses `CON` bits 4 through 7
as a divider selector. The [divider table][wl82-dividers] is nonmonotonic.
Bit 15 reports a pending interrupt. Writing one to bit 14 acknowledges
it. The [TIMER2 alarm][wl82-alarm] and [TIMER5 clock][wl82-clock] use
the same acknowledgement. The common layout follows the SDK. The BSP
exercises timers 2, 4, and 5. Counter limits and reset values are omitted.

The [SDK interrupt table][wl82-irqs] assigns sources 4 through 7 to
TIMER0 through TIMER3 and sources 62 and 63 to TIMER4 and TIMER5.
Source 14 belongs to the separate [port wakeup controller][wl82-wakeup],
so individual GPIO banks have no interrupt entries here.

[wl82-addresses]: https://github.com/msr002/fw-AC79_AIoT_SDK/blob/e30b1ee375d1f2993fc23bf92c8b99006a6e5f9d/include_lib/driver/cpu/wl82/asm/WL82.h#L12-L24
[wl82-timers]: https://github.com/msr002/fw-AC79_AIoT_SDK/blob/e30b1ee375d1f2993fc23bf92c8b99006a6e5f9d/include_lib/driver/cpu/wl82/asm/WL82.h#L385-L409
[wl82-gpio]: https://github.com/msr002/fw-AC79_AIoT_SDK/blob/e30b1ee375d1f2993fc23bf92c8b99006a6e5f9d/include_lib/driver/cpu/wl82/asm/WL82.h#L251-L285
[wl82-bsp-gpio]: https://github.com/fm1-rust/fm1-rust/blob/5cb745cb304160c63ffab1316a3c631c51382417/fm1/src/registers.rs#L22-L33
[wl82-timer-example]: https://github.com/msr002/fw-AC79_AIoT_SDK/blob/e30b1ee375d1f2993fc23bf92c8b99006a6e5f9d/apps/common/example/peripheral/timer/test1.c#L55-L78
[wl82-dividers]: https://github.com/msr002/fw-AC79_AIoT_SDK/blob/e30b1ee375d1f2993fc23bf92c8b99006a6e5f9d/apps/common/example/peripheral/timer/test2.c#L57-L75
[wl82-alarm]: https://github.com/fm1-rust/fm1-rust/blob/5cb745cb304160c63ffab1316a3c631c51382417/fm1/src/time/alarm.rs#L4-L39
[wl82-clock]: https://github.com/fm1-rust/fm1-rust/blob/5cb745cb304160c63ffab1316a3c631c51382417/fm1/src/time.rs#L12-L46
[wl82-irqs]: https://github.com/msr002/fw-AC79_AIoT_SDK/blob/e30b1ee375d1f2993fc23bf92c8b99006a6e5f9d/include_lib/driver/cpu/wl82/asm/hwi.h#L42-L109
[wl82-wakeup]: https://github.com/msr002/fw-AC79_AIoT_SDK/blob/e30b1ee375d1f2993fc23bf92c8b99006a6e5f9d/cpu/wl82/port_waked_up.c#L110-L120

### DMA, serial ports, and audio

The [WL82 SDK header][wl82-slots] places registers in four-byte slots.
An address is the bus base plus `0x100 * group + 4 * index`. The register
width and access mode follow the SDK declarations. These describe software
accesses and do not establish reset values or every legal bus transaction.

- [DMA][wl82-dma] at `0x13f00` has five priority words and a three-word
  gap before `MSG`. The header gives no channel count or routing table.
  [DCP][wl82-dcp] at `0x41300` is a separate memory copy engine. The
  [USB copy path][bsp-dcp] requires exclusive use of DCP and its interrupt.
- [SPI0 through SPI3 and UART0 through UART2][wl82-serial] have their
  own DMA address and count registers. The [display][bsp-spi] uses SPI1.
  The SDK gives `CON0`, `CON1`, `BAUD`, and `HRXCNT` a 16-bit width on UART.
  The [TRS MIDI driver][bsp-uart] and its [capture routine][bsp-capture]
  use 32-bit transactions on UART1. Test the narrower accesses on hardware
  before switching that driver to the PAC.
- [ALNK0][wl82-alnk] has 16-bit `CON0`, `CON1`, and `LEN`, 8-bit `CON2`
  and `CON3`, and four 32-bit DMA buffer addresses. The [audio driver][bsp-alnk]
  calls `CON2` the status register and uses channel 3 for stereo output.

[wl82-slots]: https://github.com/msr002/fw-AC79_AIoT_SDK/blob/e30b1ee375d1f2993fc23bf92c8b99006a6e5f9d/include_lib/driver/cpu/wl82/asm/WL82.h#L12-L24
[wl82-dma]: https://github.com/msr002/fw-AC79_AIoT_SDK/blob/e30b1ee375d1f2993fc23bf92c8b99006a6e5f9d/include_lib/driver/cpu/wl82/asm/WL82.h#L823-L839
[wl82-dcp]: https://github.com/msr002/fw-AC79_AIoT_SDK/blob/e30b1ee375d1f2993fc23bf92c8b99006a6e5f9d/include_lib/driver/cpu/wl82/asm/WL82.h#L126-L133
[wl82-serial]: https://github.com/msr002/fw-AC79_AIoT_SDK/blob/e30b1ee375d1f2993fc23bf92c8b99006a6e5f9d/include_lib/driver/cpu/wl82/asm/WL82.h#L548-L591
[wl82-alnk]: https://github.com/msr002/fw-AC79_AIoT_SDK/blob/e30b1ee375d1f2993fc23bf92c8b99006a6e5f9d/include_lib/driver/cpu/wl82/asm/WL82.h#L664-L678
[bsp-dcp]: https://github.com/fm1-rust/fm1-rust/blob/5cb745cb304160c63ffab1316a3c631c51382417/fm1/src/usb_midi.rs#L161-L185
[bsp-spi]: https://github.com/fm1-rust/fm1-rust/blob/5cb745cb304160c63ffab1316a3c631c51382417/fm1/runtime/shim.c#L50-L54
[bsp-uart]: https://github.com/fm1-rust/fm1-rust/blob/5cb745cb304160c63ffab1316a3c631c51382417/fm1/src/trs_midi.rs#L91-L99
[bsp-capture]: https://github.com/fm1-rust/fm1-rust/blob/5cb745cb304160c63ffab1316a3c631c51382417/fm1/runtime/trs_midi.c#L9-L39
[bsp-alnk]: https://github.com/fm1-rust/fm1-rust/blob/5cb745cb304160c63ffab1316a3c631c51382417/fm1/src/audio.rs#L163-L182

The [WL82 interrupt table][wl82-irqs] also names both BLE sources,
ALNK0, all four SPI controllers, all three UARTs, and the DMA copy
interrupt. Interrupt 48 belongs to the DCP copy path. The SDK lists
LDMA separately at 51. Its relationship to the DMA priority registers
has not been established here.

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

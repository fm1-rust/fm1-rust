# wl82-pac

[![crates.io][crate-badge]][crate]
[![docs.rs][docs-badge]][docs]
[![Build status][ci-badge]][ci]
[![Project Chat][chat-image]][chat-link]

A partial, community-maintained peripheral access crate for the JieLi WL82
(AC791N) in the M-VAVE FM-1. It covers the BLE baseband, RNG, timers,
clocks, pin routing, GPIO, SPI, UART, ALNK0, DMA, DCP, AES, and the FFT engine.
Firmware builds use the checked-in Rust code. The PAC has no external
dependencies.

`Peripherals` and `Interrupt` are non-exhaustive so the map can grow.
Use `..` in patterns such as `let Peripherals { timer4, timer5, .. } = p;`
and include a wildcard arm when matching interrupt sources.

## Ownership

On pi32v2, `wl82_pac::take()` gives the first caller a `Peripherals` value
with an owned handle for each mapped peripheral. Dropping the handles leaves
the claim in place until reset. On other architectures `take()` returns `None`.
A single atomic flag arbitrates the claim without requiring a firmware
critical-section implementation. The generator omits `Peripherals::take`
so there is only one safe way to acquire the handles.

If using the FM-1 BSP, let it claim the peripherals. The BSP manages CPU
affinity, interrupt exclusion, and ordering between register accesses.
Reading a column, for instance, requires a synchronization instruction
between writing `COLCMD` and reading `COLRES`. Acquiring a PAC handle
alone does not enforce those sequences. `Peripherals::steal()` sets the
same flag even if the peripherals were already taken. Stealing an individual
peripheral leaves the flag unchanged. In either case the unsafe caller
must exclude conflicting use, including use through a safe claim.

Each handle is zero-sized. Its register block is an address descriptor
in ordinary Rust memory. Accessors borrow the handle and return register
views by value. Only the volatile load or store touches device memory.
`Timer2::ptr()`, for example, returns a byte pointer to the timer base.
Do not cast it to a `RegisterBlock` pointer. The descriptor has no device
layout.

## Register writes

Every method that writes a register requires `unsafe`. Building a value
with field setters checks its encoding. Only the driver knows whether
the hardware may act on that value now. Even a read-modify-write that
leaves every bit unchanged can issue a command.

For example, owning UART1 gives no guarantee that a receive buffer is
available. The FM-1 driver reserves a permanent ring, sets both bounds,
and enables reception last. A driver must protect the whole transfer
range until the hardware can no longer access it, even if the caller
forgets the receiver. Keep that responsibility inside a driver with a
safe interface.

## Register evidence

The [SVD](https://github.com/fm1-rust/fm1-rust/blob/main/wl82-pac/wl82.svd)
is hand-written. [Optimist's hardware notes][facts]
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

### Clock selection, pin routing, and UART reception

The SDK maps [CLOCK][wl82-clock-map] at `0x10000`. Its first word is
also called `JL_POWER.CON`, so the PAC exposes that register once as
`CLOCK.PWR_CON`. The gap at offset 4 is reserved. [IOMAP][wl82-iomap]
starts at `0x5101c`, after the USB I/O and wakeup registers in group
`0x10`. The BSP protects updates to shared words against preemption.

The [AC7911B datasheet][wl82-datasheet] (v1.4, Table 1-1, p. 6) lists
PH7 and PH8 on the same QFN48 pad, with `UART1_RXA` on PH7. The table
describes that package's pin functions. It does not specify register
encodings or establish the FM-1 wiring. The [FM-1 UART setup][felucca-uart]
routes PH8 through programmable input channel 1. JieLi's [UART guide][wl82-uart-guide]
describes fixed and remapped inputs. The [SDK CPU archive][wl82-cpu] contains
LLVM bitcode that independently explains the register values.

- In `spec_uart.c.o`, `uartx_select_clk_src` sets `CLK_CON1[11:10]` to 1
  for 48 MHz. The [driver enum][wl82-uart-clock] uses 2 for this choice.
- In `gpio.c.o`, `gpio_uart_rx_input` subtracts 71 from the [GPIO
  number][wl82-ph8] for PH0 through PH9. PH8 is `7 * 16 + 8 = 120`,
  so input channel 1 takes `120 - 71 = 49` in `IOMAP.CON2[13:8]`.
  UART1 selects that channel with `4 + 1 = 5` in `IOMAP.CON3[6:4]`.
  The SDK's `uartx_init` clears the whole UART1 nibble during remapping.
  The SVD leaves bit 7 unspecified.

In `spec_uart.c.o`, `uartx_isr` tests receive and timeout status before
latching the count with `RDC`, executing `csync`, acknowledging both events, and reading
`HRXCNT`. The [FM-1 driver][bsp-capture] polls the same events with
interrupts disabled. The two clear commands use a combined mask of
`0x1400` in both implementations. The individual clear-bit assignments
follow the [emulator's model][emu-uart]. They have not been tested
individually on the board. Acknowledgements and pending flags occupy
different bits. Write a complete command without replaying status bits.

To inspect the driver with the pi32v2 toolchain, run these commands in
the SDK's `cpu/wl82/liba` directory.

```sh
llvm-ar p cpu.a spec_uart.c.o | clang --target=pi32v2 -mcpu=ac791n -x ir -S -emit-llvm -o - -
llvm-ar p cpu.a gpio.c.o | clang --target=pi32v2 -mcpu=ac791n -x ir -S -emit-llvm -o - -
```

[wl82-clock-map]: https://github.com/msr002/fw-AC79_AIoT_SDK/blob/e30b1ee375d1f2993fc23bf92c8b99006a6e5f9d/include_lib/driver/cpu/wl82/asm/WL82.h#L339-L358
[wl82-iomap]: https://github.com/msr002/fw-AC79_AIoT_SDK/blob/e30b1ee375d1f2993fc23bf92c8b99006a6e5f9d/include_lib/driver/cpu/wl82/asm/WL82.h#L287-L320
[wl82-cpu]: https://github.com/msr002/fw-AC79_AIoT_SDK/blob/e30b1ee375d1f2993fc23bf92c8b99006a6e5f9d/cpu/wl82/liba/cpu.a
[wl82-uart-guide]: https://doc.zh-jieli.com/AC79/zh-cn/release_v1.0.3/module_example/peripherals/uart.html
[wl82-datasheet]: https://github.com/msr002/fw-AC79_AIoT_SDK/blob/e30b1ee375d1f2993fc23bf92c8b99006a6e5f9d/doc/datasheet/AC791N%E8%A7%84%E6%A0%BC%E4%B9%A6/datasheet/AC7911B_Datasheet_V1.4.pdf
[wl82-uart-clock]: https://github.com/msr002/fw-AC79_AIoT_SDK/blob/e30b1ee375d1f2993fc23bf92c8b99006a6e5f9d/include_lib/driver/device/uart.h#L25-L32
[wl82-ph8]: https://github.com/msr002/fw-AC79_AIoT_SDK/blob/e30b1ee375d1f2993fc23bf92c8b99006a6e5f9d/include_lib/driver/cpu/wl82/asm/gpio.h#L136
[felucca-uart]: https://github.com/hugelton/felucca-bsp/blob/fc4284018dc845895081c8f8e740cc207cf4b584/chip/fm1_uart.h#L15-L51
[emu-uart]: https://github.com/joakimeriksson/fm1-emu/blob/3e94cf0170479ca49b8d6a2228c84d41cfb4cf0f/crates/fm1-soc/src/periph.rs#L26-L32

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
  use 32-bit transactions on UART1. Preserve the distinction between the
  register width and the bus access width when migrating code to the PAC.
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

### FFT and vector engine

The [WL82 core register header][fft-map] places group 4 at
`0x01ee0000 + 4 * 0x100 = 0x01ee0400`. The [SDK driver][fft-driver]
writes the internal SRAM descriptor address to `CADR`, starts work
through `CON`, polls bit 7, and writes bit 6 to clear completion.
The SDK declares both registers read/write. This map exposes only
the observed store for `CADR`. It omits reset values and the other
two slots. [FM-1 measurements][fft-measured] show that bit 0 reads
zero after completion. Both cores and both job types share this block.
Reserve the engine, descriptor, and buffers together until retirement.

[fft-map]: https://github.com/GizClaw/fw-AC791N_SDK/blob/eb04f1966cf2b7cbb72cbb54db906bcb293b5a4a/include_lib/driver/cpu/wl82/asm/csfr.h#L33-L91
[fft-driver]: https://github.com/GizClaw/fw-AC791N_SDK/blob/eb04f1966cf2b7cbb72cbb54db906bcb293b5a4a/apps/common/jl_math/jl_fft.c#L674-L698
[fft-measured]: https://github.com/joakimeriksson/fm1-emu/blob/80943d68cb508865701e057a755be468e51d8837/crates/fm1-soc/src/hwdsp.rs#L1-L12

### AES

The [WL82 SDK header][wl82-aes] places AES in high-speed bus group
`0x12` at `0x40000 + 0x100 * 0x12 = 0x41200`. All eleven registers
occupy 32-bit words. The [FM-1 key setup][fm1-key] and [block encryption
routine][fm1-aes] write successive words to the same `KEY` or `DATIN`
port. Each result word has its own address.

The PAC exposes `CON` for reads and writes, `DATIN` and `KEY` for writes,
and `ENCRES0..3` and `DECRES0..3` for reads. These access restrictions are
deliberately narrower than the SDK declarations. The FM-1 diagnostic
exercised AES-128 encryption only. The decryption registers follow the
header. Control bit fields and reset values remain unspecified.

[wl82-aes]: https://github.com/HQWYFHJQ/fw-AC79_AIoT_SDK/blob/0617f4cc09685332aaf1104893718291c54ee5bb/include_lib/driver/cpu/wl82/asm/WL82.h#L109-L124
[fm1-key]: https://github.com/AL-255/FM-1-RE/blob/ec832f281ca165a7d5e0722985f3acb1465046d5/analysis/raw-shards/shard_02037498_020395c6.txt#L1597-L1636
[fm1-aes]: https://github.com/AL-255/FM-1-RE/blob/ec832f281ca165a7d5e0722985f3acb1465046d5/analysis/raw-shards/shard_02037498_020395c6.txt#L1328-L1422

## Regeneration

From the repository root, edit `wl82-pac/wl82.svd` and run the following
commands with Rust and rustfmt installed.

```sh
cargo test --locked --manifest-path tools/wl82-pac-gen/Cargo.toml
cargo run --locked --manifest-path tools/wl82-pac-gen/Cargo.toml
cargo test --locked -p wl82-pac
```

The standalone generator pins a revision of
[`fm1-rust/svd2rust`](https://github.com/fm1-rust/svd2rust) and uses raw
access, strict parsing, target `none`, Rust 2024, and module output.
It checks array and cluster offsets before expansion, then verifies the
final address and alignment of each register. Whole peripherals may use
`derivedFrom`. Define registers and clusters explicitly because the
pinned generator can reuse a parent's Rust type despite a width override.

The generator adds `#[non_exhaustive]` to `Peripherals`
and `Interrupt` and marks all register stores unsafe. New `Reg` methods
require an explicit decision about their safety before regeneration.

Review the `src/generated.rs` diff alongside SVD changes. Update the
[register map test](https://github.com/fm1-rust/fm1-rust/blob/main/tools/wl82-pac-gen/tests/register_map.rs) when
adding registers. It checks each compiled accessor's address and access
width against the expanded SVD without touching hardware. The PAC tests
also check selected offsets against independent evidence, ownership, and
compile-time restrictions.

## License

Licensed under either the [MIT License][mit] or the
[Apache License, Version 2.0][apache], at your option.

[mit]: https://github.com/fm1-rust/fm1-rust/blob/main/wl82-pac/LICENSE-MIT
[apache]: https://github.com/fm1-rust/fm1-rust/blob/main/wl82-pac/LICENSE-APACHE
[crate-badge]: https://img.shields.io/crates/v/wl82-pac?logo=rust
[crate]: https://crates.io/crates/wl82-pac
[docs-badge]: https://docs.rs/wl82-pac/badge.svg
[docs]: https://docs.rs/wl82-pac/
[ci-badge]: https://github.com/fm1-rust/fm1-rust/actions/workflows/wl82-pac.yml/badge.svg?branch=main&event=push
[ci]: https://github.com/fm1-rust/fm1-rust/actions/workflows/wl82-pac.yml
[chat-image]: https://img.shields.io/badge/discord-join_chat-blue.svg
[chat-link]: https://discord.gg/2yUMXqcHpk
[facts]: https://github.com/w0ts/optimist/blob/3274ce561fcf95c77fecdb1cbb6b838d1fbe7ee3/docs/BLE-HW-FACTS.md#L22-L89
[radio]: https://github.com/hugelton/felucca-bsp/blob/135fe4ba3ae1c7988a0c95e41eda4cf22d556844/chip/fm1_ble.h#L22-L91
[rand]: https://github.com/msr002/fw-AC79_AIoT_SDK/blob/e30b1ee375d1f2993fc23bf92c8b99006a6e5f9d/include_lib/driver/cpu/wl82/asm/WL82.h#L778-L785
[driver]: https://github.com/fm1-rust/fm1-rust/blob/5cb745cb304160c63ffab1316a3c631c51382417/fm1/src/bluetooth/hardware/registers.rs

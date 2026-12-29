# pi32v2

[![crates.io](https://img.shields.io/crates/v/pi32v2?logo=rust)](https://crates.io/crates/pi32v2)
[![docs.rs](https://docs.rs/pi32v2/badge.svg)](https://docs.rs/pi32v2/)
[![Build status][ci-badge]][ci]
[![Project Chat][chat-image]][chat-link]

CPU instructions, register reads, and signal processing for JieLi pi32v2
cores. This `no_std` crate requires no allocator, board peripherals, or
interrupt runtime.

```toml
[dependencies]
pi32v2 = "0.3.2"
```

Host builds require Rust 1.95 or later and use portable Rust for integer
DSP and `libm` for math. The FM-1 benchmark commands run from the
[workspace root][workspace].

Starting with 0.3.2, use [pi32v2 Rust 1.101.0-1][rust-fork] or later for
COPEX on the AC791N. Remove `--cfg pi32v2_legacy_copex` from your build.
The compiler reports `target_feature = "copex"` for this CPU. Keep
`--cfg pi32v2_dsp` if you use the native integer DSP instructions.

## CPU instructions and registers

On pi32v2, `asm` exposes `nop`, `idle`, `csync`, and `ssync`. Set up a wake
source before using `idle`. A synchronization instruction alone cannot tell
you whether a DMA transfer has finished.

Use `register::cnum()` for the executing core number and `register::icfg()`
for its interrupt configuration. The `sp()`, `usp()`, and `ssp()` functions
sample the active, user, and supervisor stack pointers respectively. These
reads do not mask interrupts. Each value describes the instant of its read.
The CPU instructions and register reads are available only on the target.
See the [instruction reference][isa] and [CPU1 measurements][cpu1] for
the AC791N register conventions.

## Signed dot products

`pi32v2::dsp::wrapping_dot_i32` sums signed 32 x 32 products into one
64-bit accumulator, wrapping modulo 2^64. A lossless audio predictor can
retain the extra bit of a stereo difference channel and shift only after
summing every product. With `--cfg pi32v2_dsp` on AC791N, lengths 1 through
32 use instructions that read both words and advance both pointers with
each multiply.

Run `./fm1/scripts/build-example.sh dot-bench` for the FM-1 test. Each
row compares a Rust predictor with the two-memory-operand version (MEM2)
on the same 128 dependent predictions. The display shows the best of
eight passes in 24 MHz ticks. Lower is faster. Check for PASS before
comparing timings. PLAY returns to download mode.

One FM-1 run produced these timings. All six lengths passed.

| Taps | Rust (ticks) | MEM2 (ticks) |
| ---: | ---: | ---: |
| 4 | 218 | 310 |
| 6 | 270 | 396 |
| 8 | 322 | 481 |
| 10 | 382 | 566 |
| 12 | 459 | 652 |
| 32 | 3965 | 1539 |

The benchmark unrolls the Rust predictor through 12 taps so the compiler
can keep coefficients in registers. At 32 taps it uses a loop to save
code space. MEM2 wins against that loop. For other lengths, measure with
the predictor and compiler settings you plan to use.

## Two-lane integer DSP

`pi32v2::dsp` operates on pairs such as `[left, right]`. `mul_i16x2`
returns two exact signed 32-bit products. `saturating_mac_i16x2` and
`saturating_msub_i16x2` add or subtract those products from a pair of
32-bit accumulators. Each lane saturates independently on each call.
There is no implicit shift or rounding. Use `saturating_add_i32x2` and
`saturating_sub_i32x2` for pairs of 32-bit values.

Store signed pairs as `dsp::I16x2` to align every pair for a word load.
`saturating_dot_i16x2` multiplies two arrays of pairs, starting both sums
at zero and saturating each lane after each term. For a filter shared by
both lanes, `saturating_dot_i16x2_scalar` takes an array of `i16` weights.
For frequently reused weights, precompute each pair with `I16x2::splat`.
`saturating_dot_i16x2_rev` reads the second array backward, so the same
storage can also serve a reversed filter without changing the order
in which samples enter the sums.

The default implementation is portable Rust. For the AC791N, include
`--cfg pi32v2_dsp` in the target Rust flags to select packed instructions.
Set it only when both the processor and the execution environment support
these instructions. `dsp::USES_PACKED_INSTRUCTIONS` reports the selected
backend. This setting is independent of COPEX.

Run `./fm1/scripts/build-example.sh dsp-bench` to build the FM-1 check with
packed instructions enabled. Each row shows the best of eight passes over
128 pairs in 24 MHz timer ticks, including loads and stores. Each pass
times Rust and then packed arithmetic before comparing the outputs. A red
`ERR` gives the first mismatching pair's zero-based index. Press PLAY to exit.

## COPEX

`pi32v2::copex` provides approximate `f32` math with the CORDIC instruction
of the AC791N (WL82). Each core has its own CORDIC unit. Tasks, interrupt
handlers, and both cores can use the modes below without a lock.

On pi32v2 the module requires `target_feature = "copex"`, which
[pi32v2 Rust 1.101.0-1][rust-fork] or later enables for the CPUs `ac791n`
and `r3`. The `generic` CPU does not have it. Host builds provide the same
math API through `libm` for testing.

```rust
use pi32v2::copex::{exp2, sin_cos_pi, tanh};

/// One sample of a soft-clipped sine. `phase` runs from -1 to 1.
fn sample(phase: f32, octaves: f32) -> (f32, f32) {
    let gain = exp2(octaves);
    let (sin, cos) = sin_cos_pi(phase);
    (tanh(gain * sin), tanh(gain * cos))
}

let (left, right) = sample(0.5, 0.0);
assert!((left - 0.761_594_2).abs() < 1e-6);
assert!(right.abs() < 1e-6);
```

## Choosing a function

| Functions | Arguments | Error |
| --- | --- | --- |
| `copex` | The range in each function's documentation, without infinities or NaN | About 3e-7, absolute for results that pass through zero |
| [`copex::full`][full] | Any, with the special cases of C's math functions | About 1e-6 of the result |

The functions in `copex` compile to the instruction and a few others
inline. For an argument outside its range, a function returns the value at the
end of the range or a wrong number. The functions in `full` call the
compiler-rt of [pi32v2 LLVM 23.1.8-5][llvm] or later, which the `fm1` crate
links. Firmware without `fm1` must link `libclang_rt.builtins.a` to use them.

CPU cycles per call on an FM-1, for arguments from 0.3 to 1.5, with code and
data in SRAM and `opt-level = "s"`:

| Function | `libm` | `copex::full` | `copex` |
| --- | ---: | ---: | ---: |
| `sin` | 2474 | 39 | 19 |
| `cos` | 2506 | 35 | 19 |
| `tan` | 3610 | 42 | 23 |
| `exp` | 124 | 35 | 21 |
| `exp2` | 2398 | 42 | 23 |
| `ln` | 78 | 47 | 21 |
| `log2` | 90 | 56 | 23 |
| `powf` | 391 | 96 | 47 |
| `tanh` | 228 | 47 | 31 |
| `sqrt` | 181 | 35 | 19 |
| `hypot` | 935 | 45 | 32 |
| `atan2` | 218 | 73 | 34 |

Build [`copex-bench`][bench] with `./fm1/scripts/build-example.sh copex-bench`.
The LCD shows 24 MHz timer ticks for 256 calls, taking the best of eight
runs. A green row means both COPEX paths agreed with `libm` within
`1e-6 * max(1, abs(reference))` on every input in all eight runs. The last
rows show the core number and raw register values. Press PLAY to return
to M-Flasher.

`copex` is for signals, control curves, and graphics. Use `libm` where the last
bits matter. On other architectures, both sets of functions use `libm` within
the same limits, so that code can be tested on a host. The last bits differ
from the instruction's.

See the [measurements of the instruction][copex] for its other modes and its
behavior outside these ranges.

## License

Licensed under the [MIT License][mit].

### Contribution

Unless you explicitly state otherwise, you license contributions you
intentionally submit to this crate under the [MIT License][mit].

[mit]: https://github.com/fm1-rust/fm1-rust/blob/main/pi32v2/LICENSE
[workspace]: https://github.com/fm1-rust/fm1-rust
[full]: https://github.com/fm1-rust/fm1-rust/blob/main/pi32v2/src/copex/full.rs
[isa]: https://github.com/jvitkauskas/pi32v2-isa/blob/main/docs/ISA.md
[cpu1]: https://github.com/jvitkauskas/pi32v2-isa/blob/main/docs/CPU1.md
[bench]: https://github.com/fm1-rust/fm1-rust/blob/main/pi32v2/examples/copex-bench.rs
[ci-badge]: https://github.com/fm1-rust/fm1-rust/actions/workflows/pi32v2.yml/badge.svg?branch=main&event=push
[ci]: https://github.com/fm1-rust/fm1-rust/actions/workflows/pi32v2.yml
[chat-image]: https://img.shields.io/badge/discord-join_chat-blue.svg
[chat-link]: https://discord.gg/2yUMXqcHpk
[rust-fork]: https://github.com/tidelands/pi32v2-rust/releases/tag/pi32v2-1.101.0-1
[llvm]: https://github.com/jvitkauskas/pi32v2-llvm/releases/tag/pi32v2-23.1.8-5
[copex]: https://github.com/jvitkauskas/pi32v2-isa/blob/main/docs/COPEX.md

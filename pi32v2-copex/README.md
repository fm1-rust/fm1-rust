# pi32v2-copex

[![Build status][ci-badge]][ci]
[![Project Chat][chat-image]][chat-link]

Fast approximate `f32` math with `copex`, the CORDIC instruction of the
JieLi AC791N (WL82). The crate is `no_std` and allocation-free. Each CPU has
its own CORDIC unit. Tasks, interrupt handlers, and both cores can use it at
the same time without a lock.

```rust
use pi32v2_copex::{exp2, sin_cos_pi, tanh};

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
| Crate root | The range in each function's documentation, without infinities or NaN | About 3e-7, absolute for results that pass through zero |
| [`full`] | Any, with the special cases of C's math functions | About 1e-6 of the result |

The functions in the crate root compile to the instruction and a few others
inline. For an argument outside its range, a function returns the value at the
end of the range or a wrong number. The functions in `full` call the
compiler-rt of [pi32v2 LLVM 23.1.8-5][llvm] or later, which the `fm1` crate
links. Firmware without `fm1` must link `libclang_rt.builtins.a` to use them.

CPU cycles per call on an FM-1, for arguments from 0.3 to 1.5, with code and
data in SRAM and `opt-level = "s"`:

| Function | `libm` | `full` | Crate root |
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

[`copex-bench`](examples/copex-bench.rs) repeats the comparison and shows it on
the LCD. Build it with `./fm1/scripts/build-example.sh copex-bench`.

`copex` is for signals, control curves, and graphics. Use `libm` where the last
bits matter. On other architectures, both sets of functions use `libm` within
the same limits, so that code can be tested on a host. The last bits differ
from the instruction's.

See the [measurements of the instruction][copex] for its other modes and its
behavior outside these ranges.

[`full`]: https://github.com/fm1-rust/fm1-rust/blob/main/pi32v2-copex/src/full.rs
[ci-badge]: https://github.com/fm1-rust/fm1-rust/actions/workflows/pi32v2-copex.yml/badge.svg?branch=main&event=push
[ci]: https://github.com/fm1-rust/fm1-rust/actions/workflows/pi32v2-copex.yml
[chat-image]: https://img.shields.io/badge/discord-join_chat-blue.svg
[chat-link]: https://discord.gg/2yUMXqcHpk
[llvm]: https://github.com/jvitkauskas/pi32v2-llvm/releases/tag/pi32v2-23.1.8-5
[copex]: https://github.com/jvitkauskas/pi32v2-isa/blob/main/docs/COPEX.md

#![doc = include_str!("../README.md")]
#![no_std]
#![cfg_attr(target_arch = "pi32v2", feature(asm_experimental_arch))]

pub mod dsp;

// Include the hardware API in hosted rustdoc without providing fake CPU state.
#[cfg(any(target_arch = "pi32v2", doc))]
pub mod asm;

#[cfg(any(target_arch = "pi32v2", doc))]
pub mod register;

// Only the board build can assert COPEX support on older compilers. A Cargo
// feature would let another dependency enable the instruction for every CPU.
#[cfg(any(
    not(target_arch = "pi32v2"),
    target_feature = "copex",
    pi32v2_legacy_copex
))]
pub mod copex;

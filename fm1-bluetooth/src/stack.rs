// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Private BLE stack translated with C2Rust 0.22.1. See the crate README
//! for input revisions, licenses, and the origin of the WL82 radio code.
//!
//! The original stack owns a single link. CPU0 serializes the foreground
//! and radio interrupt paths. Host tests that use this state must also
//! serialize access. The MIDI codec and packet primitives use caller storage.

// Confine the remaining C2Rust lint exceptions to translated code.
#![allow(nonstandard_style, dead_code, unused_assignments, unused_variables)]
#![allow(unsafe_op_in_unsafe_fn)]
#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_lossless,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::undocumented_unsafe_blocks
)]
#![warn(clippy::unnecessary_cast)]

pub(crate) mod adapter;
mod att;
mod baseband;
mod calibration;
mod central;
mod crypto;
pub(crate) mod driver;
mod gatt;
mod host;
mod initiator;
mod link;
mod midi;
mod prim;
mod registers;
mod rf;
mod scan;
mod security;
mod tables;

/// What the central is waiting for during connection setup.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PairingStage {
    Features,
    Response,
    Confirm,
    Random,
    Encryption,
    Keys,
    Resume,
}

#[cfg(not(test))]
use driver as radio;
#[cfg(test)]
pub(crate) mod simulation;
#[cfg(test)]
use simulation as radio;

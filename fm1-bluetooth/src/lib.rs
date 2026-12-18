//! A Bluetooth Low Energy stack written entirely in safe, `no_std` Rust, with
//! a Rust implementation of the WL82 radio driver provided by the FM-1 BSP.
//!
//! The stack supports both BLE MIDI central and peripheral roles. Each [`Stack`]
//! owns one link. [`Stack::bind`] borrows a [`Radio`] to process packets and
//! events. The default `fm1` feature connects the stack to the BSP.
//! Host tests use the same state machines
//! with simulated radios. See the README for the sources translated from
//! [`fm1-base`](https://github.com/charlesvestal/fm1-base/tree/a62027dd80f663e1bec8e22662c8343872d76cb8/bt/ble).

#![no_std]
#![forbid(unsafe_code)]

#[cfg(test)]
extern crate alloc;

#[cfg(feature = "fm1")]
mod bsp;
#[cfg(feature = "fm1")]
pub use bsp::*;

#[cfg(feature = "hci")]
pub mod hci;
pub mod midi;
mod radio;
mod stack;

pub use midi::{EventPacket, Received};
pub use radio::{Connection, ConnectionUpdate, LinkEvent, Pairing, Peer, Radio, Role, Scan};
pub use stack::{CentralFailure, Encryption, PairingStage, Session, Stack};

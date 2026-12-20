//! Kani discovers integration tests but skips Cargo examples. Compile the
//! same modules with the example's development dependencies and host mixer.
#![cfg(all(kani, feature = "usb-log"))]

#[path = "../examples/rticx-cpu1-audio/mailbox.rs"]
mod mailbox;
#[path = "../examples/rticx-cpu1-audio/protocol.rs"]
mod protocol;

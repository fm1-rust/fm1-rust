//! Read-only FM-1 whole-command IRQ experiment. Use a qualified black
//! board and an externally powered, expendable drive with varied contents.
#![cfg_attr(target_os = "none", no_std)]
#![cfg_attr(target_os = "none", no_main)]
#![allow(missing_docs, reason = "RTICX generates public task types.")]

#[cfg(any(target_os = "none", test))]
#[path = "usb66-stress/check.rs"]
mod check;

#[cfg(target_os = "none")]
#[path = "usb66-stress/runtime.rs"]
mod runtime;

#[cfg(not(target_os = "none"))]
fn main() {}

//! Compare single and multi-sector USB reads, then inspect a FAT32 drive.
//!
//! Power the drive externally. SEL pauses, HOME switches to the browser,
//! and PLAY reconnects after a fault. See the USB host DMA requirements
//! on `UsbPort::into_storage_host` before using this bench example.
#![cfg_attr(target_os = "none", no_std)]
#![cfg_attr(target_os = "none", no_main)]
#![allow(missing_docs, reason = "RTICX generates public task types.")]

#[cfg(target_os = "none")]
const DIAGNOSTIC: bool = true;

#[cfg(target_os = "none")]
#[path = "usb-browser/runtime.rs"]
mod runtime;

#[cfg(test)]
#[path = "usb-browser/stress.rs"]
mod stress;

#[cfg(not(target_os = "none"))]
fn main() {}

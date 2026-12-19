//! Bench browser for a powered USB stick with a FAT32 volume.
//!
//! Turn SELECT, open with SEL, go back with HOME, or tap PLAY to remount.
//! Hold PLAY at boot or for two seconds while running to enter download mode.
//! Ordinary files show their size and first 32 bytes. Open a rekordbox ANLZ
//! DAT or EXT file directly to see any embedded waveform and beat records.
//! This firmware has the USB host DMA qualification requirements of
//! `UsbPort::into_storage_host`. Use only with a qualified setup.
#![cfg_attr(target_os = "none", no_std)]
#![cfg_attr(target_os = "none", no_main)]
#![allow(missing_docs, reason = "RTICX generates public task types.")]

#[cfg(target_os = "none")]
const DIAGNOSTIC: bool = false;

#[cfg(any(test, target_os = "none"))]
#[path = "usb-browser/runtime.rs"]
mod runtime;

#[cfg(not(target_os = "none"))]
fn main() {}

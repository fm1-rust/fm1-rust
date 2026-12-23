//! Stream panel events to a USB serial terminal on a black FM-1.
//!
//! Connect a data cable directly to a computer. On macOS, use
//! `ls /dev/cu.usbmodem*` to find the port and `screen /dev/cu.usbmodem1234 115200`
//! with the actual path. PLAY turns green when the terminal asserts DTR.
//! Play a chord, turn an encoder, or type in the terminal. The one-second
//! report includes the raw MASTER reading, received bytes, and queue drops.
//! Hold PLAY for two seconds to return to download mode, even with no host.
#![cfg_attr(target_os = "none", no_std)]
#![cfg_attr(target_os = "none", no_main)]

#[path = "usb/serial.rs"]
mod serial;

use fm1::{
    Board, enter_download_mode, entry,
    panel::Button,
    time::{Timers, cycles},
};
// CDC control requests use embassy-sync's critical-section mutex. Link the
// CPU0 implementation that saves and restores the previous interrupt mask.
#[cfg(target_os = "none")]
use rticx_pi32v2 as _;

entry!(serial);

fn serial(board: Board) -> ! {
    if fm1::identity::chip_id() != Some(0x6f01) {
        enter_download_mode();
    }
    let port = board.take_usb().expect("USB0 available");
    // SAFETY: this bench image assumes the trusted black FM-1 loader and
    // the DMA bounds, ordering, and retirement required by into_embassy for
    // all traffic, including EP2 IN reads confined to its 68-byte area. The
    // chip ID alone cannot prove these properties. Only CPU0 runs. Its
    // foreground owns USB0 and the idle copy engine, with both IRQs masked.
    // The loader must quiesce both engines before reusing SRAM on reset.
    let mut controller = unsafe { port.into_embassy() };
    let mut held_since = None;
    serial::run(&mut controller, &mut board.panel.into_controls(), |scan| {
        if !scan.is_down(Button::Play) {
            held_since = None;
            return false;
        }
        let now = cycles();
        now.wrapping_sub(*held_since.get_or_insert(now)) >= 2 * Timers::CRYSTAL_HZ
    });
    drop(controller);
    enter_download_mode();
}

#[cfg(target_os = "none")]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    loop {
        core::hint::spin_loop();
    }
}

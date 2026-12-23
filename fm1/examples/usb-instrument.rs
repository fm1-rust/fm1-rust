//! Black FM-1 USB device check. Connect directly to a computer.
//!
//! PLAY turns green when configured. Record the stereo input at 44.1 kHz
//! and listen for a low tone on the left and its octave on the right.
//! Use a dedicated MIDI track. Each new session sends All Notes Off on
//! channel 1, then the keys send notes 53 through 79 at velocity 100.
//! Start with MASTER down. It controls only the local monitor. The USB
//! tones stay fixed so a recording can reveal dropouts while you play
//! chords or run `fm1 log`. Press PLAY to return to download mode.
#![cfg_attr(target_os = "none", no_std)]
#![cfg_attr(target_os = "none", no_main)]

#[path = "usb/instrument.rs"]
mod instrument;

use fm1::{Board, enter_download_mode, entry, panel::Button, usb_midi::CaptureBuffer};

entry!(instrument);

fn instrument(board: Board) -> ! {
    if fm1::identity::chip_id() != Some(0x6f01) {
        enter_download_mode();
    }
    let port = board.take_usb().expect("USB0 available");
    // SAFETY: this bench image assumes the trusted black FM-1 loader and
    // USB0 confinement to permanent guarded RX and EP1/EP2/EP4 TX areas.
    // CPU0 owns USB0 and the idle copy engine with both IRQs masked, and
    // assumes bounded, ordered copies retired at DONE. The loader must
    // quiesce both engines before reclaiming SRAM. The chip ID alone
    // cannot establish these guarantees.
    let mut controller = unsafe { port.into_embassy() };
    {
        let mut audio = board
            .audio
            .into_stream_with_frames::<128>()
            .expect("DAC clock");
        instrument::run(
            &mut controller,
            &mut board.panel.into_controls(),
            &mut audio,
            &mut CaptureBuffer::new(),
            None,
            |scan| scan.pressed(Button::Play),
        );
    }
    // Drop the USB tasks and endpoints before detaching the controller.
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

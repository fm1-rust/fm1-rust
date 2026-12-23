//! A read-only USB drive for the black FM-1. Connect to a computer,
//! copy the files from FM1, eject the drive, and press PLAY for download.
//! This diagnostic never opens the board's flash storage.
#![cfg_attr(target_os = "none", no_std)]
#![cfg_attr(target_os = "none", no_main)]

#[path = "usb/export.rs"]
mod export;

use fm1::{Board, enter_download_mode, entry, power::SupplySetup, usb_midi::export::ExportVolume};
// Embassy MSC uses a critical section for the bulk reset flag.
#[cfg(target_os = "none")]
use rticx_pi32v2 as _;

entry!(export);

const INFO: &[u8] = b"FM-1 USB storage diagnostic\r\n\
    LOGS.TXT records the P33 supply setup result at boot.\r\n\
    PRESETS.BIN contains test data only. Bytes 00 through FF repeat four times.\r\n\
    Eject FM1 and press PLAY to return to download mode.\r\n";

fn export(mut board: Board) -> ! {
    if fm1::identity::chip_id() != Some(0x6f01) {
        enter_download_mode();
    }
    let log: &[u8] = match board.supply_setup {
        SupplySetup::Complete { attempts: 1 } => b"P33 setup completed on the first attempt.\r\n",
        SupplySetup::Complete { .. } => b"P33 setup completed after retry.\r\n",
        SupplySetup::Failed(_) => b"P33 setup failed after three attempts.\r\n",
        SupplySetup::Unavailable => b"P33 setup unavailable.\r\n",
    };
    let mut volume =
        ExportVolume::new(INFO, log, &export::SAMPLE).expect("fixed diagnostic files fit");
    let port = board.take_usb().expect("USB0 available");
    // SAFETY: This bench build assumes a trusted black FM-1 loader and
    // the DMA bounds (including EP2 and any compiled-in EP4), ordering,
    // and retirement required by into_embassy for all host traffic. The
    // chip ID alone cannot establish these. CPU0 alone runs, keeps both
    // IRQs masked, and owns USB0 and the initially idle copy engine. The
    // loader must quiesce both engines before reclaiming SRAM on reset.
    let mut controller = unsafe { port.into_embassy() };
    let ejected = export::run(&mut controller, &mut volume, || {
        board.panel.button().is_pressed()
    });
    // Futures and endpoints have gone away. Detach before loader handoff.
    drop(controller);
    if ejected {
        while !board.panel.button().is_pressed() {
            core::hint::spin_loop();
        }
    }
    enter_download_mode()
}

#[cfg(target_os = "none")]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    loop {
        core::hint::spin_loop();
    }
}

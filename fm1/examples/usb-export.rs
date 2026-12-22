//! A read-only USB drive for the black FM-1. Connect to a computer,
//! copy the files from FM1, eject the drive, and press PLAY for download.
//! This diagnostic never opens the board's flash storage.
#![cfg_attr(target_os = "none", no_std)]
#![cfg_attr(target_os = "none", no_main)]

use core::{
    pin::pin,
    task::{Context, Waker},
};
use embassy_usb::{Builder, Config, UsbVersion, class::msc::device as msc};
use fm1::{Board, enter_download_mode, entry, power::SupplySetup, usb_midi::export::ExportVolume};
// Embassy MSC uses a critical section for the bulk reset flag.
#[cfg(target_os = "none")]
use rticx_pi32v2 as _;

entry!(export);

const INFO: &[u8] = b"FM-1 USB storage diagnostic\r\n\
    LOGS.TXT records the P33 supply setup result at boot.\r\n\
    PRESETS.BIN contains test data only. Bytes 00 through FF repeat four times.\r\n\
    Eject FM1 and press PLAY to return to download mode.\r\n";

// Span two sectors so the host can check an entire multi-block read.
static SAMPLE: [u8; 1024] = {
    let mut bytes = [0; 1024];
    let mut i = 0;
    while i < bytes.len() {
        bytes[i] = i.to_le_bytes()[0];
        i += 1;
    }
    bytes
};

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
    let mut volume = ExportVolume::new(INFO, log, &SAMPLE).expect("fixed diagnostic files fit");
    let port = board.take_usb().expect("USB0 available");
    // SAFETY: This bench build assumes a trusted black FM-1 loader and
    // the DMA bounds (including EP2 and any compiled-in EP4), ordering,
    // and retirement required by into_embassy for all host traffic. The
    // chip ID alone cannot establish these. CPU0 alone runs, keeps both
    // IRQs masked, and owns USB0 and the initially idle copy engine. The
    // loader must quiesce both engines before reclaiming SRAM on reset.
    let mut controller = unsafe { port.into_embassy() };
    let ejected = {
        // A single interface advertises the class. No composite device or IAD.
        let mut config = Config::new(0x1209, 0x0001);
        config.manufacturer = Some("fm1-rust");
        config.product = Some("FM-1 USB Export");
        config.bcd_usb = UsbVersion::Two;
        config.max_packet_size_0 = 64;
        config.composite_with_iads = false;
        config.device_class = 0;
        config.device_sub_class = 0;
        config.device_protocol = 0;
        let mut descriptors = [0; 64];
        let mut bos = [0; 32];
        let mut control = [0; 64];
        let mut builder = Builder::new(
            controller.driver(),
            config,
            &mut descriptors,
            &mut bos,
            &mut [],
            &mut control,
        );
        let mut state = msc::State::new();
        let disk = msc::Config::new()
            .vendor_id("fm1-rust")
            .product_id("FM-1 Export")
            .product_revision_level("0001");
        let mut class = msc::MscClass::new(&mut builder, &mut state, disk);
        let mut usb = builder.build();
        let mut block = [0; 512];
        let mut bus = pin!(usb.run());
        let mut storage = pin!(class.run(&mut volume, &mut block));
        // Poll both tasks unconditionally on CPU0, including before enumeration.
        let mut cx = Context::from_waker(Waker::noop());
        loop {
            let _ = bus.as_mut().poll(&mut cx);
            if storage.as_mut().poll(&mut cx).is_ready() {
                break true;
            }
            if board.panel.button().is_pressed() {
                break false;
            }
        }
    };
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

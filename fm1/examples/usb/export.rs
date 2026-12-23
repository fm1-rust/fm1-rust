//! Shared read-only disk and eject handling.

#![forbid(unsafe_code)]

use core::{
    pin::pin,
    task::{Context, Waker},
};
use embassy_usb::{Builder, Config, UsbVersion, class::msc::device as msc};
use fm1::usb_midi::{embassy::Controller, export::ExportVolume};

// Span two sectors so the host can check an entire multi-block read.
pub static SAMPLE: [u8; 1024] = {
    let mut bytes = [0; 1024];
    let mut i = 0;
    while i < bytes.len() {
        bytes[i] = i.to_le_bytes()[0];
        i += 1;
    }
    bytes
};

// Return true after the host collects the final eject response.
pub fn run(
    controller: &mut Controller,
    volume: &mut ExportVolume<'_>,
    mut stop: impl FnMut() -> bool,
) -> bool {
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
    let mut storage = pin!(class.run(volume, &mut block));
    // Poll both tasks unconditionally on CPU0, including before enumeration.
    let mut cx = Context::from_waker(Waker::noop());
    loop {
        let _ = bus.as_mut().poll(&mut cx);
        if storage.as_mut().poll(&mut cx).is_ready() {
            break true;
        }
        if stop() {
            break false;
        }
    }
}

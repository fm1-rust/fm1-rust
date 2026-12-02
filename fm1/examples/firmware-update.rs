//! USB-MIDI Firmware Hub round-trip test on the measured 0x6f01 FM-1.
#![cfg_attr(target_os = "none", no_std)]
#![cfg_attr(target_os = "none", no_main)]

use fm1::{
    Board,
    display::{
        SpiClock,
        graphics::embedded_graphics::{
            mono_font::{MonoTextStyle, ascii::FONT_8X13},
            pixelcolor::Rgb565,
            prelude::*,
            primitives::Rectangle,
            text::{Baseline, Text},
        },
    },
    enter_download_mode, entry,
    usb_midi::{Identity, PacketBuffer, update::FirmwareUpdate},
};
entry!(run);

fn run(mut board: Board) -> ! {
    // SAFETY: CHIP_ID is a word-readable MMIO register on the FM-1.
    if unsafe { core::ptr::without_provenance::<u32>(0x10200).read_volatile() } != 0x6f01 {
        enter_download_mode();
    }
    let port = board.take_usb().expect("USB port");
    let mut flash = board.take_storage().expect("storage port");
    let mut lcd = board
        .display
        .init_mipidsi(SpiClock::Div1, &mut board.timers)
        .expect("LCD");
    lcd.clear(Rgb565::BLACK).expect("clear LCD");
    let mut line = |y, s: &str, color| {
        lcd.fill_solid(
            &Rectangle::new(Point::new(0, y), Size::new(240, 16)),
            Rgb565::BLACK,
        )
        .expect("clear row");
        Text::with_baseline(
            s,
            Point::new(8, y),
            MonoTextStyle::new(&FONT_8X13, color),
            Baseline::Top,
        )
        .draw(&mut lcd)
        .expect("text");
    };
    line(12, "FM-1 Update Test", Rgb565::WHITE);
    line(36, env!("FM1_PRODUCT_ID"), Rgb565::CYAN);
    line(84, "Waiting for USB", Rgb565::WHITE);
    line(208, "PLAY enters download mode", Rgb565::WHITE);
    let id = Identity {
        vendor_id: 0x1209,
        product_id: 1,
        manufacturer: "fm1-rust",
        product: "FM-1 Update Test",
    };
    // SAFETY: the measured USB0 and WL82 copy-engine profile used by the BSP
    // USB-audio example. Both engines are dedicated to this port through reset.
    let mut usb = unsafe { port.into_midi_with_dma_copy(id) };
    let mut service = FirmwareUpdate::new();
    let mut rx = PacketBuffer::default();
    let mut online = false;
    loop {
        usb.poll();
        let configured = usb.session().is_some();
        if online != configured {
            online = configured;
            if online {
                line(84, "USB-MIDI ready", Rgb565::GREEN);
            } else {
                line(84, "Waiting for USB", Rgb565::WHITE);
            }
        }
        let received = usb.receive(&mut rx);
        if service.service(&mut usb, received) {
            line(116, "Staging update loader", Rgb565::YELLOW);
            // SAFETY: the user authorizes the host by connecting this test
            // image. CPU0 is the only core, the synchronous LCD draw is done,
            // audio and other DMA are idle, and
            // the linker layout leaves the staging area and boot mailbox free.
            let error = unsafe { service.install(&mut usb, &mut flash, || {}) }.unwrap_err();
            line(
                116,
                match error {
                    -1 | -6 | -9 => "Update transfer failed",
                    -2 | -3 | -4 | -5 | -7 => "Package refused",
                    -8 | -10 | -11 | -12 | -14 => "Staging flash failed",
                    -13 => "Host did not confirm",
                    -15 => "Flash probe failed",
                    -16 => "USB session ended",
                    -17 => "CPU1 hold failed",
                    _ => "Update failed",
                },
                Rgb565::RED,
            );
        }
        if board.panel.button().is_pressed() {
            drop(usb);
            enter_download_mode();
        }
    }
}

#[cfg(target_os = "none")]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    loop {
        core::hint::spin_loop();
    }
}

//! Wait for either a powered FAT32 stick or a computer on a qualified
//! black FM-1. A root directory read or USB configuration confirms that
//! the selected role works with the attached peer.
//!
//! HOME rescans without resetting. PLAY returns to M-Flasher. Neither branch
//! writes the drive or stages firmware, even if a host requests an update.
#![cfg_attr(target_os = "none", no_std)]
#![cfg_attr(target_os = "none", no_main)]

use core::{fmt::Write, pin::pin, task::Poll};
use embassy_futures::poll_once;
use fm1::{
    Board,
    display::{
        SpiClock,
        graphics::{
            MipidsiDisplay,
            embedded_graphics::{
                mono_font::{MonoTextStyle, ascii::FONT_9X15_BOLD},
                pixelcolor::Rgb565,
                prelude::*,
                primitives::Rectangle,
                text::{Baseline, Text},
            },
        },
    },
    enter_download_mode, entry,
    panel::{Button, Controls, Leds},
    time::{Timers, cycles},
    usb::{Attachment, LineState, UsbPort, UsbProbe},
    usb_host::StorageHost,
    usb_midi::{EnumerationStage, Identity, PacketBuffer, update::FirmwareUpdate},
};
use fm1_fat32::{Volume, usb};
#[cfg(target_os = "none")]
use rticx_pi32v2 as _;

#[cfg(target_os = "none")]
#[path = "../../../fm1-fat32/examples/usb-browser/embassy_clock.rs"]
mod clock;

entry!(run);

enum Exit {
    Retry,
    Download,
}

struct Bench {
    lcd: MipidsiDisplay,
    panel: Controls,
    leds: Leds,
    last: u32,
    identity: FirmwareUpdate,
}

fn run(mut board: Board) -> ! {
    if fm1::identity::chip_id() != Some(0x6f01) {
        enter_download_mode();
    }
    let port = board.take_usb().expect("USB0");
    let mut lcd = board
        .display
        .init_mipidsi(SpiClock::Div1, &mut board.timers)
        .expect("LCD");
    lcd.clear(Rgb565::BLACK).expect("clear LCD");
    let mut leds = Leds::default();
    leds.set(Button::Home, true);
    leds.set(Button::Play, true);
    let mut bench = Bench {
        lcd,
        panel: board.panel.into_controls(),
        leds,
        last: cycles(),
        identity: FirmwareUpdate::new(),
    };
    bench.line(10, "FM-1   /   USB ROLE  R4", Rgb565::WHITE);
    bench.line(198, "HOME   Rescan USB", Rgb565::CYAN);
    bench.line(218, "PLAY   M-Flasher", Rgb565::CYAN);

    // Leave no active driver or detector behind when entering the loader.
    bench.check(port);
    enter_download_mode()
}

impl Bench {
    fn waiting(&mut self) {
        self.line(42, "Waiting for USB", Rgb565::YELLOW);
        self.line(74, "Connect a computer", Rgb565::WHITE);
        self.line(98, "or powered FAT32 stick.", Rgb565::WHITE);
        self.line(120, "", Rgb565::WHITE);
        self.line(172, "", Rgb565::WHITE);
    }

    fn check(&mut self, port: UsbPort) {
        self.waiting();
        let mut probe = port.probe();
        let mut shown = (false, None);
        loop {
            match self.exit() {
                Some(Exit::Download) => return,
                Some(Exit::Retry) => {
                    self.waiting();
                    probe = probe.into_port().probe();
                }
                None => {}
            }
            let event = probe.poll();
            // Overlay a detector fault only on the pad row. Recovery with
            // the same stick does not produce another mount or read result.
            let sample = (probe.is_unstable(), probe.lines());
            if shown != sample {
                shown = sample;
                if sample.0 {
                    self.line(150, "USB probe unstable", Rgb565::RED);
                } else {
                    self.lines(sample.1);
                }
            }
            match event {
                None | Some(Attachment::Unstable) => {}
                Some(Attachment::Detached) => self.waiting(),
                Some(Attachment::FullSpeed) => {
                    let Some(next) = self.host(probe.into_port()) else {
                        return;
                    };
                    probe = next;
                }
                Some(Attachment::HostPullDown) => {
                    let Some(port) = self.midi(probe.into_port()) else {
                        return;
                    };
                    self.waiting();
                    probe = port.probe();
                }
                Some(other) => {
                    self.waiting();
                    let reason = match other {
                        Attachment::LowSpeed => "Low speed unsupported",
                        _ => "Unknown attachment",
                    };
                    self.line(74, reason, Rgb565::RED);
                    self.line(98, "Check cable and power.", Rgb565::WHITE);
                }
            }
        }
    }

    // Freeze the detector sample when we leave the probe. PD is the
    // external D+ pull-down indication, meaningful with both lines low.
    fn lines(&mut self, sample: Option<LineState>) {
        let label = match sample {
            Some(s) => match (s.dp, s.dm, s.pull_down) {
                (false, false, false) => "D+ 0   D- 0   PD 0",
                (false, false, true) => "D+ 0   D- 0   PD 1",
                (true, false, _) => "D+ 1   D- 0",
                (false, true, _) => "D+ 0   D- 1",
                (true, true, _) => "D+ 1   D- 1",
            },
            None => "No pad sample",
        };
        self.line(150, label, Rgb565::WHITE);
    }

    fn host(&mut self, port: UsbPort) -> Option<UsbProbe> {
        self.line(172, "", Rgb565::WHITE);
        self.line(42, "HOST   /   D+ pull-up", Rgb565::CYAN);
        self.line(74, "Reading FAT32 root...", Rgb565::YELLOW);
        self.line(98, "One powered OTG stick", Rgb565::WHITE);
        self.line(120, "No hub. Read only.", Rgb565::WHITE);

        // SAFETY: Only CPU0 runs, USB0 interrupts stay masked, and the
        // probe left USB0 idle. This fixture requires a trusted stick and
        // loader, 2 KiB RX bounds including trailers, and TX reads limited
        // to EP0's shared 2 KiB or EP1's 68 bytes. CPU preparation is
        // exclusive, RX is exclusive after completion and SSYNC, and TX
        // retires before reuse in either direction. Reset must stop all
        // accesses even after cancellation.
        let mut host = unsafe { port.into_storage_host() };
        // The read future and all of its borrows must end before the
        // controller resets. Never carry a sector cache across attachments.
        let result = self.read(&mut host);
        let port = host.into_port();
        match result {
            Some(Exit::Download) => None,
            Some(Exit::Retry) => {
                self.waiting();
                Some(port.probe())
            }
            None => {
                // Watch for removal or a direct role change, even if the
                // read failed. Do not retry a bad drive on every poll.
                self.line(172, "Unplug to switch roles.", Rgb565::WHITE);
                Some(port.probe_after(Attachment::FullSpeed))
            }
        }
    }

    fn read(&mut self, host: &mut StorageHost) -> Option<Exit> {
        let mut read = pin!(read_root(host));
        let start = cycles();
        let result = loop {
            if let Some(exit) = self.exit() {
                return Some(exit);
            }
            // Poll the same operation through every wait. The 15 s budget
            // covers enumeration, LUN readiness, mounting, and the read.
            if cycles().wrapping_sub(start) >= 15 * Timers::CRYSTAL_HZ {
                break Err("Drive check timed out");
            }
            #[cfg(target_os = "none")]
            clock::on_interrupt();
            if let Poll::Ready(result) = poll_once(read.as_mut()) {
                break result;
            }
        };
        match result {
            Ok(message) => self.line(74, message, Rgb565::GREEN),
            Err(error) => self.line(74, error, Rgb565::RED),
        }
        None
    }

    fn midi(&mut self, port: UsbPort) -> Option<UsbPort> {
        self.line(172, "", Rgb565::WHITE);
        self.line(120, "", Rgb565::WHITE);
        self.line(42, "Checking for computer", Rgb565::YELLOW);
        self.line(74, "USB MIDI enumeration", Rgb565::WHITE);
        self.line(98, "", Rgb565::WHITE);
        let id = Identity {
            vendor_id: 0x1209,
            product_id: 1,
            manufacturer: "fm1-rust",
            product: "FM-1 USB Role",
        };
        // SAFETY: The probe used no DMA. CPU0 has exclusive use of USB0
        // and the idle WL82 copy engine with both IRQs masked. The fixture
        // assumes confinement to the permanent guarded 2 KiB RX and 68-byte
        // TX areas, private ordered 16/68-byte copies retired on fresh DONE
        // and SSYNC, and loader quiescence before SRAM reuse across reset.
        let mut usb = unsafe { port.into_midi_with_dma_copy(id) };

        // A charger can mimic a host's pull-down. Give an actual host
        // two seconds to configure MIDI, including after a bus reset.
        // Suspension leaves the configuration in place and has no deadline.
        let mut configuring = Some(cycles());
        let mut displayed_session = None;
        let mut rx = PacketBuffer::default();
        let mut shown = None;
        loop {
            match self.exit() {
                Some(Exit::Download) => return None,
                Some(Exit::Retry) => break,
                None => {}
            }
            if usb.poll_for_disconnect() {
                break;
            }

            // Deliberately keep the identity service across role changes
            // without an inactive poll. The first batch on a new session
            // must discard old requests. START can only change the display.
            let status = if let Some(session) = usb.session() {
                let received = usb.receive(&mut rx);
                let blocked = self.identity.service(&mut usb, received);
                if configuring.take().is_some() {
                    self.line(42, "DEVICE   /   Computer", Rgb565::CYAN);
                    #[cfg(target_os = "none")]
                    self.line(98, env!("FM1_PRODUCT_ID"), Rgb565::WHITE);
                    self.line(172, "Unplug to switch roles.", Rgb565::WHITE);
                }
                if displayed_session != Some(session) {
                    let mut label = heapless::String::<24>::new();
                    write!(label, "ID only   /   #{session:08X}").expect("23 characters");
                    self.line(120, &label, Rgb565::WHITE);
                    displayed_session = Some(session);
                }
                if blocked {
                    ("Update blocked", Rgb565::YELLOW)
                } else {
                    ("USB MIDI configured", Rgb565::GREEN)
                }
            } else if usb.status().stage == EnumerationStage::Suspended {
                ("USB MIDI suspended", Rgb565::YELLOW)
            } else {
                let now = cycles();
                let since = configuring.get_or_insert(now);
                if now.wrapping_sub(*since) >= 2 * Timers::CRYSTAL_HZ {
                    break;
                }
                ("USB MIDI enumeration", Rgb565::WHITE)
            };
            if shown != Some(status) {
                self.line(74, status.0, status.1);
                shown = Some(status);
            }
        }
        Some(usb.into_port())
    }

    fn exit(&mut self) -> Option<Exit> {
        let now = cycles();
        if now.wrapping_sub(self.last) < Timers::CRYSTAL_HZ / Controls::SCAN_HZ {
            return None;
        }
        self.last = now;
        let scan = self.panel.scan(&self.leds)?;
        if scan.pressed(Button::Play) {
            Some(Exit::Download)
        } else if scan.released(Button::Home) {
            Some(Exit::Retry)
        } else {
            None
        }
    }

    fn line(&mut self, y: i32, text: &str, color: Rgb565) {
        let at = Point::new(8, y);
        self.lcd
            .fill_solid(&Rectangle::new(at, Size::new(224, 16)), Rgb565::BLACK)
            .expect("clear line");
        Text::with_baseline(
            text,
            at,
            MonoTextStyle::new(&FONT_9X15_BOLD, color),
            Baseline::Top,
        )
        .draw(&mut self.lcd)
        .expect("draw line");
    }
}

/// Verify one directory read, including the end marker of an empty root.
/// The drive stays read-only throughout this single attachment.
async fn read_root(host: &mut StorageHost) -> Result<&'static str, &'static str> {
    let port = host.embassy_port().with_bulk_in_probe();
    let bus = usb::BusState::new();
    let device = usb::enumerate(&port, &bus)
        .await
        .map_err(|_| "USB enumeration failed")?;
    let drive = device.open().await.map_err(|_| "Cannot open LUN 0")?;
    let mut volume = Volume::mount(drive)
        .await
        .map_err(|_| "FAT32 mount failed")?;
    let mut root = volume.open_root();
    match volume.next_entry(&mut root).await {
        Ok(Some(_)) => Ok("FAT32 OK / entry read"),
        Ok(None) => Ok("FAT32 OK / empty root"),
        Err(_) => Err("Root read failed"),
    }
}

#[cfg(target_os = "none")]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    // Preserve quarantined USB buffers after a copy fault.
    loop {
        core::hint::spin_loop();
    }
}

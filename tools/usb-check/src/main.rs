//! Single-image USB bench for a qualified black FM-1.
//!
//! Keep one foreground owner for USB0. Rebuild the Embassy device only
//! after dropping the previous bus and class futures. Changing electrical
//! roles goes through reset so host and device never share a live session.
#![cfg_attr(target_os = "none", no_std)]
#![cfg_attr(target_os = "none", no_main)]

#[path = "../../../fm1/examples/usb/export.rs"]
mod export;
mod handoff;
#[path = "../../../fm1/examples/usb/instrument.rs"]
mod instrument;
mod screen;
#[path = "../../../fm1/examples/usb/serial.rs"]
mod serial;
mod stick;

use core::fmt::Write;
use fm1::{
    Board,
    audio::{Refill, RefillInterval, Stream},
    display::SpiClock,
    enter_download_mode, entry,
    panel::{Button, Controls, Leds, Scan},
    power::{ResetCause, SupplySetup},
    time::{Timers, cycles},
    usb_midi::{CaptureBuffer, export::ExportVolume},
};
use heapless::String;
#[cfg(target_os = "none")]
use rticx_pi32v2 as _;
use screen::Screen;

entry!(bench);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Mode {
    Instrument,
    Serial,
    Disk,
    Host,
    Download,
}

// Waiting for release prevents a held button from acting on two screens.
// A long PLAY press works even if no USB endpoint has been configured.
#[derive(Default)]
struct Exit {
    since: Option<u32>,
    download: bool,
}

impl Exit {
    fn sample(&mut self, play: bool, home: bool, now: u32) -> bool {
        if play {
            self.download |=
                now.wrapping_sub(*self.since.get_or_insert(now)) >= Timers::CRYSTAL_HZ * 2;
        } else {
            self.since = None;
        }
        self.download || home
    }

    fn stop(&mut self, scan: Scan) -> bool {
        self.sample(
            scan.is_down(Button::Play),
            scan.released(Button::Home),
            cycles(),
        )
    }
}

struct Scanner {
    last: u32,
    leds: Leds,
}

impl Scanner {
    fn new(buttons: &[Button]) -> Self {
        let mut leds = Leds::default();
        for &key in buttons {
            leds.set(key, true);
        }
        Self {
            last: cycles(),
            leds,
        }
    }

    fn poll(&mut self, panel: &mut Controls) -> Option<Scan> {
        let now = cycles();
        if now.wrapping_sub(self.last) < Timers::CRYSTAL_HZ / Controls::SCAN_HZ {
            return None;
        }
        self.last = now;
        panel.scan(&self.leds)
    }
}

// A button held at boot looks open for the first scan, since debouncing
// needs two closed sweeps. Wait for a full release interval before
// accepting a new disk request with an OTG adapter possibly still present.
#[derive(Default)]
struct DiskSelect(u8);

impl DiskSelect {
    fn sample(&mut self, down: bool, released: bool) -> bool {
        if self.0 == 8 {
            return released;
        }
        self.0 = if down { 0 } else { self.0 + 1 };
        false
    }
}

fn choose(panel: &mut Controls) -> Mode {
    let mut scanner = Scanner::new(&[Button::Sel, Button::Fx, Button::Save, Button::Rec]);
    let mut exit = Exit::default();
    let mut disk = DiskSelect::default();
    loop {
        if let Some(scan) = scanner.poll(panel) {
            exit.stop(scan);
            if exit.download {
                return Mode::Download;
            }
            if disk.sample(scan.is_down(Button::Save), scan.released(Button::Save)) {
                return Mode::Disk;
            }
            for (key, mode) in [
                (Button::Sel, Mode::Instrument),
                (Button::Fx, Mode::Serial),
                (Button::Rec, Mode::Host),
            ] {
                if scan.released(key) {
                    return mode;
                }
            }
        }
    }
}

#[derive(Default)]
struct Report {
    host: Option<handoff::Log>,
    music: Option<instrument::Stats>,
    serial: Option<serial::Stats>,
    ejected: u32,
}

impl Report {
    fn resume(handoff: &mut handoff::Handoff) -> (Self, bool) {
        let Some((log, disk)) = handoff.load() else {
            return (Self::default(), false);
        };
        (
            Self {
                host: Some(log),
                ..Self::default()
            },
            disk,
        )
    }

    fn log(&self, setup: SupplySetup, reset: ResetCause) -> String<2560> {
        let mut text = String::new();
        write!(text, "FM-1 USB check\r\nP33 {setup:?}\r\n").expect("boot fields");
        // This snapshot describes the boot exporting LOGS.TXT. A normal
        // host-to-device handoff intentionally requests a software reset.
        write!(
            text,
            "boot system={:#010x} p33={:?} watchdog={:?} software={:?}\r\n",
            reset.system,
            reset.p33,
            reset.watchdog(),
            reset.software()
        )
        .expect("bounded reset fields");
        if let Some(host) = &self.host {
            text.push_str(host)
                .expect("2 KiB reserved for the host report");
        }
        if let Some(m) = &self.music {
            write!(text, "Instrument configurations={} note_tx={} event_rx={} log_replies={}\r\nAudio fifo_frames={} late_dac={}\r\n",
                m.configured.get(), m.sent.get(), m.received.get(), m.logs.get(),
                m.frames.get(), m.late.get()).expect("six u32 counters");
        } else {
            text.push_str("Instrument not run\r\n").expect("fixed text");
        }
        if let Some(s) = &self.serial {
            write!(text, "{s}\r\n").expect("four CDC counters");
        } else {
            text.push_str("CDC not run\r\n").expect("fixed text");
        }
        write!(text, "Previous disk ejects={}\r\n", self.ejected).expect("one counter");
        text
    }
}

const INFO: &[u8] = b"FM-1 read-only USB check\r\n\
    LOGS.TXT includes device counters since boot and any OTG report\r\n\
    carried over from the last host session through a warm reset.\r\n\
    FIFO frames are accepted samples, not a host recording check.\r\n\
    PRESETS.BIN repeats 00 through FF four times.\r\n\
    Eject FM1 before returning to the menu.\r\n";

// Keep the single ALNK0 stream for later visits. Two consecutive
// releases cover both DMA halves. A gap could hit the same half twice.
// On failure the caller drops the stream instead of looping a stale tone.
fn silence(audio: &mut Stream<128>) -> bool {
    let start = cycles();
    let mut previous = false;
    for _ in 0..100_000 {
        let mut consecutive = false;
        let result = audio.try_write_with_interval(|interval| {
            consecutive = matches!(interval, RefillInterval::Elapsed(n) if n.get() == 1);
            &[[0; 2]; 128]
        });
        match result {
            Refill::Written if previous && consecutive => return true,
            Refill::WouldBlock => {}
            _ => previous = result == Refill::Written,
        }
        if cycles().wrapping_sub(start) >= Timers::CRYSTAL_HZ / 20 {
            break;
        }
    }
    false
}

fn bench(board: Board) -> ! {
    if fm1::identity::chip_id() != Some(0x6f01) {
        enter_download_mode();
    }
    let port = board.take_usb().expect("USB0");
    let mut power = board.take_power().expect("P33");
    let mut panel = board.panel.into_controls();
    let mut lcd = Screen::new(board.display.init_with_clock(SpiClock::Div1).expect("LCD"));
    // SAFETY: this diagnostic requires a trusted black FM-1 loader with
    // readable, initialized retention RAM above the stacks (stack.x).
    // CPU0 claims it once. CPU1 stays parked, no interrupt handler uses
    // this area, and every DMA buffer is in the application image.
    let mut handoff = unsafe { handoff::Handoff::claim() };
    let (mut report, show_disk) = Report::resume(&mut handoff);
    let mut mode = if show_disk {
        Mode::Disk
    } else {
        lcd.menu(&report, false, false);
        choose(&mut panel)
    };
    if mode == Mode::Download {
        enter_download_mode();
    }
    if mode == Mode::Host {
        if stick::run(port, board.audio, &mut panel, &mut lcd, &mut handoff) {
            enter_download_mode();
        }
        power.reboot();
    }

    // SAFETY: as in usb-instrument, this bench requires a trusted black
    // board and loader. The ID check cannot establish DMA confinement.
    // Assume guarded 2 KiB RX areas, 68-byte EP1/EP2 and 192-byte EP4 TX
    // bounds, ordered 16/68/184-byte copies retired on DONE, and loader
    // quiescence before SRAM reuse. Only CPU0 runs, owns USB0 and the idle
    // copy engine, and leaves both IRQs masked. No direct DMA mode runs.
    let mut controller = unsafe { port.into_embassy() };
    let mut fifo = CaptureBuffer::new();
    let mut port = Some(board.audio);
    let mut stream = None;
    loop {
        let mut exit = Exit::default();
        match mode {
            Mode::Instrument => {
                lcd.instrument();
                if let Some(audio) = port.take() {
                    stream = audio.into_stream_with_frames::<128>().ok();
                }
                if let Some(audio) = &mut stream {
                    report.music = Some(instrument::run(
                        &mut controller,
                        &mut panel,
                        audio,
                        &mut fifo,
                        report.host.as_ref().and_then(|s| s.lines().next()),
                        |s| exit.stop(s),
                    ));
                    if !silence(audio) {
                        stream = None;
                    }
                }
            }
            Mode::Serial => {
                lcd.serial();
                report.serial = Some(serial::run(&mut controller, &mut panel, |s| exit.stop(s)));
            }
            Mode::Disk => {
                lcd.disk();
                let log = report.log(board.supply_setup, power.reset_cause());
                let mut volume =
                    ExportVolume::new(INFO, log.as_bytes(), &export::SAMPLE).expect("small files");
                let mut scanner = Scanner::new(&[Button::Home]);
                if export::run(&mut controller, &mut volume, || {
                    scanner.poll(&mut panel).is_some_and(|scan| exit.stop(scan))
                }) {
                    report.ejected = report.ejected.saturating_add(1);
                }
            }
            Mode::Host | Mode::Download => break,
        }
        if exit.download {
            mode = Mode::Download;
            break;
        }
        // The dropped Bus has detached D+. Leave it low while choosing.
        // Drawing the LCD here keeps SPI transfers out of audio service.
        lcd.menu(&report, port.is_none() && stream.is_none(), true);
        mode = choose(&mut panel);
    }
    drop(stream);
    drop(controller);
    if mode == Mode::Host {
        // Reset before changing USB roles. The new menu requires another
        // explicit REC selection, and SEL confirms after swapping cables.
        power.reboot();
    }
    enter_download_mode()
}

#[cfg(target_os = "none")]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    // A copy fault quarantines the controller for the rest of this boot.
    loop {
        core::hint::spin_loop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn releasing_save_after_reset_cannot_start_device_mode() {
        let mut disk = DiskSelect::default();
        assert!(!disk.sample(false, false));
        assert!(!disk.sample(true, false));
        assert!(!disk.sample(false, true));
        for _ in 0..8 {
            assert!(!disk.sample(false, false));
        }
        assert!(!disk.sample(true, false));
        assert!(disk.sample(false, true));
    }

    #[test]
    fn home_returns_without_download_and_play_requires_continuous_hold() {
        let mut exit = Exit::default();
        let start = u32::MAX - 100;
        let end = start.wrapping_add(2 * Timers::CRYSTAL_HZ);
        assert!(!exit.sample(true, false, start));
        assert!(!exit.sample(true, false, end - 1));
        assert!(exit.sample(false, true, end));
        assert!(!exit.download);
        assert!(!exit.sample(true, false, start));
        assert!(exit.sample(true, false, end));
        assert!(exit.download);
    }

    #[test]
    fn export_freezes_the_last_visit_and_fits_maximum_counters() {
        use embassy_usb::class::msc::device::BlockDevice;
        let mut report = Report::default();
        let reset = ResetCause {
            system: 0,
            p33: Some(128),
        };
        let before = report.log(SupplySetup::Unavailable, reset);
        let music = instrument::Stats::default();
        for n in [
            &music.configured,
            &music.sent,
            &music.received,
            &music.logs,
            &music.frames,
            &music.late,
        ] {
            n.set(u32::MAX);
        }
        report.music = Some(music);
        report.serial = Some(serial::Stats {
            opens: u32::MAX,
            lines: u32::MAX,
            bytes: u32::MAX,
            lost: u32::MAX,
        });
        report.ejected = u32::MAX;
        let mut log = handoff::Log::try_from("HOST Write failed\n").unwrap();
        while log.len() < log.capacity() - 1 {
            log.push('x').unwrap();
        }
        log.push('\n').unwrap();
        // SAFETY: host builds use a fresh private array, never physical RAM.
        let mut mem = unsafe { handoff::Handoff::claim() };
        mem.save(&log, true);
        let (resumed, disk) = Report::resume(&mut mem);
        assert!(disk);
        assert!(!Report::resume(&mut mem).1);
        report.host = resumed.host;
        let after = report.log(SupplySetup::Complete { attempts: 3 }, reset);
        assert!(after.contains("watchdog=Some(false) software=Some(false)"));
        assert!(after.contains("HOST Write failed\n"));
        assert!(before.contains("Instrument not run"));
        assert!(after.contains("fifo_frames=4294967295"));
        assert!(after.ends_with("ejects=4294967295\r\n"));
        let mut volume = ExportVolume::new(INFO, after.as_bytes(), &export::SAMPLE).unwrap();
        assert!(volume.is_write_protected());
        // Read LOGS.TXT through the same FAT16 directory and block API
        // used by the Mac. Check every byte across sector boundaries.
        let mut sector = [0; 512];
        volume.read_blocks(0, &mut sector).unwrap();
        let word = |b: &[u8]| u32::from(u16::from_le_bytes([b[0], b[1]]));
        let root = word(&sector[14..]) + u32::from(sector[16]) * word(&sector[22..]);
        volume.read_blocks(root, &mut sector).unwrap();
        let entry = sector
            .as_chunks::<32>()
            .0
            .iter()
            .find(|s| &s[..11] == b"LOGS    TXT")
            .unwrap();
        assert_eq!(
            u32::from_le_bytes(entry[28..].try_into().unwrap()) as usize,
            after.len()
        );
        let first = root + 1 + word(&entry[26..]) - 2;
        let mut file = [0; 2560];
        volume.read_blocks(first, &mut file).unwrap();
        assert_eq!(&file[..after.len()], after.as_bytes());
    }
}

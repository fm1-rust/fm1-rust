//! Optional host check. Start only after explicit cable-swap confirmation.

use super::{Exit, Scanner, Screen};
mod capture;
mod media;
mod trace;

use capture::{Capture, Producer, Queue};
use core::{cell::Cell, pin::pin, task::Poll};
use embassy_futures::{poll_once, yield_now};
use fm1::{
    audio::AudioPort,
    panel::{Button, Controls},
    time::{Timers, cycles},
    usb::UsbPort,
    usb_host::{Error, Port, StorageHost},
};
use fm1_fat32::usb::{self, BusState};
pub(super) use media::Stats;
use media::{Plan, Result, State};
use static_cell::ConstStaticCell;
use trace::{Trace, Traced};

// At 128 stereo frames per block, 352 x 128 / 44100 is about 1.02 s.
// Leave room for the separate 32 KiB run and both CPU0 stacks.
pub(super) const FIFO_BLOCKS: usize = 352;

#[cfg(target_os = "none")]
#[path = "../../../fm1-fat32/examples/usb-browser/embassy_clock.rs"]
mod clock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Read,
    Confirm(State),
    Probe,
    CheckBlank,
    Prepare,
    Record,
    Verify,
}

impl Stage {
    // Store text only. The boot menu must never retry an interrupted
    // command or switch to USB device mode with a stick still connected.
    fn checkpoint(self, handoff: &mut crate::handoff::Handoff) {
        let message = match self {
            Self::Read => return,
            Self::Confirm(_) => "HOST interrupted at SAVE prompt\n",
            Self::Probe => "HOST interrupted in file probe\n",
            Self::CheckBlank => "HOST interrupted checking WAV\n",
            Self::Prepare => "HOST interrupted allocating WAV\n",
            Self::Record => "HOST interrupted recording WAV\n",
            Self::Verify => "HOST interrupted verifying WAV\n",
        };
        handoff.checkpoint(message);
    }
}

#[derive(Default)]
struct Arm {
    released: bool,
    start: Option<u32>,
    held: bool,
}

impl Arm {
    // Do not change USB state on a key-down scan. Consume the release
    // here so it cannot also request a restart or select the log disk.
    fn confirmed(&mut self, down: bool, now: u32) -> bool {
        if !down {
            self.released = true;
            self.start = None;
            return core::mem::take(&mut self.held);
        }
        if self.released
            && now.wrapping_sub(*self.start.get_or_insert(now)) >= 2 * Timers::CRYSTAL_HZ
        {
            self.held = true;
        }
        false
    }
}

#[derive(Clone, Copy)]
pub(super) enum Outcome {
    Root(u32),
    Recorded(u32),
    Checkpoint(u32),
    Recovered(u32),
    Verified(u32),
}

pub(super) fn description(result: Result<Outcome>) -> (&'static str, Option<u32>) {
    match result {
        Ok(Outcome::Root(n)) => ("FAT32 root OK", Some(n)),
        Ok(Outcome::Recorded(n)) => ("WAV write + verify OK", Some(n)),
        Ok(Outcome::Verified(n)) => ("Saved WAV verified", Some(n)),
        Ok(Outcome::Checkpoint(n)) => ("Checkpoint saved", Some(n)),
        Ok(Outcome::Recovered(n)) => ("WAV recovered", Some(n)),
        Err(msg) => (msg, None),
    }
}

async fn check(
    host: &mut StorageHost,
    stage: &Cell<Stage>,
    audio: &Capture<'_>,
    stats: &mut Stats,
    trace: &mut Trace,
) -> Result<Outcome> {
    loop {
        // An unattached cable is ordinary here. Each attempt needs a new
        // controller and address pool. Never resume a failed read.
        // On this stick the status IN can still be pending at 500 ms.
        // Observe that same request for up to two seconds total. Never
        // retry a WRITE(10) whose completion is uncertain.
        let port = host.embassy_port().with_bulk_in_probe();
        let bus = BusState::new();
        let device = match usb::enumerate(&port, &bus).await {
            Err(Error::Disconnected) => {
                // Give HOME and PLAY a turn even on an immediate error.
                embassy_futures::yield_now().await;
                continue;
            }
            Err(error) => {
                trace.driver = Some(error);
                trace.snapshot(&port);
                return Err("USB enumeration failed");
            }
            Ok(device) => device,
        };
        let result = exercise(&device, &port, stage, audio, stats, trace).await;
        trace.snapshot(&port);
        return result;
    }
}

async fn exercise(
    device: &usb::Device<'_, '_>,
    port: &Port<'_>,
    stage: &Cell<Stage>,
    audio: &Capture<'_>,
    stats: &mut Stats,
    trace: &mut Trace,
) -> Result<Outcome> {
    let mut drive = device.open().await.map_err(|error| {
        trace.driver = Some(error);
        "Cannot open LUN 0"
    })?;
    let blocks = drive.blocks();
    trace.capacity = blocks;
    let mut group = [[0; 512]; 8];
    trace
        .observe("read", 0, 8, drive.read(0, &mut group))
        .await
        .map_err(|_| "4 KiB read failed")?;
    let mut one = [[0; 512]; 1];
    for (lba, expected) in (0..8).zip(group.iter()) {
        trace
            .observe("read", lba, 1, drive.read(lba, &mut one))
            .await
            .map_err(|_| "512 B read failed")?;
        if &one[0] != expected {
            return Err("Sector comparison failed");
        }
    }
    let mut drive = Traced { disk: drive, trace };
    let state = media::inspect(&mut drive).await?;
    match state {
        State::ReadOnly => return Ok(Outcome::Root(blocks)),
        State::Complete(n) => return Ok(Outcome::Verified(n)),
        State::Fresh | State::Prepared | State::Pending(_) => {}
    }
    stage.set(Stage::Confirm(state));
    while matches!(stage.get(), Stage::Confirm(_)) {
        if port.disconnected().await {
            return Err("Stick disconnected");
        }
        yield_now().await;
    }

    // A fresh two-second hold is required for either action. The media
    // routines repeat the marker and file checks after confirmation.
    let mut drive = Traced {
        disk: drive.disk.into_writable(),
        trace: drive.trace,
    };
    if let State::Pending(n) = state {
        media::finish(&mut drive, n).await?;
        return Ok(Outcome::Recovered(n));
    }
    let plan = if state == State::Prepared {
        Plan::Prepared
    } else {
        media::probe(&mut drive).await?;
        stage.set(Stage::Prepare);
        yield_now().await;
        Plan::Allocate(media::SECTORS)
    };
    // The 32 KiB run belongs to this one host session. Keep it out of
    // the suspended FAT future and never hand it to the DMA controller.
    static RUN: ConstStaticCell<media::Run> = ConstStaticCell::new(media::Run::new());
    let n = media::record(&mut drive, stats, RUN.take(), plan, || {
        // The first receive on the empty queue yields to the foreground
        // to draw the recording screen before starting the DAC.
        stage.set(Stage::Record);
        audio.receive()
    })
    .await?;
    stage.set(Stage::Verify);
    yield_now().await;
    if n != media::SECTORS {
        if media::inspect(&mut drive).await? != State::Pending(n) {
            return Err("Checkpoint mismatch");
        }
        return Ok(Outcome::Checkpoint(n));
    }
    media::finish(&mut drive, n).await?;
    Ok(Outcome::Recorded(n))
}

pub fn run(
    port: UsbPort,
    audio: AudioPort,
    panel: &mut Controls,
    lcd: &mut Screen,
    handoff: &mut crate::handoff::Handoff,
) -> bool {
    let mut scanner = Scanner::new(&[Button::Sel, Button::Home]);
    let mut exit = Exit::default();
    lcd.confirm();
    loop {
        if let Some(scan) = scanner.poll(panel) {
            if exit.stop(scan) {
                return exit.download;
            }
            if scan.released(Button::Sel) {
                break;
            }
        }
    }
    lcd.waiting();
    static FIFO: ConstStaticCell<Queue> = ConstStaticCell::new(Queue::new());
    let capture = Capture::new(FIFO.take());
    let stage = Cell::new(Stage::Read);
    let mut arm = Arm::default();
    let mut stats = Stats::default();
    let mut trace = Trace::default();
    let (result, produced) = {
        let mut producer = Producer::new(audio);
        // SAFETY: this requires the same qualified black FM-1 and powered
        // stick as usb-browser. Assume 2 KiB RX bounds including trailers,
        // 68-byte TX bounds, RX ownership from completion and SSYNC to
        // release, TX retirement before reuse, and quiescence on reset.
        // Only CPU0 runs, with USB IRQs masked. No device mode was started.
        let mut host = unsafe { port.into_storage_host() };
        let mut test = pin!(check(&mut host, &stage, &capture, &mut stats, &mut trace));
        let mut showing = Stage::Read;
        loop {
            // Poll both timer queue and I/O from the foreground. No work
            // depends on the noop waker or a reply from the drive.
            #[cfg(target_os = "none")]
            clock::on_interrupt();
            if stage.get() == Stage::Record {
                producer.service(&capture);
            }
            if let Poll::Ready(result) = poll_once(test.as_mut()) {
                break (result, producer.count);
            }
            if showing != stage.get() {
                showing = stage.get();
                showing.checkpoint(handoff);
                match showing {
                    Stage::Confirm(state) => lcd.arm(match state {
                        State::Pending(_) => "Finish verified WAV?",
                        State::Prepared => "Fill blank WAV?",
                        _ => "Write ~2 MiB WAV?",
                    }),
                    Stage::Probe => lcd.busy("Testing file writes"),
                    Stage::CheckBlank => lcd.busy("Checking blank WAV"),
                    Stage::Prepare => lcd.preparing(),
                    Stage::Record => lcd.recording(),
                    Stage::Verify => lcd.busy("Verifying PCM"),
                    Stage::Read => {}
                }
            }
            if let Some(scan) = scanner.poll(panel) {
                // Once writing starts never tear down a USB transfer for
                // a menu shortcut. FX requests a clean, resumable stop.
                let save = scan.is_down(Button::Save);
                if matches!(showing, Stage::Read | Stage::Confirm(_))
                    && !save
                    && arm.start.is_none()
                    && exit.stop(scan)
                {
                    handoff.clear();
                    return exit.download;
                }
                if let Stage::Confirm(state) = showing {
                    let held = arm.held;
                    if arm.confirmed(save, cycles()) {
                        let (next, message) = match state {
                            State::Fresh => (Stage::Probe, "Testing file writes"),
                            State::Prepared => (Stage::CheckBlank, "Checking blank WAV"),
                            State::Pending(_) => (Stage::Verify, "Checking recovery"),
                            _ => continue,
                        };
                        next.checkpoint(handoff);
                        lcd.busy(message);
                        stage.set(next);
                        showing = next;
                    } else if !held && arm.held {
                        handoff.checkpoint("HOST interrupted SAVE held\n");
                        lcd.busy("Release SAVE to start");
                    }
                }
                if showing == Stage::Record && scan.released(Button::Fx) && capture.peak.get() > 0 {
                    capture.stop.set(true);
                }
            }
        }
    };
    // Format only after the host and DAC have stopped. The SAVE hold
    // authorizing a write cannot also request a USB role change.
    let log = trace.log(result, stage.get(), &stats, &capture, produced);
    handoff.save(&log, false);
    lcd.result(result, capture.peak.get(), &stats);
    let mut scanner = Scanner::new(&[Button::Save, Button::Home]);
    let mut save_pressed = false;
    loop {
        if let Some(scan) = scanner.poll(panel) {
            if exit.stop(scan) {
                return exit.download;
            }
            save_pressed |= scan.pressed(Button::Save);
            if save_pressed && scan.released(Button::Save) {
                handoff.save(&log, true);
                return false;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn require_a_fresh_continuous_hold_even_across_timer_wrap() {
        let mut arm = Arm::default();
        assert!(!arm.confirmed(true, 0));
        assert!(!arm.confirmed(true, u32::MAX));
        assert!(!arm.confirmed(false, 0));
        assert!(!arm.confirmed(true, 1));
        assert!(!arm.confirmed(false, 2));
        let start = u32::MAX - 1;
        assert!(!arm.confirmed(true, start));
        assert!(!arm.confirmed(true, start.wrapping_add(Timers::CRYSTAL_HZ * 2 - 1)));
        assert!(!arm.confirmed(true, start.wrapping_add(Timers::CRYSTAL_HZ * 2)));
        assert!(arm.held);
        assert!(arm.confirmed(false, start.wrapping_add(Timers::CRYSTAL_HZ * 3)));
        assert!(!arm.confirmed(false, 0));
        assert!(!arm.held);
    }

    #[test]
    fn reset_at_each_write_stage_keeps_text_and_stays_in_the_menu() {
        // SAFETY: each host test owns a private simulated retention array.
        let mut mem = unsafe { crate::handoff::Handoff::claim() };
        for stage in [
            Stage::Confirm(State::Prepared),
            Stage::Probe,
            Stage::CheckBlank,
            Stage::Prepare,
            Stage::Record,
            Stage::Verify,
        ] {
            stage.checkpoint(&mut mem);
            let (report, disk) = crate::Report::resume(&mut mem);
            assert!(!disk);
            assert!(report.host.unwrap().starts_with("HOST interrupted "));
            assert!(mem.load().is_none());
        }
        Stage::Probe.checkpoint(&mut mem);
        mem.clear();
        assert!(mem.load().is_none());
    }
}

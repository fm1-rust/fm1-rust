//! Detect removal without treating a sleeping computer as an empty socket.
//!
//! During device operation our own D+ pull-up masks the passive probe.
//! The AC79 SDK tests the other line in its configured device state.
//! See WL82 cpu.a, otg.c.o, usb_hotplug_detect (SLAVE_MODE), and
//! usb.c.o, usb_g_dev_status, in the pinned SDK cited by the USB probe.

use super::{EnumerationStage, MidiDevice};
use crate::{
    registers::{clear, csync, read, set, with_interrupts_masked},
    time::{Timers, cycles},
    usb::{CON0, IO},
};

#[cfg(kani)]
mod proofs;

// GPIO 149 is USB0 D-. Select its weak pull-up, never an output driver.
// CON0[17:16] holds the single-ended D+ and D- observations.
const DMPU: u32 = 1 << 7;
const BOTH_HIGH: u32 = 3 << 16;

impl MidiDevice {
    /// Run one normal MIDI poll with experimental USB role detection.
    /// Call instead of [`Self::poll`] about every millisecond on CPU0.
    /// Keep TIMER4 running. Removal during suspend requires 100 ms of
    /// matching samples. A gap longer than 5 ms restarts that interval.
    /// Return true to end this session and call [`Self::into_port`] before
    /// probing again. A controller timeout also ends the current attempt.
    ///
    /// Bound every unconfigured attempt, including after bus reset or
    /// SET_CONFIGURATION(0). Until configuration, frame progress cannot
    /// detect an unplug that raises neither SUSPEND nor DISCONNECT.
    ///
    /// A suspended computer can stop sending frames indefinitely. Only
    /// while suspended, test whether the host still holds D- low. The weak
    /// bias and the observed levels need qualification on the actual board.
    /// Keep this check out of firmware installation and fixed-role drivers.
    ///
    /// # Panics
    /// Same DMA guard and packet checks as [`Self::poll`].
    pub fn poll_for_disconnect(&mut self) -> bool {
        self.poll();
        match self.status().stage {
            EnumerationStage::Disconnected | EnumerationStage::Retry => true,
            // The displayed stage retains the enumeration milestone until
            // configured. A bus can suspend at any of those milestones.
            _ if self.suspended => self.unplug.sample(),
            _ => false,
        }
    }
}

#[derive(Debug, Default)]
pub(super) enum Detector {
    #[default]
    Off,
    Waiting,
    High {
        since: u32,
        last: u32,
    },
}

impl Detector {
    pub(super) fn stop(&mut self) {
        if !matches!(self, Self::Off) {
            clear(IO, DMPU);
            csync();
            *self = Self::Off;
        }
    }

    fn sample(&mut self) -> bool {
        // The host's D- pull-down overcomes the weak bias during suspend.
        // With the cable out, both D+ and D- can rise. Allow at least one
        // poll for the line to settle before starting the debounce interval.
        if matches!(self, Self::Off) {
            set(IO, DMPU);
            csync();
            *self = Self::Waiting;
            return false;
        }
        let (pins, now) = with_interrupts_masked(|| (read(CON0), cycles()));
        if pins & BOTH_HIGH != BOTH_HIGH {
            *self = Self::Waiting;
            return false;
        }

        // As in the passive detector, require 100 ms of agreement. A gap
        // over 5 ms cannot establish that the lines stayed high throughout.
        if let Self::High { since, last } = self
            && now.wrapping_sub(*last) <= Timers::CRYSTAL_HZ / 200
        {
            *last = now;
            return now.wrapping_sub(*since) >= Timers::CRYSTAL_HZ / 10;
        }
        *self = Self::High {
            since: now,
            last: now,
        };
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Board, registers::write, usb::tests::USB, usb_midi::Identity};

    #[cfg(feature = "usb-embassy")]
    #[test]
    fn suspend_can_reveal_an_unplug_before_configuration() {
        use crate::{
            test_board::{usb_device as sie, with_chip},
            usb_midi::{controller as hw, fixtures},
        };

        let _usb = USB.lock().expect("exclusive port");
        let board = Board::init();
        // Exercise three SUSPEND paths without DISCONNECT. The last two
        // both report Addressed, reached by different control requests.
        for (address, deconfigure) in [(false, false), (true, false), (true, true)] {
            sie::start();
            let mut midi = fixtures::device(board.take_usb().expect("idle"));
            sie::set(0, hw::INTR_USB, hw::RESET);
            // One service pass reads TIMER4 repeatedly to time individual
            // register transactions. At 100 us per read the idle passes
            // fit within 5 ms, even through the real interrupt polling path.
            with_chip(|chip| chip.timer_step = Some(Timers::CRYSTAL_HZ / 10_000));
            assert!((0..300).any(|_| {
                assert!(!midi.poll_for_disconnect());
                midi.status().stage == EnumerationStage::Reset
            }));
            if address {
                fixtures::setup(&mut midi, [0, 5, 42, 0, 0, 0, 0, 0]);
                assert!(!midi.poll_for_disconnect());
                // The new address takes effect after the status IN.
                sie::set(0, hw::INTR_TX, 1);
                assert!(!midi.poll_for_disconnect());
            }
            if deconfigure {
                fixtures::setup(&mut midi, [0, 9, 1, 0, 0, 0, 0, 0]);
                assert!(!midi.poll_for_disconnect());
                assert!(midi.session().is_some());
                fixtures::setup(&mut midi, [0, 9, 0, 0, 0, 0, 0, 0]);
                assert!(!midi.poll_for_disconnect());
            }

            let stage = if address {
                EnumerationStage::Addressed
            } else {
                EnumerationStage::Reset
            };
            sie::set(0, hw::INTR_USB, hw::SUSPEND);
            assert!(!midi.poll_for_disconnect());
            assert_eq!(midi.status().stage, stage);
            assert_ne!(read(IO) & DMPU, 0);

            // The unplug releases D-. At least 100 ms of high samples
            // must pass through the detector before it signals removal.
            set(CON0, BOTH_HIGH);
            let start = cycles();
            assert!((0..150).any(|_| midi.poll_for_disconnect()));
            assert!(cycles().wrapping_sub(start) >= Timers::CRYSTAL_HZ / 10);
            assert_eq!(midi.status().stage, stage);
        }
    }

    #[test]
    fn suspend_and_brief_line_changes_do_not_end_the_session() {
        let _usb = USB.lock().expect("exclusive port");
        let mut detector = Detector::default();
        write(IO, 0x164c);
        write(CON0, 0x3d | (1 << 17));
        assert!(!detector.sample());
        assert_eq!(read(IO), 0x16cc);

        // The fixture advances TIMER4 by 1 ms per read. A sleeping host
        // continues to hold D- low past the initial enumeration timeout.
        for _ in 0..3000 {
            assert!(!detector.sample());
        }

        // One low sample or a gap of more than 5 ms invalidates a run.
        // Each new run needs 101 samples inclusive to span 100 ms.
        for gap in [false, true] {
            write(CON0, 0x3d | BOTH_HIGH);
            for _ in 0..100 {
                assert!(!detector.sample());
            }
            if gap {
                for _ in 0..5 {
                    let _ = cycles();
                }
            } else {
                write(CON0, 0x3d | (1 << 17));
                assert!(!detector.sample());
            }
        }
        for _ in 0..100 {
            assert!(!detector.sample());
        }
        assert!(detector.sample());
        detector.stop();
        assert_eq!(read(IO), 0x164c);
    }

    #[test]
    fn resume_reset_and_handoff_remove_the_temporary_bias() {
        let _usb = USB.lock().expect("exclusive port");
        let board = Board::init();
        let port = board.take_usb().expect("idle");
        let id = Identity {
            vendor_id: 0x1209,
            product_id: 1,
            manufacturer: "fm1-rust",
            product: "test",
        };
        // SAFETY: The host fixture has no DMA master. Only this test owns USB0.
        let mut midi = unsafe { port.assume_midi_dma() }.into_midi(id);
        write(IO, 0x164c);

        midi.suspend(true).expect("suspend");
        assert!(!midi.unplug.sample());
        assert_eq!(read(IO), 0x16cc);
        midi.suspend(false).expect("resume");
        assert_eq!(read(IO), 0x164c);

        midi.suspend(true).expect("suspend");
        assert!(!midi.unplug.sample());
        midi.bus_reset();
        assert_eq!(read(IO), 0x164c);

        midi.suspend(true).expect("suspend");
        assert!(!midi.unplug.sample());
        let port = midi.into_port();
        assert_eq!(read(IO), 0x0c);
        assert!(board.take_usb().is_none());
        drop(port);
        assert!(board.take_usb().is_some());
    }
}

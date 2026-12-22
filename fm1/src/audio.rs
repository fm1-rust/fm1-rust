// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Leo Kuroshita (@kurogedelic), Hügelton Instruments
// Copyright (C) 2026 Kerem Kilic (Ellic Studio)
// AC791N ALNK0 initialization ported from felucca-bsp/boards/fm1/fm1_audio.h.
//! Stereo I²S output on PC0, PC1, PC2 and PC6. The DMA cycles through
//! two SRAM halves. The default 256-frame half lasts about 5.8 ms.

use core::num::{NonZeroU16, NonZeroU32};
use wl82_hal::alnk::{Alnk0, Boundary, Setup, Tx};

#[cfg(kani)]
mod proofs;
mod timing;
use timing::Observation;

use crate::{
    gpio::AudioPins,
    registers::{self, DIE, DIR, OUT, PC, csync},
    time::{cycles, wait_cycles},
};

/// Default and maximum number of stereo frames in one DMA half.
pub const BLOCK_FRAMES: usize = 256;
/// A block of left/right signed Q23 samples. Values outside the range are saturated on copy.
pub type Block<const N: usize = BLOCK_FRAMES> = [[i32; 2]; N];
/// Nominal ALNK0 stereo frame rate in hertz as a numerator and denominator.
///
/// The stock clock uses 544 TIMER4 ticks per frame. At 24 MHz this gives
/// about 44,117.647 Hz. Keep the ratio for tuning and sample-based timing.
/// The rate measured against an external clock varies with the clocks' accuracy.
/// See the [FM-1 clock measurement](https://github.com/fm1-rust/fm1-rust/blob/main/docs/audio-clock/README.md).
pub const FRAME_RATE: (u32, u32) = (24_000_000, 544);

// Neither dropping nor forgetting a stream returns its storage. A pending
// DMA read can outlive the stop request, so reserve both halves until reset.
static mut DMA: [Block; 2] = [[[0; 2]; BLOCK_FRAMES]; 2];

// A 128-frame stereo stream needs 2 KiB for both halves. Capture firmware
// which only instantiates this size can discard the 4 KiB general buffer at
// link time. Other sizes still get the full allocation.
fn dma<const N: usize>() -> *mut Block<N> {
    #[cfg(feature = "usb-audio-capture")]
    if N == 128 {
        static mut SHORT: [Block<128>; 2] = [[[0; 2]; 128]; 2];
        return (&raw mut SHORT).cast();
    }
    (&raw mut DMA).cast()
}

fn pin(mask: u32, high: bool) {
    registers::set(PC + DIE, mask);
    registers::level(PC + OUT, mask, high);
    registers::clear(PC + DIR, mask);
}

/// ALNK0 and the four codec pins. Starting playback consumes the port.
///
/// ```compile_fail,E0382
/// fn twice(board: fm1::Board) {
///     let first = board.audio.into_stream();
///     drop(first);
///     let second = board.audio.into_stream();
/// }
/// ```
#[derive(Debug)]
pub struct AudioPort {
    port: Alnk0,
    pins: AudioPins,
}

/// Conditions under which the stream cannot start.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum StartError {
    /// The audio PLL has a configuration outside the FM-1's characterized stock settings.
    Clock,
    /// ALNK0 DMA is already running.
    Busy,
}

impl AudioPort {
    pub(crate) fn new(pins: AudioPins, #[cfg(fm1)] port: wl82_pac::Alnk0) -> Self {
        Self {
            pins,
            #[cfg(fm1)]
            port: Alnk0::new(port),
            #[cfg(not(fm1))]
            port: Alnk0::simulated(registers::read, registers::write),
        }
    }

    /// Consume the port and start both halves with silence.
    ///
    /// # Errors
    /// Returns the same errors as [`Self::into_stream_with_frames`].
    pub fn into_stream(self) -> Result<Stream, StartError> {
        self.into_stream_with_frames()
    }

    /// Start with `N` stereo frames per half (`1..=BLOCK_FRAMES`).
    /// Leave the CPU clock and shared PLL alone.
    ///
    /// # Errors
    /// Returns [`StartError::Busy`] if DMA is running, or [`StartError::Clock`]
    /// if the PLL settings differ from those used by the FM-1. Neither
    /// error changes the pins, registers, or contents of the DMA buffer.
    #[allow(
        clippy::cast_possible_truncation,
        reason = "At most 512 words per half."
    )]
    pub fn into_stream_with_frames<const N: usize>(self) -> Result<Stream<N>, StartError> {
        // Each frame has two 32-bit sample words. LEN counts one half,
        // while DMA alternates between two contiguous halves.
        let words = const {
            assert!(N > 0 && N <= BLOCK_FRAMES);
            NonZeroU16::new((N * 2) as u16).expect("a half has at least one stereo frame")
        };
        if self.port.is_running() {
            return Err(StartError::Busy);
        }
        if registers::read(0x119a0) != 0x4540_0203
            || registers::read(0x119a4) & 0x07ff_ffff != 0x0750_3026
        {
            return Err(StartError::Clock);
        }
        let dma = dma::<N>().cast::<i32>();
        for i in 0..const { N * 4 } {
            // SAFETY: RUN is clear. Both halves belong to this port and
            // contain 4*N initialized, aligned sample words in total.
            unsafe { dma.add(i).write_volatile(0) };
        }

        // PC6 carries I²S data. Match the zeroed DMA buffer before the
        // first clock edge, even if the previous firmware left PC6 high.
        // TIMER4 advances at 24,000 ticks/ms.
        let pins = self.pins;
        pin(pins.data.mask(), false);
        wait_cycles(5 * 24_000);
        let setup = |stage| match stage {
            Setup::Route => registers::clear(0x51030, 0xc0), // Port C.
            Setup::MasterClock => pin(pins.mclk.mask(), true),
            Setup::SerialClocks => {
                pin(pins.lrck.mask(), true);
                pin(pins.bclk.mask(), true);
            }
            Setup::ClockSource => registers::clear(0x10014, 0x0f00), // 44.1 kHz family.
            // The pin is already an output. Keep the GPIO latch low
            // until ALNK0 has started transmitting silence.
            Setup::Data => {}
        };
        // SAFETY: The exclusive, idle ALNK0 has the stock PLL and this
        // board's clock and pin sequence. The two initialized SRAM halves
        // fit in the 32-bit bus range. CSYNC orders the writes before RUN.
        // DMA only reads. CPU0 writes aligned words and never lends either
        // half to the application, even on a late refill, drop, or forget.
        let tx = unsafe {
            self.port
                .into_tx(registers::bus_address(dma), words, setup, csync)
        };
        wait_cycles(5 * 24_000);
        // Restore the stock run-time latch level after the handoff.
        pin(pins.data.mask(), true);
        Ok(Stream {
            tx,
            pins,
            previous: None,
        })
    }
}

/// A CPU0 stereo output. Drop requests a DMA stop and drives DATA low.
/// Forgetting the stream may leave DMA running. In either case the port
/// and SRAM stay reserved until reset. Late refills can repeat old samples.
#[derive(Debug)]
pub struct Stream<const N: usize = BLOCK_FRAMES> {
    tx: Tx,
    pins: AudioPins,
    previous: Option<Observation>,
}

/// Advance of the DAC at the start of a refill, including coalesced half-buffer events.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RefillInterval {
    /// This is the first timed refill since startup or the last untimed refill.
    First,
    /// Estimated DMA half boundaries crossed since the previous timed refill, including
    /// the current release. One is normal.
    Elapsed(NonZeroU32),
    /// Several counts fit the observations, or the timer and active half disagree.
    /// This observation still provides the baseline for the following refill.
    Uncertain,
}

/// Result of servicing a DMA half-buffer event.
#[derive(Debug, PartialEq, Eq, Copy, Clone)]
pub enum Refill {
    /// DMA has not released a half since the last submission.
    WouldBlock,
    /// The complete block was copied and published before the next observed boundary.
    Written,
    /// The refill ran out of time. A copy already in progress may be partial.
    Late,
}

impl<const N: usize> Stream<N> {
    /// Try to submit one pre-rendered block.
    pub fn try_write(&mut self, input: &Block<N>) -> Refill {
        self.try_write_with(|| input)
    }

    /// Prepare a block in application memory only when DMA has released a half.
    /// Reserve the last eighth of the period for copying. If preparation uses
    /// that margin or spans a boundary, discard the block. A boundary during
    /// the copy can produce a partial block. Both cases report [`Refill::Late`].
    pub fn try_write_with<'b>(&mut self, prepare: impl FnOnce() -> &'b Block<N>) -> Refill {
        self.service(|stream, _, _| {
            stream.previous = None;
            prepare()
        })
    }

    /// Prepare a released half with its elapsed DAC interval, available before choosing the PCM.
    /// The first timed refill establishes a baseline. A late refill also advances the baseline.
    /// `WouldBlock` leaves it unchanged and skips the callback.
    ///
    /// ALNK0 latches releases and exposes the active half. The estimate combines that parity
    /// with the configured frame rate and TIMER4 timestamps bracketing each half observation.
    /// The time between observations must be shorter than one TIMER4 wrap (about 179 seconds).
    /// A longer pause can look like a short interval. After resuming, service one untimed
    /// refill to establish a fresh baseline on the next timed call.
    /// If the interval is uncertain, the application can discard stale work and resynchronize.
    /// Only the returned [`Refill`] reports whether this particular write succeeded.
    pub fn try_write_with_interval<'b>(
        &mut self,
        prepare: impl FnOnce(RefillInterval) -> &'b Block<N>,
    ) -> Refill {
        self.service(|stream, before, active| {
            let now = Observation::new(before, cycles(), active);
            let interval = stream
                .previous
                .replace(now)
                .map_or(RefillInterval::First, |prev| {
                    now.interval_since(prev, Self::PERIOD)
                });
            prepare(interval)
        })
    }

    #[allow(
        clippy::cast_possible_truncation,
        reason = "Stream construction bounds N to 1..=256."
    )]
    const PERIOD: u32 = FRAME_RATE.1 * N as u32;

    fn service<'b>(&mut self, prepare: impl FnOnce(&mut Self, u32, u16) -> &'b Block<N>) -> Refill {
        let Some((start, boundary)) = self.tx.take_boundary(cycles) else {
            return Refill::WouldBlock;
        };
        let prepare_limit = const { Self::PERIOD - Self::PERIOD / 8 };
        let input = prepare(self, start, boundary.active());

        // Preparation may have been preempted for a whole turn. Check for
        // a new boundary even if the active half has returned to its old
        // value. Reserve the final eighth of the period for the copy.
        if self.tx.advanced(boundary) || cycles().wrapping_sub(start) >= prepare_limit {
            return Refill::Late;
        }
        self.copy(boundary, input);
        csync();
        // DMA never waits for the CPU. A late copy may be partial. Leave
        // any new pending event intact for the next interrupt.
        if self.tx.advanced(boundary) || cycles().wrapping_sub(start) >= Self::PERIOD {
            Refill::Late
        } else {
            Refill::Written
        }
    }

    fn copy(&mut self, boundary: Boundary, input: &Block<N>) {
        let dst = dma::<N>()
            .wrapping_add(boundary.inactive())
            .cast::<[i32; 2]>();
        for (i, frame) in input.iter().enumerate() {
            for (ch, sample) in frame.iter().enumerate() {
                // SAFETY: The selected half is 0 or 1. Each has N frames
                // with two aligned words apiece. CPU0 is the sole writer.
                // ALNK0 can read even during a late copy, so store one whole
                // word at a time without forming references into DMA memory.
                unsafe {
                    dst.add(i)
                        .cast::<i32>()
                        .add(ch)
                        .write_volatile((*sample).clamp(-8_388_608, 8_388_607))
                };
            }
        }
    }
}

impl<const N: usize> Drop for Stream<N> {
    fn drop(&mut self) {
        self.tx.request_stop(csync);
        pin(self.pins.data.mask(), false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const CON0: usize = 0x12e00;
    const STATUS: usize = 0x12e08;
    const ADDR3: usize = 0x12e1c;
    const LEN: usize = 0x12e20;
    const RUN: u32 = 1 << 11;
    const DATA: u32 = 1 << 6;

    // Each start consumes its port. Model a new boot for each case, in
    // one test so only one thread can write the static DMA storage.
    fn port() -> AudioPort {
        AudioPort::new(crate::gpio::PortC::split().audio)
    }

    #[test]
    fn refuses_unknown_clocks_and_refills_only_the_free_half() {
        // Display CS is inactive. Audio startup and shutdown must leave it high.
        registers::write(PC + OUT, 1 << 7);
        assert!(matches!(port().into_stream(), Err(StartError::Clock)));
        assert_eq!(registers::read(CON0), 0);
        registers::write(0x119a0, 0x4540_0203);
        registers::write(0x119a4, 0x3f50_3026);
        registers::write(CON0, RUN);
        registers::write(ADDR3, 0x01c1_0000);
        registers::write(LEN, 128);
        registers::write(STATUS, 0x80);
        let board = crate::Board::init();
        assert!(matches!(board.audio.into_stream(), Err(StartError::Busy)));
        assert_eq!(registers::read(CON0), RUN);
        assert_eq!(registers::read(ADDR3), 0x01c1_0000);
        assert_eq!(registers::read(LEN), 128);
        assert_eq!(registers::read(STATUS), 0x80);
        assert_eq!(registers::read(PC + OUT) & DATA, 0);
        registers::write(CON0, 0);
        let mut stream = crate::Board::init()
            .audio
            .into_stream()
            .expect("valid PLL with idle DMA");
        assert_eq!(
            registers::read(ADDR3),
            registers::bus_address(dma::<BLOCK_FRAMES>())
        );
        assert_eq!(registers::read(LEN), 512);
        let block = [[i32::MIN, i32::MAX]; BLOCK_FRAMES];
        assert_eq!(stream.try_write(&block), Refill::WouldBlock);
        registers::write(STATUS, 0x80);
        assert_eq!(stream.try_write(&block), Refill::Written);
        fn read_frame<const N: usize>(i: usize) -> [i32; 2] {
            assert!(i < 2 * N);
            // SAFETY: i is in the initialized array. This test owns the audio port,
            // the mock never reads SRAM, and CPU refills finish before these reads.
            unsafe { dma::<N>().cast::<[i32; 2]>().add(i).read_volatile() }
        }
        for i in 0..BLOCK_FRAMES {
            assert_eq!(read_frame::<BLOCK_FRAMES>(i), [0; 2]);
            assert_eq!(
                read_frame::<BLOCK_FRAMES>(BLOCK_FRAMES + i),
                [-8_388_608, 8_388_607]
            );
        }
        drop(stream);
        assert_eq!(registers::read(CON0) & RUN, 0);
        assert_eq!(registers::read(PC + OUT) & DATA, 0);
        assert_eq!(registers::read(PC + OUT) & 0x780, 1 << 7);
        // Model a retained high PC6 latch. Observe it at the RUN write,
        // since a read after startup would miss a high pulse at handoff.
        registers::set(PC + OUT, DATA);
        let mut audio = port();
        audio.port = Alnk0::simulated(registers::read, |addr, value| {
            if addr == CON0 && value & RUN != 0 {
                assert_eq!(registers::read(PC + OUT) & DATA, 0);
            }
            registers::write(addr, value);
        });
        // A shorter stream packs both halves consecutively into its SRAM.
        let mut short = audio
            .into_stream_with_frames::<128>()
            .expect("restart at 128");
        assert_ne!(registers::read(PC + OUT) & DATA, 0);
        assert_eq!(registers::read(LEN), 256);
        let block = [[17, -42]; 128];
        registers::write(STATUS, 0x10); // Only an auxiliary event fired.
        let mut called = false;
        assert_eq!(
            short.try_write_with(|| {
                called = true;
                &block
            }),
            Refill::WouldBlock
        );
        assert!(!called);
        registers::write(STATUS, 0x80);
        assert_eq!(short.try_write(&block), Refill::Written);
        assert_eq!(read_frame::<128>(127), [0; 2]);
        assert_eq!(read_frame::<128>(128), [17, -42]);
        assert_eq!(read_frame::<128>(255), [17, -42]);
        registers::write(STATUS, 0x80);
        let late = short.try_write_with(|| {
            // Another half finished during rendering, even if parity now looks the same.
            registers::write(STATUS, 0x80);
            &[[75, 75]; 128]
        });
        assert_eq!(late, Refill::Late);
        // No stale write, and the new event is still available to the next call.
        assert_eq!(read_frame::<128>(128), [17, -42]);
        registers::write(CON0, registers::read(CON0) | (1 << 15));
        assert_eq!(short.try_write(&block), Refill::Written);
        assert_eq!(read_frame::<128>(0), [17, -42]);
        drop(short);

        // Exercise the proof's two-frame layout in the real BSP array.
        // A mock timer tick exceeds the whole period, so take the boundary
        // directly and inspect every word after the same volatile copy.
        let mut pair = port().into_stream_with_frames::<2>().expect("two frames");
        registers::write(STATUS, 0x80);
        let (_, boundary) = pair.tx.take_boundary(|| ()).expect("channel 3");
        pair.copy(boundary, &[[1, 8_388_608]; 2]);
        assert_eq!(read_frame::<2>(0), [0; 2]);
        assert_eq!(read_frame::<2>(1), [0; 2]);
        assert_eq!(read_frame::<2>(2), [1, 8_388_607]);
        assert_eq!(read_frame::<2>(3), [1, 8_388_607]);
        drop(pair);

        let mut stream = port()
            .into_stream_with_frames::<144>()
            .expect("restart at 144");
        registers::write(STATUS, 0x80);
        let late = stream.try_write_with(|| {
            // The mock advances 1 ms per timer read. The pre-copy check at 3 ms
            // falls inside the last eighth of this 3.264 ms period.
            wait_cycles(24_000);
            &[[1, 1]; 144]
        });
        assert_eq!(late, Refill::Late);
        assert_eq!(read_frame::<144>(144), [0; 2]);
        drop(stream);

        check_timed_refills(port().into_stream().expect("restart with the default half"));

        // A forgotten stream has no destructor. RUN remains set and a
        // retained engine must not receive a fresh address or length.
        let stream = port().into_stream_with_frames::<1>().expect("one frame");
        core::mem::forget(stream);
        assert_ne!(registers::read(CON0) & RUN, 0);
        assert!(matches!(port().into_stream(), Err(StartError::Busy)));
        assert_eq!(registers::read(ADDR3), registers::bus_address(dma::<1>()));
        assert_eq!(registers::read(LEN), 2);
    }

    // Keep the test's exclusive ownership of the driver's static DMA array.
    fn check_timed_refills(mut stream: Stream) {
        let block = [[0; 2]; BLOCK_FRAMES];
        let written = |stream: &mut Stream, expected| {
            assert_eq!(
                stream.try_write_with_interval(|interval| {
                    assert_eq!(interval, expected);
                    &block
                }),
                Refill::Written
            );
        };
        registers::write(STATUS, 0x80);
        assert_eq!(
            stream.try_write_with_interval(|interval| {
                assert_eq!(interval, RefillInterval::First);
                // A new release while preparing belongs to the next attempt.
                registers::write(STATUS, 0x80);
                &block
            }),
            Refill::Late
        );
        registers::write(CON0, registers::read(CON0) | (1 << 15));
        written(&mut stream, RefillInterval::Elapsed(NonZeroU32::MIN));
        assert_eq!(stream.try_write(&block), Refill::WouldBlock);
        assert_eq!(
            stream.try_write_with_interval(|_| unreachable!()),
            Refill::WouldBlock
        );
        registers::write(STATUS, 0x80);
        registers::write(CON0, registers::read(CON0) & !(1 << 15));
        written(&mut stream, RefillInterval::Elapsed(NonZeroU32::MIN));
        registers::write(STATUS, 0x80);
        assert_eq!(stream.try_write(&block), Refill::Written);
        registers::write(STATUS, 0x80);
        written(&mut stream, RefillInterval::First);
    }
}

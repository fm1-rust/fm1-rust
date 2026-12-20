// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Leo Kuroshita (@kurogedelic), Hügelton Instruments
// Copyright (C) 2026 Kerem Kilic (Ellic Studio)
// AC791N ALNK0 initialization ported from felucca-bsp/boards/fm1/fm1_audio.h.
//! Stereo I²S output on PC0, PC1, PC2 and PC6. The DMA cycles through
//! two SRAM halves. The default 256-frame half lasts about 5.8 ms.

use core::{marker::PhantomData, num::NonZeroU32};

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

const CON0: usize = 0x12e00;
const CON1: usize = CON0 + 4;
const STATUS: usize = CON0 + 8;
const CON3: usize = CON0 + 12;
const ADDR3: usize = CON0 + 0x1c;
const LEN: usize = CON0 + 0x20;
const RUN: u16 = 1 << 11;
const DATA: u32 = 1 << crate::gpio::AUDIO_DATA;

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

#[cfg(not(test))]
fn read16(addr: usize) -> u16 {
    // SAFETY: the driver reads the aligned, halfword-readable ALNK0 CON0 register.
    unsafe { core::ptr::read_volatile(addr as *const u16) }
}
#[cfg(not(test))]
fn write16(addr: usize, value: u16) {
    // SAFETY: callers select CON0, CON1 or LEN, all aligned ALNK0 halfword registers.
    unsafe { core::ptr::write_volatile(addr as *mut u16, value) }
}
#[cfg(not(test))]
fn pending() -> u8 {
    // SAFETY: STATUS is the byte-readable ALNK0 pending register.
    unsafe { core::ptr::read_volatile(STATUS as *const u8) }
}
#[cfg(not(test))]
fn write8(addr: usize, value: u8) {
    // SAFETY: callers select STATUS or CON3, both byte-writable ALNK0 registers.
    unsafe { core::ptr::write_volatile(addr as *mut u8, value) }
}

#[cfg(test)]
fn read16(addr: usize) -> u16 {
    u16::try_from(registers::read(addr)).expect("16-bit mock register")
}
#[cfg(test)]
fn write16(addr: usize, value: u16) {
    registers::write(addr, value.into());
}
#[cfg(test)]
fn pending() -> u8 {
    u8::try_from(registers::read(STATUS)).expect("8-bit mock register")
}
#[cfg(test)]
fn write8(addr: usize, value: u8) {
    registers::write(addr, value.into());
}

fn pin(mask: u32, high: bool) {
    registers::set(PC + DIE, mask);
    registers::level(PC + OUT, mask, high);
    registers::clear(PC + DIR, mask);
}

/// ALNK0 and the four codec pins. Starts only on explicit request.
#[derive(Debug)]
pub struct AudioPort(pub(crate) AudioPins);

/// Conditions under which the stream cannot start.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum StartError {
    /// The audio PLL has a configuration outside the FM-1's characterized stock settings.
    Clock,
    /// ALNK0 DMA is already running.
    Busy,
}

impl AudioPort {
    /// Start both halves with silence. Leaves the CPU clock and shared PLL alone.
    ///
    /// # Errors
    /// Returns [`StartError::Busy`] if DMA is running, or [`StartError::Clock`]
    /// if the PLL settings differ from those used by the FM-1.
    pub fn start(&mut self) -> Result<Stream<'_>, StartError> {
        self.start_with_frames()
    }

    /// Consume the port and start a stream which a task can own for its lifetime.
    ///
    /// # Errors
    /// Returns the same clock and busy errors as [`Self::start`].
    pub fn into_stream(self) -> Result<Stream<'static>, StartError> {
        self.into_stream_with_frames()
    }

    /// Borrow the port and start with `N` stereo frames per half (`1..=BLOCK_FRAMES`).
    ///
    /// # Errors
    /// Returns the same clock and busy errors as [`Self::start`].
    pub fn start_with_frames<const N: usize>(&mut self) -> Result<Stream<'_, N>, StartError> {
        self.start_dma::<N>()?;
        Ok(Stream::new())
    }

    /// Consume the port and start with `N` stereo frames per half (`1..=BLOCK_FRAMES`).
    ///
    /// # Errors
    /// Returns the same clock and busy errors as [`Self::start`].
    pub fn into_stream_with_frames<const N: usize>(
        mut self,
    ) -> Result<Stream<'static, N>, StartError> {
        self.start_dma::<N>()?;
        Ok(Stream::new())
    }

    #[allow(clippy::cast_possible_truncation, reason = "N is at most 256 frames.")]
    fn start_dma<const N: usize>(&mut self) -> Result<(), StartError> {
        const { assert!(N > 0 && N <= BLOCK_FRAMES) };
        if read16(CON0) & RUN != 0 {
            return Err(StartError::Busy);
        }
        if registers::read(0x119a0) != 0x4540_0203
            || registers::read(0x119a4) & 0x07ff_ffff != 0x0750_3026
        {
            return Err(StartError::Clock);
        }
        // The port exclusively owns ALNK0 and its DMA storage.
        let dma = dma::<N>().cast::<i32>();
        for i in 0..const { N * 4 } {
            // SAFETY: DMA is stopped and this port exclusively owns the static array.
            unsafe { dma.add(i).write_volatile(0) };
        }
        let pins = &self.0;
        pin(pins.data.mask(), false);
        wait_cycles(5 * 24_000);
        write16(CON0, 0);
        write16(CON1, 0);
        write8(STATUS, 0);
        write8(CON3, 0);
        registers::clear(0x51030, 0xc0); // ALNK0 group on port C
        write8(CON3, 3);
        pin(pins.mclk.mask(), true);
        write16(CON0, 0x100);
        pin(pins.lrck.mask(), true);
        pin(pins.bclk.mask(), true);
        write16(CON0, 0x180);
        write16(LEN, const { (N * 2) as u16 }); // words per half
        registers::clear(0x10014, 0x0f00); // stock 44.1 kHz clock family
        write8(CON3, 0x83);
        write16(CON1, 0x5000); // channel 3 transmit, 24-bit samples
        registers::write(ADDR3, registers::bus_address(dma));
        pin(pins.data.mask(), true);
        write8(STATUS, 0x0f);
        csync();
        write16(CON0, 0x180 | RUN);
        wait_cycles(5 * 24_000);
        pin(pins.data.mask(), true);
        Ok(())
    }
}

/// A running stereo output. Dropping it stops DMA and drives the data line low.
/// Missed refill deadlines can repeat old samples.
#[derive(Debug)]
pub struct Stream<'a, const N: usize = BLOCK_FRAMES> {
    _port: PhantomData<&'a mut AudioPort>,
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

impl<const N: usize> Stream<'_, N> {
    fn new() -> Self {
        Self {
            _port: PhantomData,
            previous: None,
        }
    }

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
        let status = pending() >> 4;
        if status == 0 {
            return Refill::WouldBlock;
        }
        let start = cycles();
        let active = read16(CON0) >> 15;
        // Acknowledge the observed flags before rendering so the next boundary
        // can latch even if DMA makes a full turn while we are preempted.
        write8(STATUS, status);
        if status & 8 == 0 {
            return Refill::WouldBlock;
        }
        let period = Self::PERIOD;
        let prepare_limit = const { Self::PERIOD - Self::PERIOD / 8 };
        let moved = || read16(CON0) >> 15 != active || pending() & 0x80 != 0;
        let input = prepare(self, start, active);
        if moved() || cycles().wrapping_sub(start) >= prepare_limit {
            return Refill::Late;
        }
        let free = usize::from(active ^ 1);
        // SAFETY: the port exclusively owns the array; its two fixed-size halves are
        // in SRAM for the life of the program. DMA only reads it. CPU writes are
        // full, aligned volatile sample words, including when firmware misses a deadline.
        let dst = unsafe { dma::<N>().add(free).cast::<[i32; 2]>() };
        for (i, frame) in input.iter().enumerate() {
            for (ch, sample) in frame.iter().enumerate() {
                // SAFETY: i < N and ch < 2 select an aligned sample in the chosen half.
                // This stream is the only CPU writer. ALNK0 only reads sample words.
                unsafe {
                    dst.add(i)
                        .cast::<i32>()
                        .add(ch)
                        .write_volatile((*sample).clamp(-8_388_608, 8_388_607))
                };
            }
        }
        csync();
        if moved() || cycles().wrapping_sub(start) >= period {
            Refill::Late
        } else {
            Refill::Written
        }
    }
}

impl<const N: usize> Drop for Stream<'_, N> {
    fn drop(&mut self) {
        write16(CON0, read16(CON0) & !RUN);
        csync();
        write8(STATUS, 0x0f);
        pin(DATA, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn refuses_unknown_clocks_and_refills_only_the_free_half() {
        // Display CS is inactive. Audio startup and shutdown must leave it high.
        registers::write(PC + OUT, 1 << 7);
        let mut audio = AudioPort(crate::gpio::PortC::split().audio);
        assert!(matches!(audio.start(), Err(StartError::Clock)));
        assert_eq!(read16(CON0), 0);
        registers::write(0x119a0, 0x4540_0203);
        registers::write(0x119a4, 0x3f50_3026);
        write16(CON0, RUN);
        assert!(matches!(audio.start(), Err(StartError::Busy)));
        write16(CON0, 0);
        let mut stream = audio.start().expect("valid PLL with idle DMA");
        assert_eq!(read16(LEN), 512);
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
        assert_eq!(read16(CON0) & RUN, 0);
        assert_eq!(registers::read(PC + OUT) & DATA, 0);
        assert_eq!(registers::read(PC + OUT) & 0x780, 1 << 7);
        // A shorter stream packs both halves consecutively into its SRAM.
        let mut short = audio.start_with_frames::<128>().expect("restart at 128");
        assert_eq!(read16(LEN), 256);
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
        write16(CON0, read16(CON0) | (1 << 15));
        assert_eq!(short.try_write(&block), Refill::Written);
        assert_eq!(read_frame::<128>(0), [17, -42]);
        drop(short);

        let mut stream = audio.start_with_frames::<144>().expect("restart at 144");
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

        check_timed_refills(audio.start().expect("restart with the default half"));
    }

    // Keep the test's exclusive ownership of the driver's static DMA array.
    fn check_timed_refills(mut stream: Stream<'_>) {
        let block = [[0; 2]; BLOCK_FRAMES];
        let written = |stream: &mut Stream<'_>, expected| {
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
        write16(CON0, read16(CON0) | (1 << 15));
        written(&mut stream, RefillInterval::Elapsed(NonZeroU32::MIN));
        assert_eq!(stream.try_write(&block), Refill::WouldBlock);
        assert_eq!(
            stream.try_write_with_interval(|_| unreachable!()),
            Refill::WouldBlock
        );
        registers::write(STATUS, 0x80);
        write16(CON0, read16(CON0) & !(1 << 15));
        written(&mut stream, RefillInterval::Elapsed(NonZeroU32::MIN));
        registers::write(STATUS, 0x80);
        assert_eq!(stream.try_write(&block), Refill::Written);
        registers::write(STATUS, 0x80);
        written(&mut stream, RefillInterval::First);
    }
}

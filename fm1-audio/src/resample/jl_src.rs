//! Share one WL82 JL_SRC controller between independent stereo PCM16 streams.
//!
//! Keep one [`Stream`] per deck. [`JlSrc::submit`] stages input and returns
//! without waiting for conversion. Poll in the producer, outside the audio
//! refill interrupt. Advance the two rings by the returned frame counts.
//! A job can finish when input runs out or output fills. For example, if
//! 160 input frames and 128 output slots leave 21 input frames and no
//! output slots, advance by 139 and 128 respectively. Carry the 21 frames
//! into the next submission. Reset only the affected stream on seek.
//!
//! This module implements the protocol without touching registers or arming
//! DMA. It requires a [`Controller`] that owns the hardware and staging buffers.
//! The [WL82 register layout] and [SDK context] describe storage. The
//! cursor masks, rate packing, strides, and residual counts below model
//! register accesses observed in `src_resample` from the [SDK archive]
//! under emulation. The transfer footprint and hardware idle handshake
//! still need verification on silicon.
//!
//! [WL82 register layout]: https://github.com/HQWYFHJQ/fw-AC79_AIoT_SDK/blob/0617f4cc09685332aaf1104893718291c54ee5bb/include_lib/driver/cpu/wl82/asm/WL82.h#L884-L897
//! [SDK context]: https://github.com/HQWYFHJQ/fw-AC79_AIoT_SDK/blob/0617f4cc09685332aaf1104893718291c54ee5bb/include_lib/driver/cpu/wl82/asm/src.h#L11-L37
//! [SDK archive]: https://github.com/HQWYFHJQ/fw-AC79_AIoT_SDK/blob/0617f4cc09685332aaf1104893718291c54ee5bb/cpu/wl82/liba/cpu.a

use super::Progress;
use core::task::Poll;

// Only the 17 phase bits and five filter-index bits belong to the stream.
// Never replay launch, acknowledgement, or status bits from the last job.
const CURSOR: u32 = (0x1_ffff << 8) | (0x1f << 26);

/// Per-deck rates, opaque filter history, and cursor. Keep across ring wraps.
#[derive(Debug)]
#[allow(missing_copy_implementations, reason = "A deck has one live history")]
pub struct Stream {
    rates: u32,
    history: [u16; 48],
    cursor: u32,
    blocked: bool,
}

impl Stream {
    /// Start a silent history. Returns `None` if either rate is zero or
    /// exceeds a 16-bit field. The controller must also support this pair.
    /// Scaling both rates may change filter selection, so no scaling is implicit.
    #[must_use]
    pub const fn new(input_hz: u32, output_hz: u32) -> Option<Self> {
        if input_hz == 0 || output_hz == 0 || input_hz > 65_535 || output_hz > 65_535 {
            return None;
        }
        Some(Self {
            rates: (output_hz << 16) | input_hz,
            history: [0; 48],
            cursor: 0,
            blocked: false,
        })
    }

    /// Discard history after a seek or abandoned transfer, retaining the
    /// rate pair. This cannot recover a blocked hardware engine.
    pub fn reset(&mut self) {
        self.history.fill(0);
        self.cursor = 0;
        self.blocked = false;
    }
}

/// CPU-owned sources and frame capacities for one controller submission.
/// Only [`JlSrc::submit`] builds a job. A forwarding controller can inspect
/// it but cannot change the checked counts or insert control strobes.
///
/// ```compile_fail,E0616
/// use fm1_audio::resample::jl_src::Job;
/// fn inflate(mut job: Job<'_>) {
///     job.input_frames = u32::MAX;
/// }
/// ```
///
/// ```compile_fail,E0616
/// use fm1_audio::resample::jl_src::Job;
/// fn set_control(mut job: Job<'_>) {
///     job.con0 |= 1 << 3;
/// }
/// ```
#[derive(Clone, Copy, Debug)]
pub struct Job<'a> {
    input: &'a [[i16; 2]],
    history: &'a [u16; 48],
    input_frames: u32,
    output_frames: u32,
    con0: u32,
    con1: u32,
}

impl<'a> Job<'a> {
    /// CON2 and CON3 count 16-bit words. The other channel is one word
    /// away (high half), the next frame two words away (low half).
    pub const STEREO_STRIDE: u32 = (1 << 16) | 2;

    /// Interleaved left and right PCM16 frames to stage.
    #[must_use]
    pub const fn input(&self) -> &'a [[i16; 2]] {
        self.input
    }

    /// Previous filter memory to copy into the controller's own storage.
    #[must_use]
    pub const fn history(&self) -> &'a [u16; 48] {
        self.history
    }

    /// IDAT_LEN in frames, equal to the length of [`Self::input`].
    #[must_use]
    pub const fn input_frames(&self) -> u32 {
        self.input_frames
    }

    /// ODAT_LEN in frames, independent of input length.
    #[must_use]
    pub const fn output_frames(&self) -> u32 {
        self.output_frames
    }

    /// CON0 stream bits with stereo channel count minus one. No strobes.
    #[must_use]
    pub const fn con0(&self) -> u32 {
        self.con0
    }

    /// CON1 packs destination Hz above source Hz.
    #[must_use]
    pub const fn con1(&self) -> u32 {
        self.con1
    }
}

/// One confirmed, idle submission. All views point to CPU-readable storage.
#[derive(Clone, Copy, Debug)]
pub struct Completion<'a> {
    /// Unconsumed IDAT_LEN frames.
    pub input_remaining: u32,
    /// Unfilled ODAT_LEN frames.
    pub output_remaining: u32,
    /// Final CON0 sample before clearing control.
    pub con0: u32,
    /// Updated filter memory for this stream.
    pub history: &'a [u16; 48],
    /// Initialized output beginning with the produced frames.
    pub output: &'a [[i16; 2]],
}

/// Nonblocking, single-job converter with private staging. Implementations
/// must enforce hardware ownership independently, including on direct calls,
/// cancellation, forgotten transfers, stale interrupts, and timeouts.
pub trait Controller {
    /// Device-specific failure.
    type Error;
    /// Input staging capacity in stereo frames.
    const MAX_INPUT_FRAMES: usize;
    /// Output staging capacity in stereo frames.
    const MAX_OUTPUT_FRAMES: usize;

    /// Check the rate pair and any other device limits without touching
    /// the peripheral or reserving staging storage.
    ///
    /// # Errors
    /// Reject an unsupported job. Both the stream and engine remain usable.
    fn validate(&self, job: &Job<'_>) -> Result<(), Self::Error>;

    /// Check device limits and ownership even if called directly with a
    /// job validated for a different controller. Copy input and history
    /// into owned storage. Never give caller addresses to hardware.
    ///
    /// # Errors
    /// Any failure here leaves hardware ownership uncertain. Use
    /// [`Self::validate`] for recoverable configuration errors.
    fn launch(&mut self, job: Job<'_>) -> Result<(), Self::Error>;

    /// Return immediately. Publish a completion only after confirming that
    /// this job finished and the device relinquished all staging buffers.
    ///
    /// # Errors
    /// Report failed jobs and deadlines. Retain any uncertain DMA storage.
    fn poll(&mut self) -> Poll<Result<Completion<'_>, Self::Error>>;
}

/// Submission or completion failure.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Error<E> {
    /// Empty slice, staging capacity exceeded, or byte length exceeds 32 bits.
    Capacity,
    /// An earlier transfer failed or was abandoned. Reset the hardware.
    EngineBlocked,
    /// A different engine lost the stream's history. Call [`Stream::reset`].
    StreamBlocked,
    /// The controller rejected the job before reserving either resource.
    Rejected(E),
    /// The controller could not launch or complete the job.
    Controller(E),
    /// Impossible residuals or fewer initialized frames than reported.
    InvalidCompletion,
    /// This transfer already returned a result.
    Finished,
}

/// The shared engine. Only a validated completion permits another submission.
#[derive(Debug)]
pub struct JlSrc<D> {
    driver: D,
    blocked: bool,
}

impl<D: Controller> JlSrc<D> {
    /// Attach a freshly initialized, idle controller.
    #[must_use]
    pub const fn new(driver: D) -> Self {
        Self {
            driver,
            blocked: false,
        }
    }

    /// Submit stereo frames. The source borrow ends on return, while the
    /// stream and destination stay borrowed for the transfer.
    ///
    /// # Errors
    /// Reject blocked resources, invalid capacities, or unsupported jobs
    /// before launch. Only errors after validation block both resources.
    pub fn submit<'a>(
        &'a mut self,
        stream: &'a mut Stream,
        input: &[[i16; 2]],
        output: &'a mut [[i16; 2]],
    ) -> Result<Transfer<'a, D>, Error<D::Error>> {
        if self.blocked {
            return Err(Error::EngineBlocked);
        }
        if stream.blocked {
            return Err(Error::StreamBlocked);
        }
        let input_frames = capacity(input.len(), D::MAX_INPUT_FRAMES).ok_or(Error::Capacity)?;
        let output_frames = capacity(output.len(), D::MAX_OUTPUT_FRAMES).ok_or(Error::Capacity)?;
        let job = Job {
            input,
            history: &stream.history,
            input_frames,
            output_frames,
            con0: stream.cursor | 1,
            con1: stream.rates,
        };
        self.driver.validate(&job).map_err(Error::Rejected)?;

        // Reserve before launch. Even forgetting the handle must leave
        // both the engine and the last known stream state unavailable.
        self.blocked = true;
        stream.blocked = true;
        self.driver.launch(job).map_err(Error::Controller)?;
        Ok(Transfer {
            engine: self,
            stream,
            output,
            input_frames,
            output_frames,
            finished: false,
        })
    }
}

fn capacity(frames: usize, limit: usize) -> Option<u32> {
    // One stereo PCM16 frame spans four bytes of the 32-bit address space.
    let count = u32::try_from(frames).ok()?;
    (frames != 0 && frames <= limit && count <= u32::MAX / 4).then_some(count)
}

/// A submitted job. Dropping or forgetting it before completion blocks both
/// the engine and stream. The controller never borrows the destination.
#[must_use = "poll the transfer to completion before reusing the engine"]
#[derive(Debug)]
pub struct Transfer<'a, D> {
    engine: &'a mut JlSrc<D>,
    stream: &'a mut Stream,
    output: &'a mut [[i16; 2]],
    input_frames: u32,
    output_frames: u32,
    finished: bool,
}

impl<D: Controller> Transfer<'_, D> {
    /// Check once. Only the produced prefix changes on success. If both
    /// counts are zero, return to the scheduler instead of retrying in a loop.
    ///
    /// # Errors
    /// A controller error or invalid completion leaves the destination and
    /// history unchanged and blocks reuse. Polling again returns [`Error::Finished`].
    pub fn poll(&mut self) -> Poll<Result<Progress, Error<D::Error>>> {
        if self.finished {
            return Poll::Ready(Err(Error::Finished));
        }
        let Poll::Ready(result) = self.engine.driver.poll() else {
            return Poll::Pending;
        };
        self.finished = true;
        let done = result.map_err(Error::Controller)?;

        // The two device counts are residual capacities. Check both before
        // publishing either side or adopting the next stream cursor.
        let consumed =
            used(self.input_frames, done.input_remaining).ok_or(Error::InvalidCompletion)?;
        let produced =
            used(self.output_frames, done.output_remaining).ok_or(Error::InvalidCompletion)?;
        let samples = done
            .output
            .get(..produced)
            .ok_or(Error::InvalidCompletion)?;
        self.output[..produced].copy_from_slice(samples);
        self.stream.history = *done.history;
        self.stream.cursor = done.con0 & CURSOR;
        self.stream.blocked = false;
        self.engine.blocked = false;
        Poll::Ready(Ok(Progress { consumed, produced }))
    }
}

fn used(offered: u32, remaining: u32) -> Option<usize> {
    usize::try_from(offered.checked_sub(remaining)?).ok()
}

#[cfg(test)]
mod tests;

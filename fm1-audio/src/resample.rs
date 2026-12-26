//! Convert decoded PCM16 to signed Q23 without allocating or changing ALNK0.
//!
//! Keep one [`Stereo`] or [`Mono`] per deck. Feed consecutive pieces to
//! [`Resampler::process`], keep the unconsumed input, and drain with
//! [`Resampler::finish`] only at the end of the track. A short read can
//! consume input without producing a frame. An upsampler can also produce
//! a frame before it needs another input. Only advance by [`Progress`].
//!
//! For a playhead that can stop, scratch, or change speed, use
//! [`FractionalDelay`] with a window of stereo or mono PCM16 frames.
//!
//! The software filter runs synchronously. Prepare blocks ahead of playback,
//! outside the refill interrupt. [`jl_src`] provides a separate nonblocking
//! interface for controllers with their own DMA storage.
//!
//! ```
//! use fm1_audio::resample::{Stereo, Target};
//!
//! let mut deck = Stereo::new(48_000, Target::File44100)?;
//! let decoded = [[100_i16, -100]; 160];
//! let mut converted = [[0_i32; 2]; 147];
//! let step = deck.process(&decoded, &mut converted)?;
//! assert_eq!(step.consumed, decoded.len());
//! // At EOF the FIR needs zero padding for the last half-window.
//! let tail = deck.finish(&mut converted[step.produced..]);
//! assert_eq!(step.produced + tail, 147);
//! # Ok::<(), fm1_audio::resample::Error>(())
//! ```

mod fir;
pub mod jl_src;

pub use fir::FractionalDelay;

/// Whether the library selected the AC791N stereo FIR kernels at build time.
pub const USES_NATIVE_STEREO: bool = cfg!(fm1_dsp);

/// Output clock. Apply the board's rate correction exactly once.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Target {
    /// Exactly 44,100 frames/s for a file or a deck clocked at that rate.
    File44100,
    /// Nominal ALNK0 rate, 24,000,000 / 544 frames/s, for direct playback.
    Fm1,
}

/// Input and output counts in complete frames, including both channels for stereo.
#[must_use]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Progress {
    /// Remove this many frames from the start of the offered input.
    pub consumed: usize,
    /// Only this prefix of the output has been written.
    pub produced: usize,
}

/// Software conversion errors. A rejected call leaves both buffers alone.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Error {
    /// Only mono and stereo histories are supported.
    Channels,
    /// No filter is available for the supplied rate in Hz.
    InputRate(u32),
    /// The stream has been closed by `finish`. Reset it before processing new input.
    Finished,
}

/// Stereo interleaved input and output, left channel first.
pub type Stereo = Resampler<2>;
/// One channel per frame. [`Mono::process_mono`] accepts flat slices.
pub type Mono = Resampler<1>;

// Each stereo frame occupies one word, but [i16; 2] alone promises only
// halfword alignment. Align the first frame so every stereo window starts
// on a word, even when the caller's input starts two bytes past one.
#[derive(Debug)]
#[repr(align(4))]
struct History<const C: usize>([[i16; C]; 256]);

/// A streaming, output-driven polyphase FIR with a single timebase for all channels.
///
/// For an output/input ratio P/D, frame j falls at input coordinate jD/P.
/// Keep its integer part as the number of input frames still needed and its
/// fractional part as a phase in 0..P. A symmetric filter needs samples on
/// both sides. We wait for the right half of the window before the first
/// output, so output zero corresponds to the start of the file.
/// The circular history contains two copies of each frame to make a
/// contiguous window available even across wrap.
#[derive(Debug)]
pub struct Resampler<const C: usize = 2> {
    input_hz: u32,
    target: Target,
    phases: u32,
    step: u32,
    phase: u32,
    needed: usize,
    history: History<C>,
    cursor: usize,
    tail: Option<usize>,
}

impl<const C: usize> Resampler<C> {
    /// Construct a converter for an input rate in Hz. The filter uses 64
    /// taps from 8,000 through 44,100 Hz and at 48,000 Hz. At 88,200 and
    /// 96,000 Hz it uses 128 taps. Exact 44,100 to 44,100 bypasses the FIR.
    ///
    /// # Errors
    /// Returns [`Error::Channels`] unless C is 1 or 2, or [`Error::InputRate`]
    /// for an unsupported rate. Rates above 65,535 Hz are never truncated.
    #[allow(
        clippy::arithmetic_side_effects,
        reason = "Positive rates and divisor, 544 * 96000 fits u32"
    )]
    pub fn new(input_hz: u32, target: Target) -> Result<Self, Error> {
        if !matches!(C, 1 | 2) {
            return Err(Error::Channels);
        }
        if !matches!(input_hz, 8_000..=44_100 | 48_000 | 88_200 | 96_000) {
            return Err(Error::InputRate(input_hz));
        }

        // Reduce the clock ratio with Euclid's algorithm. At 48 kHz this
        // selects exactly 147/160 or 125/136, with no accumulator drift.
        let (num, den) = match target {
            Target::File44100 => (44_100, 1),
            Target::Fm1 => crate::FRAME_RATE,
        };
        let step = den * input_hz;
        let (mut a, mut b) = (num, step);
        while b != 0 {
            (a, b) = (b, a % b);
        }
        let mut stream = Self {
            input_hz,
            target,
            phases: num / a,
            step: step / a,
            phase: 0,
            needed: 0,
            history: History([[0; C]; 256]),
            cursor: 0,
            tail: None,
        };
        stream.needed = stream.lookahead() + 1;
        Ok(stream)
    }

    /// Reduced output/input ratio (P, D). A file of L input frames produces
    /// exactly ceil(L * P / D) frames when completely drained.
    #[must_use]
    pub const fn ratio(&self) -> (u32, u32) {
        (self.phases, self.step)
    }

    /// Future input frames required to center the filter, excluding the current frame.
    #[must_use]
    pub const fn lookahead(&self) -> usize {
        if self.phases == self.step {
            0
        } else if self.input_hz > 48_000 {
            64
        } else {
            32
        }
    }

    /// Minimum input frames for the next `frames` outputs, given current phase
    /// and history. Returns `None` on count overflow or once draining starts.
    #[must_use]
    pub fn input_needed(&self, frames: usize) -> Option<usize> {
        if self.tail.is_some() {
            return None;
        }
        let Some(last) = frames.checked_sub(1) else {
            return Some(0);
        };
        // The first output requires 'needed' frames. Only the remaining
        // outputs advance the input coordinate before the last sample.
        let distance = u64::try_from(last)
            .ok()?
            .checked_mul(u64::from(self.step))?
            .checked_add(u64::from(self.phase))?;
        let extra = distance.checked_div(u64::from(self.phases))?;
        self.needed.checked_add(usize::try_from(extra).ok()?)
    }

    /// Forget history, pending input, and phase at a discontinuity such as
    /// a seek. Keep the rate and target. Never reset at a decoder boundary.
    pub fn reset(&mut self) {
        self.history.0.fill([0; C]);
        self.phase = 0;
        self.cursor = 0;
        self.needed = self.lookahead().saturating_add(1);
        self.tail = None;
    }

    /// Fill as many Q23 frames as possible. The unfilled suffix is unchanged.
    /// A full output buffer never causes the next input frame to be consumed.
    /// Empty input means temporary starvation, so no silence is inserted.
    ///
    /// # Errors
    /// Returns [`Error::Finished`] if draining has begun.
    pub fn process(
        &mut self,
        input: &[[i16; C]],
        output: &mut [[i32; C]],
    ) -> Result<Progress, Error> {
        if self.tail.is_some() {
            return Err(Error::Finished);
        }
        Ok(self.convert(input, output))
    }

    /// Drain the compensated tail into the output prefix. Repeat with
    /// nonempty output until this returns zero. A zero-capacity call does
    /// nothing. Use [`Self::reset`] before the next file at the same rate.
    pub fn finish(&mut self, output: &mut [[i32; C]]) -> usize {
        if output.is_empty() {
            return 0;
        }
        // Exactly half a window of padding cancels the startup lookahead.
        // The last generated position must still be strictly before EOF.
        let left = self.tail.unwrap_or_else(|| self.lookahead());
        let progress = self.convert(&[[0; C]; 64][..left], output);
        self.tail = Some(left.saturating_sub(progress.consumed));
        progress.produced
    }

    #[allow(
        clippy::arithmetic_side_effects,
        reason = "Cursor is bounded by 128, counts by slice lengths and phase + step by 76,224,000"
    )]
    fn convert(&mut self, input: &[[i16; C]], output: &mut [[i32; C]]) -> Progress {
        if self.phases == self.step {
            let count = input.len().min(output.len());
            for (dest, src) in output.iter_mut().zip(input) {
                *dest = src.map(|sample| i32::from(sample) << 8);
            }
            return Progress {
                consumed: count,
                produced: count,
            };
        }

        let mut progress = Progress::default();
        for dest in output {
            // Save partial progress even when a decoder chunk ends midway
            // through the advance. 128 is the longest filter in the bank.
            while self.needed != 0 {
                let Some(&frame) = input.get(progress.consumed) else {
                    return progress;
                };
                self.history.0[self.cursor] = frame;
                self.history.0[self.cursor + 128] = frame;
                self.cursor = (self.cursor + 1) & 127;
                self.needed -= 1;
                progress.consumed += 1;
            }

            // The cursor points at the oldest frame of the full 128-tap
            // window. A shorter filter takes its most recent 64 frames.
            let history = &self.history.0[self.cursor..self.cursor + 128];
            *dest = fir::sample(history, self.input_hz, self.target, self.phase, self.phases);
            progress.produced += 1;

            // Adding D to the remainder advances by at most three input
            // frames (96 kHz / 44.1 kHz). Subtraction avoids integer
            // division in the scheduling loop and permits zero advances.
            self.phase += self.step;
            while self.phase >= self.phases {
                self.phase -= self.phases;
                self.needed += 1;
            }
        }
        progress
    }
}

impl Mono {
    /// Convert flat mono PCM16 into flat Q23. Counts are still in frames.
    ///
    /// # Errors
    /// Returns [`Error::Finished`] after draining begins.
    pub fn process_mono(&mut self, input: &[i16], output: &mut [i32]) -> Result<Progress, Error> {
        self.process(input.as_chunks::<1>().0, output.as_chunks_mut::<1>().0)
    }

    /// Drain the mono tail. See [`Self::finish`].
    pub fn finish_mono(&mut self, output: &mut [i32]) -> usize {
        self.finish(output.as_chunks_mut::<1>().0)
    }
}

#[cfg(test)]
mod tests;

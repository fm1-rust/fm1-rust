# FM-1 Audio

[![crates.io][crate-badge]][crate]
[![docs.rs][docs-badge]][docs]
[![Build status][ci-badge]][ci]
[![Project Chat][chat-image]][chat-link]

Extended audio functionality for the M-VAVE FM-1.

## About

`fm1-audio` re-exports the BSP's `fm1::audio` API and adds a 128-frame stereo
output with a software mixer for the M-VAVE FM-1. It runs without an allocator.
`fm1_audio::Stream` and `fm1::audio::Stream` are the same type.
`Output::start(board.audio)` consumes the port. For direct access to the
BSP stream, `board.audio.into_stream()` uses 256 frames per half, and
`board.audio.into_stream_with_frames::<128>()` returns a `Stream<128>`.

The board sends stereo I²S to a DAC identified by Felucca's author as a CS4344.
Plugging in headphones mutes the built-in speaker. `board.headphones.is_inserted()`
reads the jack switch. The second 3.5 mm jack accepts MIDI. The published board
interfaces expose no microphone or analog line input. [Board inspection][teardown]
and [manufacturer specifications][specs].

Use `fm1_audio::FRAME_RATE` for oscillator tuning and sequencer timing.
At the [stock rate][audio-clock] of 24 MHz / 544 (about 44,117.647 Hz),
a sequence scheduled at 44,100 frames per second finishes 24 ms early
per minute.

Call `Output::render` from the ALNK0 interrupt. Each 128-frame half lasts
`128 x 544 = 69,632` TIMER4 ticks (about 2.90 ms).
The BSP reserves the last eighth of the service period for the DMA copy.
Render into the cleared block, adding sources in signed Q23 units. The
output applies a linear MASTER ramp and clips the mix once to the DAC range.
After `Refill::Written`, `Output::block` exposes that same mix for a meter,
oscilloscope, or recording. A late render can cause the DAC to repeat old
audio. If the deadline passes during the copy, the update can be partial.

For a sequencer that prepares numbered blocks, use `Output::render_with_interval`.
After the first timed refill, `RefillInterval::Elapsed(n)` includes the current
half. Skip `n.get() - 1` expired blocks before selecting PCM for this one.
If the count is `Uncertain`, discard stale work and resynchronize the sequencer.
Publish any edit receipt or MIDI batch for the chosen block after `Refill::Written`.

```rust
use fm1_audio::{MasterLevel, OUTPUT_FRAMES, Output, Refill, mix_stereo};

fn play(output: &mut Output, master: MasterLevel, left: &[i32; OUTPUT_FRAMES],
        right: &[i32; OUTPUT_FRAMES]) -> Refill {
    output.render(master, |mix| mix_stereo(mix, left, right))
}
```

Each plane holds signed Q23 words in an `i32` array. The DAC range is
`-8_388_608..=8_388_607`. A value of `1` is one DAC step. Keep the extra
eight bits for mix headroom until MASTER.

For a finished stereo mix, `copy_stereo` interleaves both planes into
an existing block. For pre-MASTER USB capture, `stage_capture` offers one
frame first. If accepted, the returned tail borrows only the staging block.
The worker can reuse the input planes before the USB writer receives the
tail. Neither operation adds a queue.

### Rendering ahead on CPU1

Place a [`queue::PcmQueue`] in shared SRAM and split it once. CPU1 can
prepare up to two 128-frame mixes while CPU0 services ALNK0. This adds
up to two blocks of latency. The hardware refill period stays at 2.90 ms.
[`queue::Consumer::take_window`] lets a lower-priority task check whether
both slots have filled again within a chosen time after a good refill.
Measure any background work on the board and track late refills and
missing blocks. Neither interrupt latency nor transfer duration is bounded
by this check.

### Deadline and starvation reporting

Use `Stats::record_detailed` once per service to get the entry gap, total
work, and time to a successful refill. `DeadlineReport::miss_cause` also
accounts for DMA gaps and missing worker output. A worker miss can occur
even when the DAC received a timely block of filler.

Feed `OutputHealth::update` each serviced block with the entry time,
`result == Refill::Written && current`, and a timeout in the same ticks.
It reports the first miss once and latches starvation until recovery.
During an intentional pause, skip recording muted refills. Call
`stats.reset_interval()` and `health.reset()` before normal service resumes
to preserve peaks and counters without charging the gap to the next block.

### Mixing sources

Use the functions in `mix` on the block passed to `Output::render` or on an
application-owned bus. Each call mixes up to the shorter length and returns
the number of frames consumed. With separate planes the shortest of all three
slices sets the count. A voice can end partway through a block.

```rust
use fm1_audio::{MasterLevel, Output, Refill, mix::{self, Gain}};

fn play_voices(output: &mut Output, master: MasterLevel, kick: &[i16],
               stereo_bus: &[[i32; 2]]) -> Refill {
    output.render(master, |out| {
        mix::stereo_q23(out, stereo_bus);
        mix::mono_i16(out, kick, [Gain::UNITY, Gain::from_bits(8192)]);
    })
}
```

`mix::stereo_i16` accepts interleaved PCM16 with per-channel gains.
`mix::planar_q23` accepts native `i32` planes, including the same mono slice
for both channels. A frame is a native-endian array with left first, contiguous
channels and the alignment of one channel. PCM16 scales to Q23 before adding.
Use `mix_stereo` for a full block. It calls `mix::planar_q23` with the same
frame count for both inputs and the output.

The default `dsp` feature assembles AC791N kernels on the FM-1 target with
the BSP's `PI32V2_BIN` tools.
They use independent 32-bit DSP lanes and repeat at most 16 frames at a time.
The [FM-1 repeat and alignment measurements][dsp-probe] document the chip
limits. A word-aligned stereo PCM16 source uses one packed load per frame.
A source aligned only to a halfword uses two halfword loads.
Other targets use the same arithmetic in Rust. For a pi32v2 emulator with
partial DSP instruction support, set `default-features = false` on the
`fm1-audio` dependency throughout the build to use that implementation.
Build `fm1/scripts/build-example.sh mix-bench` to reproduce the readings below.
On one FM-1, all five cases below matched the scalar Rust reference. Each
column reports the best of 16 runs on 128 frames, in 24 MHz TIMER4 ticks
(24 ticks = 1 µs). The timed region covers adding one source to the mix.

| Source | Scalar Rust (ticks) | Mixer (ticks) | Speedup |
| --- | ---: | ---: | ---: |
| Mono PCM16 with left/right gains | 978 | 152 | 6.43× |
| Stereo PCM16, word-aligned | 1017 | 153 | 6.65× |
| Stereo PCM16, two bytes past a word boundary | 1022 | 178 | 5.74× |
| Interleaved stereo Q23 | 393 | 130 | 3.02× |
| Planar stereo Q23 | 410 | 126 | 3.25× |

To measure an interrupt, read `fm1::time::cycles()` at entry and call
`Stats::record` after servicing any output taps. This tracks the longest
service time, the longest interval between serviced entries and observed
overruns. To also track the time to a successful DMA commit, sample TIMER4
again when `Output::render` returns and pass both timestamps to
`Stats::record_with_refill` at the end of service. The RTICX waveform and
piano examples display these measurements while HOME is held.

### Playing files at other rates

Enable the `resample` feature for allocation-free conversion from PCM16
to Q23. Keep one `resample::Stereo` or `resample::Mono` per source. Create
it when the decoder reports the rate. Keep it across packets, reset on
seek, and create a new one when the track's rate changes.

If the application already owns the playback clock, select
`resample::FractionalDelay` for 44.1 or 48 kHz PCM16. Supply 64 frames
in chronological order and a Q16 fraction between frames 31 and 32.
`interpolate_stereo` filters left and right independently at the same
position. Use `interpolate` for mono. Both return Q23 with headroom.
On the FM-1, align the stereo window to four bytes for the native
`dsp` kernel. The caller advances the playhead, handles track boundaries,
and clips the final mix. The cutoff is fixed for each input rate, even
during fast or reverse motion.

Choose the destination clock before decoding. `Target::Fm1` follows the
nominal DAC rate. A deck that already corrects for that clock should
instead use `Target::File44100` and treat the resulting stream as exactly
44,100 Hz. At 48 kHz input, these ratios are 125/136 and 147/160
respectively. The remainder carries across calls so fractional input
positions never drift at block boundaries.

```rust
# #[cfg(feature = "resample")]
# fn example() -> Result<(), fm1_audio::resample::Error> {
use fm1_audio::{OUTPUT_FRAMES, resample::{Stereo, Target}};

let mut deck = Stereo::new(48_000, Target::Fm1)?;
let decoded = [[0_i16; 2]; 192];
let mut block = [[0_i32; 2]; OUTPUT_FRAMES];
let step = deck.process(&decoded, &mut block)?;
let remaining = &decoded[step.consumed..];
let ready = &block[..step.produced];
assert_eq!((remaining.len(), ready.len()), (21, 128));
# Ok(())
# }
# #[cfg(feature = "resample")]
# example().expect("convert a full block");
```

The first 128 outputs need 171 inputs here, including 32 frames of
lookahead. Later blocks need 139 or 140. Ask `deck.input_needed(n)`
before reserving ring space. A short slice can prime the filter without
producing output. Keep the unconsumed suffix, refill, and continue.
At EOF, call `finish` with nonempty output until it returns zero.
Never drain between decoder packets. Mix the produced prefix with
`mix::stereo_q23`. Apply MASTER and clip only after mixing.

The filter accepts 8,000 through 44,100 Hz, 48,000 Hz, 88,200 Hz, and
96,000 Hz. Exact 44.1 to 44.1 kHz uses a lossless shift. Other conversions
use a Kaiser-windowed sinc with 32 input frames of lookahead, or 64 at
the two highest rates. All five coefficient banks together occupy
39,168 bytes of flash. One stereo history occupies 1,024 bytes of RAM.
With the default `dsp` feature the AC791N computes both adjacent filter
rows in one pass for interpolated rates. At 48 kHz, a single word load
fetches the weights for two successive stereo frames. The portable path
implements the same fixed-point operations. Mono uses the portable path
on both targets.

The 48 kHz banks share phase zero. For each other phase, the reflected
delay uses the same weights with the sample window read backwards. The
build checks every reflected pair after Q14 rounding. The 125 DAC phases
need 63 stored rows. The 147 file phases add 73 more.

By default the coefficients stay in flash. For FM-1 applications with
competing flash traffic, enable `resample-dac-ram` to include `resample`
and `dsp` and copy the DAC rows into SRAM at startup. This costs 8,064
bytes once for the entire firmware, including the shared zero phase.
All decks use the same immutable rows and keep independent histories.
The remaining file rows stay in flash. No caller initialization is needed.

#### Frequency response

The filter trades some top-octave bandwidth for alias rejection. At the
four rates below the design passband ends at 18.5 kHz and the stopband
begins at 22.05 kHz. Lower input rates scale both edges by the input rate
divided by 44,100. These are mean gains of the quantized software filter
over 2,500 DAC frames, measured with a sine and cosine pair at 24,000
PCM16 units of peak amplitude. The analog output is outside this test.

| Input to `Target::Fm1` | 18 kHz | 20 kHz |
| --- | ---: | ---: |
| 44.1 kHz | -0.005 dB | -3.31 dB |
| 48 kHz | -0.002 dB | -3.48 dB |
| 88.2 kHz | -0.001 dB | -3.30 dB |
| 96 kHz | -0.003 dB | -3.48 dB |

#### Measuring conversion cost

Run `./fm1/scripts/build-example.sh resample-bench` for a silent test.
Each row checks asymmetric stereo samples including the drained tail,
then measures the slowest of 20 steady 128-frame blocks in 24 MHz ticks.
That spans all 2,500 phases at 44.1 kHz. Amber means conversion alone
took at least one DAC block. Green still needs a margin for decoding,
mixing, interrupts, and the DMA copy. Prepare blocks outside the audio ISR.

Build `./fm1/scripts/build-example.sh resample-bench-ram` for the same
test with the DAC rows in SRAM. The two images show FLASH or RAMF above
the results. Each times one complete stream, including history, phase
updates, and rounding. Neither generates competing traffic on CPU1.

#### JL_SRC

`resample::jl_src::JlSrc` schedules one stereo job at a time on a
caller-supplied `Controller`. Keep an independent `jl_src::Stream` per
deck. Submit input and output slices, then poll the transfer from the
producer. The controller stages PCM16 and filter memory in its own
storage. Completion reports input consumed and output produced, in
frames. `Controller::validate` can reject an unsupported rate before
launch without interrupting the other deck. A failed launch, uncertain
completion, or abandoned transfer blocks reuse of that engine.

The current BSP has no live JL_SRC controller. The device's DMA bounds,
clock setup, and idle acknowledgement still need verification. The
software converter and benchmark leave that peripheral disabled.

## License

Licensed under the [MIT License][mit].

This crate enables the BSP’s MPL-2.0 audio driver. See the
[BSP license section][bsp-license] for its upstream source.

### Contribution

Unless you explicitly state otherwise, you license contributions you
intentionally submit to this crate under the [MIT License][mit].

[dsp-probe]: https://github.com/jvitkauskas/pi32v2-isa/tree/058b89bb835d12b194a9f13f51ec153c1d6cc24b/hw/fm1-2026-11-15-excprobe
[crate-badge]: https://img.shields.io/crates/v/fm1-audio?logo=rust
[crate]: https://crates.io/crates/fm1-audio
[docs-badge]: https://docs.rs/fm1-audio/badge.svg
[docs]: https://docs.rs/fm1-audio/
[ci-badge]: https://github.com/fm1-rust/fm1-rust/actions/workflows/fm1-audio.yml/badge.svg?branch=main&event=push
[ci]: https://github.com/fm1-rust/fm1-rust/actions/workflows/fm1-audio.yml
[chat-image]: https://img.shields.io/badge/discord-join_chat-blue.svg
[chat-link]: https://discord.gg/2yUMXqcHpk
[audio-clock]: https://github.com/fm1-rust/fm1-rust/blob/main/docs/audio-clock/README.md
[teardown]: https://note.com/kurogedelix/n/n225a8e2374cd?hl=en
[specs]: https://www.cuvave.com/product?id=fm-1
[mit]: https://github.com/fm1-rust/fm1-rust/blob/main/fm1-audio/LICENSE
[bsp-license]: https://github.com/fm1-rust/fm1-rust/blob/main/fm1/README.md#license

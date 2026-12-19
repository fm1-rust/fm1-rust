# FM-1 audio clock

Use [`fm1::audio::FRAME_RATE`](../../fm1/src/audio.rs) for the stock
ALNK0 output. Each stereo frame takes **544 TIMER4 ticks**. With a nominal
24 MHz crystal, that gives `24,000,000 / 544 = 750,000 / 17` frames per
second, about 44,117.647 Hz. Keep the fraction when converting musical
time to frames and carry fractional frames across block boundaries.

## What a 44,100 Hz assumption costs

The ratio of the nominal DAC rate to 44,100 Hz is exactly
`(750,000 / 17) / 44,100 = 2,500 / 2,499`. That is 400.16 parts per
million (ppm) fast. An oscillator tuned for 44,100 Hz sounds
`1,200 x log2(2,500 / 2,499)` cents sharp, about 0.69 cents.

At 120 BPM, 48 bars of 4/4 last `48 x 4 x 60 / 120 = 96` seconds.
A sequencer assuming 44,100 Hz schedules 4,233,600 frames. At the nominal
FM-1 rate those frames take `4,233,600 x 544 / 24,000,000 = 95.9616`
seconds. The next downbeat arrives **38.4 ms early**. This error scales
to 24 ms per minute, or 240 ms in ten minutes.

The [USB audio descriptor](../../fm1/src/usb_midi/control.rs) advertises
44,100 Hz. The [capture driver](../../fm1/src/usb_midi/capture.rs) varies
the packet size to follow the DAC and correct for FIFO occupancy. The test
below uses USB-MIDI only. It measures the DAC feed upstream of any host
audio buffering or sample rate conversion.

## Ten-minute measurement

On 2026-12-18 a black FM-1 (chip ID `0x6f01`) played silence through
ALNK0 with 128 stereo frames per DMA half. A Mac collected
[601 observations](black-fm1.csv) over USB-MIDI, including the baseline.
The diagnostic used the stock BSP clock setup from
[`fe2f792`](https://github.com/fm1-rust/fm1-rust/commit/fe2f7926a5560a3681e9f26ddb7a7a5e6ec178ee).

The firmware counted each observed half release once. It extended the
32-bit TIMER4 counter by summing wrapping differences between consecutive
releases. It discarded runs with a late refill, a polling gap over 1 ms,
or a release interval outside 2 to 4 ms. It never inferred a missing
release from the proposed divider.

| Quantity | Result |
| --- | ---: |
| Completed DMA halves | 206,814 |
| Stereo frames (128 per half) | 26,472,192 |
| Elapsed TIMER4 ticks | 14,400,872,490 |
| TIMER4 ticks per frame | 544.00000159 |
| Rate from first and last USB midpoints | 44,119.8524 Hz |
| Rate fitted to all 601 midpoints | 44,119.8950 Hz |

The counters test the divider without using the Mac clock. At 544 ticks
per frame the predicted total was 14,400,872,448 ticks, just 42 ticks
below the observation. Across the entire capture, the difference
`timer4_ticks - 544 x 128 x halves` stayed between -95 and +83 ticks.
A single missing half would change that difference by about 69,632 ticks.

## Checking the host comparison

For each request the firmware waited for an empty release latch and then
the next release. The Mac timestamped the request before sending it and
the matching reply on receipt. This brackets the release even when the
two USB directions have different delays.

For each CSV row, let `F = 128 x halves`. Convert `host_send_ns` and
`host_receive_ns` to seconds to get `s` and `r`. Fit a straight line to
the midpoint `(s + r) / 2` as a function of `F` with a free intercept.
The reciprocal slope gives the fitted rate in frames per host second,
50.95 ppm above the nominal FM-1 rate. Using only the 40 exchanges shorter
than 1 ms gave 44,119.8947 Hz.

For any two rows `i < j`, the longest possible interval is `r[j] - s[i]`
and the shortest is `s[j] - r[i]`. Divide the frame difference by each
duration to bound the rate. Assuming a constant relative rate, intersecting
all 180,300 pairs gives **44,119.8302 to 44,119.9454 Hz**, or +49.48 to
+52.10 ppm relative to the nominal FM-1 rate.

This remaining offset amounts to about 30 ms over ten minutes for this
board and Mac. Neither clock was independently calibrated. The measurement
supports the 544-tick divider and gives no basis for applying a fixed
50 ppm correction to other devices.

# `fm1`: Board Support Package for the M-VAVE FM-1

[![crates.io][crate-badge]][crate]
[![docs.rs][docs-badge]][docs]
[![Build status][ci-badge]][ci]
[![Project Chat][chat-image]][chat-link]

A `no_std`, allocation-free board support package for the M-VAVE FM-1.
Pass a function of type `fn(fm1::Board) -> !` to `fm1::entry!`. Startup sets
up the CPU0 stacks, initializes RAM and hands the application exclusive
ownership of the board peripherals. The application supplies its panic handler.

```rust,no_run
use fm1::{Board, embedded_hal::{delay::DelayNs, digital::StatefulOutputPin}};

fm1::entry!(app);

fn app(mut board: Board) -> ! {
    loop {
        let Ok(()) = board.panel.led().toggle();
        board.timers.delay_ms(500);
    }
}
```

With an external runtime, acquire the peripherals once with `Board::take()`
in its CPU0 initializer. This starts the timers and leaves interrupt setup to
the caller. Bind TIMER5 and call `board.timers.on_interrupt()` in its handler
to maintain the tick count. [The FM-1 RTICX crate][fm1-rticx] uses this
entry path.

## Reset and panic checks

If the PAC is already claimed, `Board::take()` returns `None`. The
`fm1::entry!` path runs once after the CRT clears RAM and has no caller
to recover the board. A duplicate claim there stops CPU0 with interrupts
masked at `fm1_board_claim_halted`, before driver setup. Inspect that PC
in the ELF to distinguish the halt from an application panic.

CI links the `startup-no-panic` example with the firmware profile and
an intentionally undefined panic target. A surviving reference to the
panic handler fails the link. The example retains the CPU1 hold routine,
both board constructors, TIMER5, the loader identity and version readers,
the reset snapshot, one TRS MIDI read, and display initialization. It
also retains audio startup, two timed 128-frame refills, and shutdown. This
checks the optimized pi32v2 image for that feature set. Applications and
other driver operations can still panic. A stalled clock can still block
a delay.

The `board-claim` interpreter check starts both blink and the link fixture
with poisoned SRAM. It checks the CRT's `.data` copy and `.bss` clear,
verifies the TIMER5 vector and priority, then reenters `main` with the
claim intact and peripheral registers unmapped. Only the named halt with
interrupts masked passes the second entry.

## Board peripherals

Board startup claims [`wl82-pac`](../wl82-pac/) once on CPU0. Let the
BSP make that claim. Calling `wl82_pac::take()` first prevents the board
from starting. Move the board fields into their tasks. For example,
`board.display` owns SPI1 and `board.timers` owns TIMER4 and TIMER5.
`board.timer2` is an independent [WL82 HAL](../wl82-hal/) handle. Move
it into an alarm before or after moving `board.timers`. With `bluetooth`
enabled, `board.radio` owns WL82 startup, the BLE baseband, and the RNG.

The HAL programs TIMER4 and TIMER5. The BSP sets the crystal frequency,
routes interrupts, and keeps a 100 Hz clock. With an external runtime,
`board.timers.with_panel_scan_rate()` selects a 100 us column interval.
Call `Timers::on_interrupt()` on every TIMER5 interrupt. It returns true
once per 100 columns, when a 10 ms tick elapses. An application using
only `DeadlineClock` for async delays can own the BSP timers directly
and leave the RTICX `Clock` queue uninitialized.

The BSP splits GPIO banks A, B, and C through the [HAL](../wl82-hal/#gpio).
It sets the panel selector's idle levels before enabling the outputs and
preserves the bootloader's PB5 headphone input. The scanner controls
the multiplexed rows directly. Only CPU0 writes these banks. Each
shared register update saves and restores the local interrupt mask.

The display and codec share port C. Startup separates the display
lines (PC7 through PC10) from the audio lines (PC0, PC1, PC2, and PC6).
Each driver configures its pins only when started. The SPI1 driver owns
the chip select and data/command outputs across DMA transfers, including
when a caller drops an asynchronous wait.

The PAC also describes peripherals whose drivers still use the existing
MMIO paths. The BSP reserves those blocks too. In particular, neither
the DMA priority block nor the DCP copy engine is available as a spare
DMA channel. The [register notes](../wl82-pac/README.md) document the
sources and remaining uncertainties.

`fm1::identity::chip_id()` reads the full WL82 register. For m-bootloader,
compare `identity::bootloader()?.board` with `identity::FM1_BOARD` and use
`version()` for the optional build string. Startup saves the 48-byte
[identity record][loader-spec] before the application reuses the loader's
RAM. A direct boot can leave a stale record. Neither observation qualifies a unit
for DMA. `identity::core_id()` reports the executing core. All three hardware
queries return `None` on the host.

| Handle | Interface |
| --- | --- |
| `board.panel` | Borrow the PLAY/STOP indicator as an `OutputPin` or `StatefulOutputPin`. Its `set_color` method selects amber (default) or green. Sampling the active-low button briefly blanks the indicator and restores its color and on/off state. |
| `board.panel.into_controls()` | Scan 14 panel buttons, 27 piano keys and their indicators, seven encoders, both PLAY/STOP LED channels, and the 10-bit MASTER potentiometer. |
| `board.panel.into_touch_controls()` | Scan the same panel with per-key strike velocity and polyphonic aftertouch. |
| `board.panel.into_matrix()` | Select one of 11 columns, sample six switch rows or drive the four LED rows. The application controls scan timing and debounce. |
| `board.timer2.into_alarm()` | Stop TIMER2 and clear any retained interrupt. Arm it in 24 MHz crystal cycles. |
| `board.timers` | TIMER4 provides a 24 MHz cycle counter and `DelayNs`. TIMER5 counts 10 ms ticks. |
| `board.display.init()` | Initialize the 240 × 240 ST7789 LCD. `write_rect` sends big-endian RGB565 pixels by DMA. `write_rect_buffered` lets drawing overlap the last transfer, `flush` waits for it, and `fill_rect` repeats a solid color from SRAM. |
| `fm1::display::sd::SdSpi` | With the `m-card` feature, share the LCD's SPI1 with a microSD card on the m-card adapter. |
| `board.headphones` | Read the raw PB5 jack switch with `is_inserted()` or `InputPin`. |
| `board.take_power()` | Read the 5 V detector, charger and boot reset flags. Arm or feed the watchdog and reboot the instrument. For battery level, enable PB1 sampling on either panel scanner. |
| `board.trs_midi.into_rx()` | Receive raw MIDI bytes from the TRS input. Optional features provide a `midly` event adapter and blocking `embedded-io` reads. |
| `board.radio` | With the `bluetooth` feature, select Bluetooth once per boot with `board.radio.bluetooth()`. |
| `board.take_storage()` | With `flash-storage`, save and restore independent byte records. The default layout holds two records of up to 3,584 bytes each. |
| `board.take_cache_ram()` | Use 1 to 7 of the eight 4 KiB data-cache ways as extra SRAM with `into_words(ways)`. Each word is tested first. For CPU0 only, with CPU1 held. Large constant tables in flash become slower to read. |
| `board.take_usb()` | Claim USB0 once for a USB device or a USB drive host. |
| `board.audio.into_stream()` | With the `audio` feature, consume the port and stream signed Q23 stereo samples to the DAC through ALNK0. |
| `board.take_fft(&STORAGE)` | With the `fft` feature, claim the shared FFT and vector engine once before moving the board fields. |

Call methods that borrow the whole board, such as `board.take_usb()`,
before moving `board.audio`. The stream owns ALNK0 and the codec pins.
The [HAL](../wl82-hal/) programs channel 3. The BSP checks the PLL,
sequences the pins, and reserves both DMA halves in SRAM until reset.
Dropping the stream requests a stop and drives the data line low.
Forgetting it can leave DMA running. Neither operation makes the port
available for a second start.

Use `fm1::audio::FRAME_RATE` for tuning and sample-based timing. The stock
ALNK0 clock runs at 24 MHz / 544 (about 44,117.647 stereo frames per second).
A [ten-minute hardware measurement][audio-clock] found 544.000002 TIMER4
ticks per frame. The USB audio input advertises a nominal 44,100 Hz.

By default audio consumes 256 stereo frames about every 5.8 ms. Use
`board.audio.into_stream_with_frames::<128>()` for 128 frames per half
(about 2.90 ms). Submit a prepared block with `try_write`, or use
`try_write_with` to render when the next half becomes available.

An interrupt can stay pending while DMA crosses both halves. The driver
checks the active half and looks for a new pending event before and after
copying. A long blocking LCD transfer can miss the refill deadline and
cause old samples to repeat. `Refill::Late` reports a missed deadline
during preparation or copying. A copy already in progress can be partial.
Use `try_write_with_interval` when the application also needs to know how
many DAC halves elapsed between refills. The callback can use that count
to skip expired audio before it prepares the released half.

Supply your application's USB vendor ID, product ID and descriptor strings
to either safe constructor. On the current AC791N BSP, `try_into_midi` returns
`UsbError::DmaProtectionUnavailable` and leaves USB detached. The instrument
can continue playing locally. `into_midi` panics on the same error.

Bench firmware with an independently qualified board and host can still use
`unsafe { port.assume_midi_dma() }.into_midi(identity)`. The bench must
establish receive bounds and CPU ownership for both EP0 and EP1, including
after reset or host replacement.
[Measurements and bench qualification](../docs/usb-dma/README.md#qualifying-normal-midi-on-the-fm-1)

On a qualified FM-1, the `usb-midi-copy` feature also provides
`unsafe { port.into_midi_with_dma_copy(identity) }`. USB0 keeps its endpoint
addresses, and the WL82 copy engine moves packets to and from private staging.
The board integration supplies the USB write bound and exclusive use of a copy
engine whose completion retires its memory accesses. See the
[hardware measurements and activation contract](https://github.com/fm1-rust/fm1-rust/blob/741339e6a254c68831ab417e4031595b611fd28a/docs/usb-dma/copied-midi.md).

With `async-usb`, bind
`fm1::usb_midi::on_usb0_interrupt` to CPU0's USB0 controller interrupt (IRQ 9)
and call `device.wait_for_activity(&mut delay).await` in the owning task.
The `embedded_hal_async::delay::DelayNs` provider handles attachment and retry.
After a wake, check `device.session()`, receive packets, and retry pending sends.
The owning task can also copy `device.status()` to a display task. It reports
the current enumeration stage, bus resets and retries, the last SETUP and
rejected request, and the register that last timed out. Reading the snapshot
performs no I/O, so a display can diagnose attachment before a host opens the
MIDI log.
The task can also wake on locally produced output. The driver checks the two
trailing SRAM guards during service and every 100 ms while waiting for an IRQ.
An intact guard keeps that wait pending. A changed guard or an observed
oversized normal packet count detaches USB0 and invokes the panic handler.

With `usb-midi-copy`, a panic handler can read `usb_midi::copy_fault()`
without borrowing the device. It records the first failure and its original
register value, calibration pattern, or guard offset. On CPU0,
`copy_fault_status()` samples the live DMA control register after detach
and issues the receive barrier on a clean completion. Even a late completion
leaves the buffers quarantined. The report lasts
until reset. Applications own any persistent crash record.

### FFT hardware

Enable `fft` for the AC791N integer FFT. Prepare `fft::Plan::real` or
`fft::Plan::complex` at startup. The constructors return `None` for
lengths absent from the SDK tables and for two disputed schedules.
The 10-point complex inverse and 960-point real forward differ in
bit 4 between the archive and the public SDK. The opposite directions
remain available.

For a maximum length N, reserve a static `fft::Storage` with
N + 2 words for real FFTs or 2N for complex
FFTs in ordinary internal SRAM. One allocation serves both directions
and every smaller supported transform that fits.

The engine divides inverse results by the largest power of two P at
most N. To recover a unity-gain round trip, apply P/N once. At 160
points P = 128, so the correction is 4/5. At 240 points it is 8/15.
Scale before submission to leave headroom for signed 29-bit results.

The completion limit counts register reads. Measure a suitable limit
on the board before putting the driver on an audio deadline. A timeout
permanently quarantines the storage until reset, including after a late
completion. The handle may move to CPU1. Do not also run a vendor FFT
or vector driver on either core.

The [recorded FM-1 runs](https://github.com/joakimeriksson/fm1-emu/blob/80943d68cb508865701e057a755be468e51d8837/tests/hwdsp/fm1.txt)
use separate buffers. To check the in-place path on a board, build
`./fm1/scripts/build-example.sh fft-smoke` and load
`target/firmware/fft-smoke.fwsc`. The test starts with the 128-point
real pair. It checks a pulse and a dense frame for each of the 72
accepted configurations, including the 2048-point jobs. Each submission
has at least 16 guard words on both sides of its exact DMA footprint.

Look for `FFT PASS 72/72` and the maximum absolute error. A guard
change, driver error, or difference above four integer units stops
the run and leaves the first failure on screen. Press PLAY to return
to download mode. These symmetric inputs check gain and buffer bounds.
They cannot distinguish the sign of the Fourier exponent or qualify
the two excluded schedules.

### USB-MIDI SysEx

Feed packets in order to `usb_midi::SysEx::<N>::push`. Capacity and returned
frames include F0 and F7. Interleaved clock packets leave a partial message
intact. Reset the receiver and drop pending replies when the USB session changes.
The updater and USB log share the cable-zero packet format.

```rust
use fm1::usb_midi::{PacketBuffer, SysEx, SysExPackets};

let frame = [0xf0, 0x7d, 1, 0xf7];
let mut tx = SysExPackets::new(&frame).unwrap();
let mut rx = SysEx::<4>::new();
let mut buffer = PacketBuffer::default();
// A busy endpoint can accept only a prefix. Retry from the same iterator.
assert_eq!(tx.send_with(&mut buffer, |_| 1), 1);
assert_eq!(rx.push(buffer[0]), None);
assert_eq!(rx.push(tx.next().unwrap()), Some(frame.as_slice()));
```

For a task that owns a reply across polls, encode directly into
`SysExTx<N>`. A busy endpoint leaves the pending bytes intact. While
`frame_open()` is true, defer other messages on the cable except real-time
events. Call `reset()` on a session change.

```rust
use fm1::usb_midi::{PacketBuffer, SysExTx};

let mut tx = SysExTx::<64>::new();
assert!(tx.try_encode(|out| {
    out[..4].copy_from_slice(&[0xf0, 0x7d, 1, 0xf7]);
    4
}));
let mut buffer = PacketBuffer::default();
tx.send_with(&mut buffer, |_| 1);
assert!(tx.frame_open());
tx.send_with(&mut buffer, |packets| packets.len());
assert!(!tx.pending());
```

### Stereo USB audio capture

The `usb-audio-capture` feature adds a UAC1 audio input alongside the normal
USB MIDI bulk endpoints. On qualified hardware, pass static `CaptureBuffer`
storage to `UsbPort::into_midi_with_audio_capture`. Use the returned MIDI
device normally and give the `CaptureWriter` to the renderer. Its
`write_q23` method accepts interleaved left/right frames and never waits for
USB. Check the returned frame count to detect a short write. The host
receives signed little-endian 16-bit PCM at nominal 44.1 kHz.

USB0 uses EP4 IN for one isochronous packet per millisecond. Service USB0
interrupts promptly or poll faster than 1 kHz. The 512-frame CPU FIFO
starts capture at 192 frames and leaves room for 128-frame DAC blocks
during brief gaps in polling. Mean fill steers a fractional clock so that
each packet carries 44 or 45 stereo frames (176 or 180 bytes). EP4 still
reserves 184 bytes. Opening, closing, or resuming the stream discards stale
audio and resets the clock. DMA reads a separate permanent TX buffer.
The constructor documents the extra EP4 and copy-engine requirements.

On the tested black board revision, the `usb-audio` example plays a 441 Hz
tone on the left and an 882 Hz tone on the right through headphones and USB.
Select **FM-1 Stereo Test** as a recording input. Press PLAY for download mode.

### Embassy USB devices

Connect the black FM-1 to a computer with a USB data cable. The
[`usb-check` menu](https://github.com/fm1-rust/fm1-rust/tree/main/tools/usb-check)
runs all three examples in one image and exports their counters. Tap
HOME to change modes. Eject the disk before leaving it.

For a single example, use `./fm1/scripts/build-example.sh NAME`.
These bench images share the development USB ID. Disconnect between images.

- `usb-instrument` sends the 27 piano keys on MIDI channel 1 and exposes
  **FM-1 USB Instrument** as a stereo recording input. Start with MASTER
  down. It controls the local monitor and leaves the USB level unchanged.
  Record at 44.1 kHz while playing chords. The left 441 Hz and right
  882 Hz tones stay fixed. A green PLAY lamp indicates configuration.
  Incoming channel 1 notes light the matching keys without MIDI echo.
  Run `fm1 log` to read recent key counts. Press PLAY to exit.
- `usb-serial` prints key, encoder, and MASTER events. On macOS find the
  port with `ls /dev/cu.usbmodem*` and run `screen /dev/cu.usbmodem1234 115200`
  with its actual name. PLAY turns green when the terminal asserts DTR.
  Hold PLAY for two seconds to exit.
- `usb-export` presents a read-only 4 MiB FAT16 disk named **FM1**.
  Copy `INFO.TXT`, `LOGS.TXT` (the boot supply result), and `PRESETS.BIN`
  (bytes 00 through FF repeated four times). Eject, then press PLAY.
  To serve application data, pass three immutable slices to
  `usb_midi::export::ExportVolume::new`. Keep that snapshot for the
  entire mount. The example never reads or writes the board's flash.

Enable `usb-embassy` and review the safety contract of
`UsbPort::into_embassy` before connecting the hardware. The CPU0 owner
retains the port while Embassy borrows a driver. Poll the bus and classes
in the foreground with USB0 interrupts masked. This driver requests a
new poll while waiting. Keep it out of interrupt-priority tasks.

Embassy handles enumeration, class requests, and the MIDI, CDC-ACM, and
mass storage protocols. These three classes compete for EP1's single bulk
pair. CDC also uses EP2 IN. The `usb-audio-capture` feature adds a UAC1
source on EP4 IN that can run alongside MIDI. Both drivers reserve 184 bytes
and send 176 or 180 bytes per audio packet. The synchronous MIDI API and
firmware updater continue to use the existing driver.

### USB role detection

One image can use USB0 as a [drive host](#usb-drive-host) or a MIDI
device for [Firmware Hub updates](#firmware-hub-updates). The roles
share one controller. Either peer can arrive after boot, and unplugging
it lets the application choose again without restarting the board.
Fixed-role applications can continue to use the port directly.

Enable `usb-host` for the experimental probe. It disconnects any pull-up
left by the loader and selects the 48 MHz PLL used by both USB drivers.
The PHY checks both data lines and looks for an
external D+ pull-down while the USB protocol engine stays in reset.
Keep TIMER4 running and call `poll` on CPU0 at least every 5 ms. An empty
port stays pending indefinitely. Scan the panel and service other tasks
between calls.

```rust
# #[cfg(feature = "usb-host")]
fn observe(
    port: fm1::usb::UsbPort,
    mut service: impl FnMut(),
) -> (fm1::usb::UsbPort, fm1::usb::Attachment) {
    let mut probe = port.probe();
    loop {
        if let Some(observed) = probe.poll() {
            return (probe.into_port(), observed);
        }
        service();
    }
}
```

Allow 25 ms for the pads to settle, then 100 ms of matching samples per
change. Each change is reported once. `into_port` removes the pull-downs
while retaining the USB0 claim. Dropping the probe detaches USB0 and
releases the claim.

| Observation | Suggested action |
| --- | --- |
| `FullSpeed` (D+ high) | Try the storage host. Enumeration determines whether the peer is a supported drive. |
| `None` | Keep polling. An empty socket at boot or an unchanged signal needs no action. |
| `Detached` | The previous peer is gone. Keep polling for either role. |
| `HostPullDown` (both low with an external D+ pull-down) | Try MIDI device mode. A computer must configure the device before the choice is final. |
| `LowSpeed` (D- high) | Stay detached. The storage driver needs a full-speed device. |
| `Unstable` | Keep polling the same probe. Check `is_unstable()` for recovery. A fault alone never signals removal. |

**Leaving host mode.** For a mounted drive, check the Embassy port's
`disconnected().await` between operations. Handle I/O failure during a
transfer, too. Discard the pending operation, files, volume, and bus
before calling `host.into_port().probe()`. For a single read, use
`host.into_port().probe_after(Attachment::FullSpeed)` to wait for a
change without repeatedly mounting the same drive. A different signal
can qualify even if the empty interval was brief. Two sticks with the
same signal need an observable removal or a manual rescan.

**Leaving device mode.** A charger can also present a pull-down. Bound
every unconfigured interval, including after a bus reset or
`SET_CONFIGURATION(0)`. Without configuration the driver cannot infer
removal from silent frames alone. Call
`midi.poll_for_disconnect()` in place of `midi.poll()` about every
millisecond. A gap over 5 ms restarts the 100 ms removal check during
suspend. On removal, controller failure, or configuration timeout,
discard queued messages and resume with `midi.into_port().probe()`.
While configured, a pause in USB frames can mean suspend. During suspend
the detector tests whether the host still pulls D- low. Keep servicing
MIDI so the same computer can resume.

The MIDI session number changes on reconfiguration and suspend, even
across driver replacements. A retained updater or log can therefore
discard partial requests and busy replies on the next active poll.
Discard application queues on session changes, too. The 32-bit sequence
wraps. Never retain session state across a full cycle or a reboot.
The synchronous audio capture writer can outlive the device. Changing
roles drops its stream, so a new capture device needs another static
buffer. The Embassy audio source can instead borrow a FIFO per session.

Finish writes before a planned removal. A cancelled write has an unknown
outcome. Keep USB0 dedicated to the updater throughout an installation.

The probe supplies no VBUS and establishes no DMA bounds. Follow the
selected driver's safety contract. Verify the pad readings on your board
with the [USB role diagnostic](https://github.com/fm1-rust/fm1-rust/tree/main/tools/usb-check#usb-role-detection)
before relying on automatic selection. Keep a manual way to reach the updater.

### USB drive host

Enable `usb-host` to read a USB drive on CPU0. The same `usb::UsbPort`
selects either host or device mode. Existing imports of `usb_midi::UsbPort`
still work. The separate `fm1-usb` crate runs on a computer.

**Power the stick externally.** Attach one stick directly through a powered
OTG adapter. The FM-1 cannot supply VBUS. This driver supports full-speed
USB with 64-byte bulk endpoints. It does not enumerate hubs.

The BSP implements the `embassy-usb-driver` controller, allocator, and pipe
traits. [`fm1-fat32`](../fm1-fat32/README.md) uses `embassy-usb` 0.7 for
enumeration and SCSI commands over Bulk-Only Transport. It opens logical
unit zero on a drive with 512-byte blocks. Enumeration uses a 320-byte
configuration descriptor buffer.

The default port accepts only read commands. The experimental
`usb-host-write` feature lets a caller authorize one WRITE(10) with a
specific starting sector and count or one SYNCHRONIZE CACHE(10). The
port checks the sector range, command byte count, and data length.
The FAT32 adapter handles
these commands through its [opt-in USB writer](../fm1-fat32/README.md#usb-writes).
Use expendable media for hardware qualification.

Read the safety contract on `UsbPort::into_storage_host` before enabling
the host. A 64-byte USB packet limit alone cannot establish DMA bounds.
The port owner must qualify the board and attached devices, including reset
and disconnect behavior. The polling host uses separate permanent buffers
for control and bulk DMA. EP0 shares one buffer for both directions. Its TX
reads must retire before the next RX or CPU reuse, even across a reset.
No peripheral receives a pointer into a caller's slice.

For polling, leave USB0 interrupts masked, keep TIMER4 running, and run
the host below time-critical tasks. Obtain a new `host.embassy_port()` and
`fm1_fat32::usb::BusState` for each attempt. Discard the mount and all
cursors on removal, transfer failure, or cancellation. A cached read alone
cannot detect removal. Use `Port::disconnected` between operations.

The default bulk deadline is 500 ms per packet. Both examples opt in to
`with_bulk_in_probe()` to observe a pending receive for up to two seconds
total. The [browser](../fm1-fat32/README.md#usb-browser) remounts after an
I/O error. The [diagnostic](../fm1-fat32/README.md#usb-diagnostic) keeps
the failed transfer details on screen until PLAY.

#### Experimental interrupt-driven bulk IN

Enable `usb-host-irq` and opt in with the unsafe
`UsbPort::into_interrupt_storage_host` constructor. The original constructor
keeps polling. Use a qualified board, a powered drive and a disposable
test image. This path still needs physical qualification.

- Reset any retained USB0 loader enables before enabling the vector.
  Bind CPU0 USB0 (IRQ 9) only to `fm1::usb_host::on_usb0_interrupt`.
  Do not chain the USB MIDI handler. Keep other USB sources masked.
- Provide a CPU0 critical section that restores the prior interrupt mask.
  Keep TIMER4 running. Call `fm1::usb_host::on_usb0_tick` from an independent
  CPU0 timer every 1–10 ms. Use a real interrupt-safe task waker that pends
  dispatch. Do not poll the reader from either interrupt.
- Use `host.with_port_async(async |port| { ... })` for one connection or
  `host.with_port(|port| { ... })` with a synchronous executor. Inside the
  callback, use the borrowed port directly for enumeration. A new scope
  needs new bus state. Keep the extended late-packet probe on the polled
  host. EP0, OUT and one-packet IN requests still poll.
- Check `port.bulk_in_stats()` for IRQ and timer-assisted packets. A falling
  reserve with many assists warrants checking the vector, CPU0 interrupt
  latency and SIE enables. Ordinary drive waits can also delay packets.
- If coalescing self-wakes with a local waker, check `port.bulk_in_armed()`
  after a pending poll. While armed, repoll with the real task waker
  before yielding. Otherwise continue locally within a fixed budget and
  explicitly wake the task on exhaustion. The snapshot can go stale.

The schedule follows the AC79 SDK's
[host dispatch](https://github.com/HQWYFHJQ/fw-AC79_AIoT_SDK/blob/0617f4cc09685332aaf1104893718291c54ee5bb/apps/common/usb/usb_host_config.c)
and [bulk callback](https://github.com/HQWYFHJQ/fw-AC79_AIoT_SDK/blob/0617f4cc09685332aaf1104893718291c54ee5bb/apps/common/usb/host/usb_bulk_transfer.c).
One command remains outstanding. The interrupt can consume and rearm one
packet per invocation, up to 64 packets per 4 KiB batch. The BSP retains
INDEX=1 throughout. The handler requires the EP1 cause and a fresh clean
RxPktRdy. The watchdog can check the same CSR independently after 8 ms.
A retry preserves the original 500 ms packet deadline. A silent transfer
therefore ends at the first watchdog check after expiry, assuming both
clocks advance. Only the task can start a further batch.

The [hardware run and ownership model](../docs/usb-dma/fm1-usb-irq8-soundness.md)
describe the evidence for shared DMA and the remaining assumptions.
INPUT is 2 KiB. CONTROL is 4 KiB in IRQ builds, and polling uses its first
2 KiB. Both arrays have fixed roles for the entire attachment.

For an explicit eight-sector READ(10), `usb-host-command` optionally
extends the loan to both wrappers. The
[whole-command experiment](../docs/usb-dma/usb66.md) follows
[substatica’s FLUTTER on the FM-1](https://github.com/substatica/flutter-fm1/blob/27bcdef17658a3ef5937696aa4f95e86138a74bf/docs/DESIGN.md#L266-L283).
USB0 can retire all 66 packets. The task submits the CBW, validates the
CSW and copies staging to the caller. Use the same waker handoff during
all three phases. Other transfers retain the schedule above.

With [`usb-host-queue`](../docs/usb-dma/usb66q.md) the task can also lend
an exclusive permanent cache page and specify one successor. USB0 checks
each status before advancing. A withdrawn operation keeps its controller
until the last submitted command retires. Use the capacity-checked
`fm1-fat32` wrapper and keep polling the owner through withdrawal.

| Attachment | INPUT | CONTROL |
| --- | --- | --- |
| Polling | EP1 RX | EP0 RX and TX |
| IRQ | EP1 RX and EP0 RX/TX in turn | CPU-only packet staging |

EP1 TX keeps its 68-byte allocation in both modes. MIDI storage is separate.
Every RX, including a rejected packet and its trailer, retains the entire
2 KiB budget. IRQ setup programs the shared address under reset. SETUP and
status OUT use that same address. No mid-transfer remapping is needed.

The active pipe removes the controller from the port. Even a completed
batch excludes EP0 until the reader takes it. A clean ready bit, a valid
count and SSYNC authorize copying up to 64 bytes to CONTROL. Release
precedes accounting and rearm. Only the task copies a retired prefix to
the caller. A 4 KiB READ(10) uses one batch of 64 packets, so the data phase
needs no task intervention. The task drains one packet per critical section.
A cancelled or failed drive read invalidates the destination as a whole.

This mode requires hardware qualification of the shared address. Verify
EP0 and EP1 retirement across control, bulk, stall recovery and reset,
including a previous polling or MIDI session. Verify that no idle endpoint
accesses the shared address. Also check that reissue invalidates old ready
bits. A software barrier alone cannot establish those properties.
Ambiguous failures close the interrupt gate and force detach before reuse.

Cancellation revokes interrupt access and detaches. A forgotten future
can skip cleanup. Forgetting the scope leaves its owner's loan outstanding.
Forgetting a bulk IN future leaves the read marker outstanding even when
the hardware finishes. The next borrow, role change or release of that
host detaches and panics. Forgetting the entire owner retains the exclusive
claim. The independent timer can retire an IRQ batch even if the application
never returns. It does not service forgotten polled operations. A timeout
or disconnect alone is recoverable.

Run the register replays with
`cargo test --locked -p fm1 --lib --features usb-host-irq,usb-embassy usb_host`.
The host fixture supplies the device events and can overwrite all 2 KiB
on every 64-byte packet. The Kani harnesses check the programmed addresses,
a serialized service step, revocation, batch bounds and the loan guards.
Neither establishes a silicon timing bound. Before enabling playback, compare
known sector contents with polling, inject cancellation at packet boundaries,
and check unplug, replacement and role changes. Measure worst-case CPU0
interrupt masking, audio jitter and stack use. The locked regions include
up to six timed SIE transactions on the packet path or a 64-byte task copy.

### TRS MIDI input

Use `let mut rx = board.trs_midi.into_rx();` to start UART1 on PH8 at
31,250 baud. This consumes the port, which can move independently of
`board.timers` and `board.display`. Call methods that borrow the whole
board, such as `board.take_usb()`, before moving any fields. Dropping the
receiver requests a stop. Forgetting it can leave DMA running. In both cases
the port and its SRAM ring remain reserved until reset.

`rx.try_read(&mut bytes)` returns up to 32 bytes in wire order. For a
nonempty buffer, `Ok(0)` means no bytes are ready. The raw interface
preserves every byte, including running status, real-time, and SysEx
bytes. It also implements `embedded_hal_nb::serial::Read<u8>`. With the
`embedded-io` feature, `rx.blocking()` implements `Read` and `ReadReady`.

Service the receiver every few milliseconds. The [HAL](../wl82-hal/)
latches the receive count when UART1 reports eight bytes or 1.25 ms of
silence. Up to seven more bytes can arrive without a new count, so the BSP
accepts at most 249 unread bytes in its 256-byte ring. It copies into
temporary storage and rechecks the backlog before returning any bytes.

At 10 bits per MIDI byte, the 16-bit count can wrap in about 21 seconds
of continuous input. The BSP samples the clock before arming DMA so a long
interruption immediately after startup counts toward the wrap check. If
the count is ambiguous or the backlog exceeds the budget, the driver
restarts reception and returns `RxError::Overrun` with the caller's buffer
unchanged. Release any notes held by this input and reset the parser.

Enable `fm1/midly` for `rx.into_midly()`. Its `read_events` method feeds
borrowed `midly::live::LiveEvent` values to a callback. The parser retains
running status across reads and clears it on overrun. It uses a 16-byte
SysEx payload buffer. Applications handling larger dumps can stream the
bytes through the raw interface. Channel assignments and Note On velocity
zero handling belong to the application.

Build `./fm1/scripts/build-example.sh rticx-trs-midi` for the LCD diagnostic.
Connect a MIDI source to the physical input, play a note, and release it.
**NOTE OFF** should advance even if the sender sends no subsequent notes.
The display also counts control changes, timing clocks, and overruns.
The FM-1's PLAY button returns to download mode.

[Felucca UART1 setup](https://github.com/hugelton/felucca-bsp/blob/fc4284018dc845895081c8f8e740cc207cf4b584/chip/fm1_uart.h) ·
[FM-1 receive count observation](https://github.com/zvenson/dxsloop/blob/8c1035b79d860edcb6f23556910206332669dac8/firmware/src/midi_uart.c#L10-L16)

### Bluetooth LE radio

The `bluetooth` feature gives the board one `fm1::radio::RadioPort`.
Call `board.radio.bluetooth()` to consume it and obtain a
`fm1::bluetooth::BluetoothPort`. Selection leaves the hardware idle.
When you call `BluetoothPort::start`, `fm1::radio` runs the V15 program,
measures the trims, and enables the radio path. `fm1::bluetooth` sets up
the modem, baseband, DMA, and CPU0 interrupts 29 and 45. Protocol
implementations supply a `Handler` and use `Storage` for its state.

The Bluetooth radio owns the CPU0 AES engine. A handler can borrow
it through `Radio::packet_aes` for pairing, key derivation, or packet
protection. The first engine failure prevents further use until reset.

To use TrouBLE, enable `trouble` or `trouble-peripheral` in
[`fm1-bluetooth`][ble-stack]. Its [in-process HCI controller](../fm1-bluetooth/README.md#using-another-host-over-hci)
connects the radio to `trouble-host` through `bt-hci`. The BSP itself
has no dependency on a Bluetooth protocol stack.

For a custom handler, pass a `Scan` configuration to `Radio::scan_start`.
Pass complete advertising and scan response packets to `Radio::adv_start`.
Each slice includes the two-byte header and six-byte address. Pass
`0b111` for the fixed set of advertising channels. The driver retains
both packets in CPU-owned `heapless` vectors so it can restart advertising
after a rejected connection. The WL82 sees only the fixed DMA slots.

Scanning and connected RX wait for bit 0 of the slot's
`RXBUFnCNTL` byte. The event handler checks again for a completion that
arrived after the RX interrupt. CPU0 completes all copies and cleanup
before clearing the bit, since the radio may reuse the slot immediately.

Advertising and initiating also handle unflagged reports. In
[FM-1 advertising measurements][ble-rx], both flags
stayed clear and `RXTOG` advanced past the received request. The driver
tracks each observed transition and waits for a good status, type, and
length before copying an unflagged `CONNECT_IND`. It checks the report
and toggle again and never writes to the unflagged slot.

When initiating a connection to a Hercules DJControl Mix Ultra, the
FM-1 also received interrupts and changing reports with both flags
clear. Each attempt starts with a fresh toggle cursor. A transition
selects the previous slot. The driver checks the status, type, length,
and minimum airtime before copying just the advertiser address and,
for directed advertising, the target address. It rechecks the report,
flag, and toggle before matching the peer. An incomplete report can
be retried at event end. A newer transition supersedes it.

Both unflagged paths assume
that the radio invalidates stale metadata before advancing the toggle
and leaves the reported payload stable through the copy. A one-bit
toggle can miss two transitions between samples. Host tests exercise
delayed reports and duplicate interrupts but cannot establish the
hardware timing.

For a flagged request with a separate header, the reported payload
length must be 34 bytes for `CONNECT_IND`. A shorter transfer can leave
connection parameters from the previous packet in the slot. The inline
layout supplies its own type and length.

Advertising samples the toggle again after acquiring a filled slot.
A late flag for an already processed connection request only returns
ownership. Another request with identical bytes needs a new transition.
An unflagged scan is different. Even if both samples miss the movement,
a good separate-header report with type 5, length 34, and the right
destination cannot be the old type 3, length 12 scan. Only that explicit
report can establish reuse without a transition after a scan.

Call `Radio::conn_start` once inside `Handler::connection_request` to
accept a peripheral connection. Returning from the callback or stopping
the link cancels that permission. This relies on the radio permitting
advertising TX descriptor reset at request acceptance.

Both roles inherit two discovery slots. Before resetting `RXTOG` to
zero, the driver remembers which slots it returned while accepting the
request or matching the peer and returns any other flagged slots. These
releases preserve the initial cursor at zero. A release from an earlier
unmatched interrupt does not count because the slot may have been reused.
An unflagged match leaves the slot eligible for a delayed flag.
If the initiator returns the slot its earlier toggle sample named,
the first movement past it may describe that same completion. The
driver preserves the return for that movement only. This assumes the
radio does not reuse a returned slot for another unseen discovery
report during handoff.

The discovery reports seen so far have a zero data LLID, even when
other flag bits are set. Each outstanding slot can retire one late
discovery report after setup without advancing the cursor or sequence
number. A zero LLID after the slot returned its discovery report counts
as an error. The driver assumes the WL82 does not acknowledge a reserved
LLID of zero as new connected data, even with a good status. If it does,
the software sequence number can fall behind the peer. There is also a
second assumption. An inherited slot must not report a good connected
LLID zero that looks like late discovery. Even without an ACK, treating
that report as discovery can leave the cursor one slot behind. Check
both descriptor publication and on-air acknowledgements on hardware.

When either RXSTAT error bit (`0x04` or `0x08`) is set, the driver
counts an error and releases the slot without trusting the header,
copying payload bytes, or consuming a sequence number. The cursor
advances provisionally. An initial error in an outstanding slot with
no apparent toggle movement can be a late discovery completion or a
connected error followed by a packet whose flag is still hidden. If
there is no other connected report, either slot can be first after it.
This includes a damaged slot 1 published alongside clean discovery
in slot 0. A following lone 0 with the toggle back at 0 can precede
that error, so the driver must allow 0 to be reused next.
After one slot carries data, an error in the other inherited slot can
still belong to discovery. Neither role needs to have observed the
error before handoff. The driver releases the bad report and waits for
a full pair to establish order again.

A late completion in slot zero can leave either slot first. The driver
samples `RXTOG` around the two filled flags, retrying once if it changes.
With two connected reports held, it treats the next slot to refill as
the oldest. A lone valid SN 1 waits for its predecessor. A lone valid
SN 0 can be delivered immediately. If the opposite slot then appears
alone with the toggle pointing back at it, only a valid SN 0 followed
by a valid SN 1 confirms their order. A repeat or an error in either
position leaves the order ambiguous. A full pair resolves it.

While waiting for that pair, a lone valid packet in the slot opposite
the producer toggle can still supply the expected SN. At most one
earlier report is hidden. If that report advanced the peer's sequence,
the observed packet must repeat it. This assumes retransmissions carry
the same logical payload. The driver accepts the packet once and keeps
its slot filled. When both flags appear, it retires the accepted slot
without another callback. An older valid report accounts for one repeat
across the pair. A younger report goes through normal reception.

This trades one held slot for delivery during silence. It depends on the
radio continuing to fill the other slot and on a stable full-ring toggle.
A lone error or repeat may still wait for another completion. The handler
returns without spinning. Test this behavior on the board.

Supervision uses the first observation of a filled, valid connected
descriptor, independently of packet delivery. This includes an empty
PDU, a retry, or a packet waiting for its predecessor. Each slot keeps
its credit until release or reset. A fresh event counter consumes the
accumulated activity, while a duplicate interrupt leaves it intact.
For example, a valid retry followed by silence refreshes the timer in
the retry's event only. A delayed flag cannot reveal the original
on-air event, so the driver credits the event that observes the flag.

Once aligned, the driver waits for the expected slot even when the other
flag appears first. Skipping a hidden repeat could make it look new
after the sequence bit wraps. Only a slot's own filled flag authorizes
connected reads. Unflagged discovery still uses the checks above.

This assumes each slot publishes at most one late discovery report
before its first connected completion, that a filled descriptor stays
stable until release, and that an error-free late discovery report has
a zero data LLID. The ordering model also assumes alternating slots,
including on CRC errors, and a stable full-ring toggle identifying the
oldest completion. If an error leaves the toggle unmoved, software can
wait for the wrong slot.
[Optimist's RX notes][rx-order] describe sampling
the toggle around both flags. The observed filled flags and host replays
cannot establish every publication order on silicon.

[rx-order]: https://github.com/w0ts/optimist/blob/0c8769e946f89d3a463155b0a17982fe69774558/docs/BLE-HW-FACTS.md#L257-L271

Return `Some(&scratch[..len])` from `Handler::transmit` for a complete data packet
or `None` if the queue is empty. The driver checks the header length before
copying the payload into DMA storage. When hardware releases the slot,
the driver consumes its pending acknowledgement before calling
`Handler::tx_acked`. The callback can change roles and invalidate both
slots, so the driver checks for a restart before it requests another packet.

Reopening link zero for discovery stops it before reinitializing the
control block and DMA slots. The driver waits for `STAT.BUSY` to clear,
with a separate poll limit in case TIMER4 stalls. If either limit expires,
both radio interrupts stay masked and the DMA slots remain reserved until
board reset. Check `Radio::stop_failed()` inside a callback. Implement
`Handler::stop_failed` to discard queued work after the callback returns.
A failure during initialization returns `StartError::StopFailed`.

Radio delays and timestamps use the free-running 24 MHz TIMER4 counter.
They are independent of the TIMER5 panel scan rate. At startup the radio
clears bits 15 and 14 of `CLOCK.CLK_CON1` with the same interrupt-masked
update used by the USB and UART drivers. The mask follows the existing
WL82 startup sequence. Other settings of these bits remain unverified.

The radio measures a fresh trim record in SRAM at startup. Its 64-byte
payload is followed by a little-endian CRC-16/XMODEM checksum and two
reserved bytes. The record tests use fixed inputs and outputs from the
previous encoder so they run without RF hardware.

For BLE MIDI, add [`fm1-bluetooth`][ble-stack] with its default `fm1`
feature. This enables `fm1/bluetooth` and provides the `BluetoothExt`
trait for the selected `BluetoothPort`.
Call any `board.take_*` methods you need before moving `board.radio`,
since those methods borrow the whole board. Start the radio on CPU0 before
launching CPU1 or streaming audio. Startup consumes the only Bluetooth port.
The radio stays reserved until reset, even if startup fails or you drop
the running handle.

Run `cargo test --locked -p fm1 --features bluetooth` on the host.
Use the [Hercules monitor][ble-monitor] and [RTICX waveform](../tools/ble-scan/README.md#rticx-audio-and-bluetooth)
to check MIDI input, encryption, and reconnection on the FM-1. Use the
[wireless MIDI keyboard](../tools/ble-scan/README.md#wireless-midi-keyboard)
to check reconnection in the peripheral role.

#### Checking startup and drivers with Kani

Run the same bounded checks as CI from the workspace root on Linux.

```sh
cargo +stable install --locked kani-verifier --version 0.68.0
cargo kani setup
cargo kani -p fm1 --lib --features async-display,audio,bluetooth,firmware-update,cpu1-probe,usb-host-irq,usb-log \
    -Z stubbing --output-format terse -j 1 -Z unstable-options \
    --harness-timeout 180 --cbmc-args --max-field-sensitivity-array-size 4
```

The startup harnesses run sequentially with modeled register accesses.
They check CPU1 hold and debug-state restoration, the loader tag and
printable version bytes, the board handoff, and TIMER5 installation and
tick rollover. Separate P33 checks cover release on timeout, voltage
steps, settling before retries, and the outcome of up to three attempts.
The UART1 model checks startup, restart, and shutdown. A preempted-read
proof checks that a gap leaves the destination unchanged. It assumes a
latched threshold survives count wrap and at least one clock tracks
long interruptions. The ALNK0 model checks which half receives a
clipped stereo block when rendering or publication is late. It uses
two frames per half for the copy and covers all supported frame
counts for interval estimation. The SPI1 proofs run
a reset command and a DMA transfer through the simulated HAL. They check
strip bounds and show that late completion after timeout cannot release
the strip. The row harnesses check both DMA base addresses, arbitrary
byte counts, and a one-row render while the other half is reserved.
They model cancellation at the wait by discarding the prepared row and
dropping or forgetting the writer. Host replays poll the drawing future
itself and check the bytes observed at completion.
The full startup proof models the HAL transfers and checks
success or a stall at any of the eight submissions. Host tests also
exercise the final UTF-8 conversion.
These checks cannot establish bus timing, DMA coherence, or behavior
under concurrent execution.

The USB proofs model one CPU, successful controller accesses, and
sampled line levels. They check detach ordering, debounce across timer
wrap, recovery from detector faults, and removal during suspend before
and after configuration. The session proofs keep the updater and log
alive through a driver replacement, reset, or suspend without an idle
poll. They check the install gate, partial SysEx requests, and busy
replies, including a counter crossing zero. The tests exercise the full
control requests. The proofs model the configuration decision and
use fixed identity and log replies. Hardware qualification still has
to establish pad behavior and when the last DMA access retires.

The radio harnesses check trim list construction and use (including a
damaged length or ID), the V15 section five batch, analog register access
in all three modes and neutral transmit setup. They use the compiled
tables and model register accesses. The baseband responds on the first
poll. The harnesses run on the host and cover only those routines.
Check pi32v2 code generation separately and test power stability, timing
and RF behavior on the board.

The Bluetooth Kani harnesses use a sequential SRAM fixture. The driver
reads the actual control words. Two disjoint 40-byte buffers replace
the payload slots for the setup wipe, address match, and one-byte PDUs.
The focused checks exercise damaged reports, sequence wrap, quiet
retries, callback restart, and both handoff roles. The advertising
check varies the toggle samples around acquisition. The event check
varies the counter, the boundary between drains, and whether a damaged
partner ever appears. A single-drain check varies the damaged header
and status. Longer CI checks use specific error bits and flag schedules.

The native four-reception sweep runs in ordinary Bluetooth tests.
After every drain, delivered IDs must be a prefix of the independent
producer's log. The committed cursor must name the oldest live report
or the next producer slot. The sweep requires exact delivery once all
flags appear, before further traffic. One empty continuation must then
retire any held evidence. The sweep allows at most one stale report.

The seven symbolic versions of that sweep exceed the CI budget.
To opt into a partition, run the following from the workspace root.

```sh
FM1_KANI_RX_EXTENDED=1 cargo kani -p fm1 --lib --features bluetooth -Z stubbing --harness rx_delivery_is_ordered_fresh
```

The same switch varies the entire status in longer error histories and
enables the full publication combinations across sequence wrap. Neither
the focused checks nor a timed-out sweep proves general ordering.

The native `reachable_histories` test also includes setup releases and
two independently clean or damaged discovery reports. It groups
histories by order, origins, cursor, SN, event activity, and held credits.
At each new state it tries every legal fill and publication mask, with
and without event retirement. The producer computes expected activity
from newly published valid reports. Duplicate interrupts cannot consume
it, and held descriptors alone cannot refresh a silent event. Once all
flags appear, delivery must be complete and the producer slot free.

The search identifies states up to renaming opaque payload IDs and
removing matched callback prefixes. It retains the last unconfirmed
packet, outstanding counts, pending IDs, toggle and both live reports.
The oldest of two live connected reports follows from alternation.
Neither absolute counts nor released bytes select the next report.
This closure argument applies to the modeled packet classes and
serialized drains. It does not establish the timing or ACK policy of
the hardware. The reserved-LLID replay shows what changes if the
radio acknowledges such a packet.

The storage harnesses check the Rust partition arithmetic for panics,
overlap with the installed image, out-of-range access, and misaligned
erases. They check every start and length for the 20 KiB staging area,
including rejection before the first page and coverage without page wrap.
The peer harness checks that CPU0 drains any old acknowledgment before
requesting a park, requires a fresh acknowledgment from a live worker,
and tracks whether it must withdraw the request. It models the two waits as
independent outcomes. The linked tests below exercise the actual waits,
SPI commands, and CPU1 checkpoint.

### Battery and charging

Call `enable_battery()` on `Controls` or `TouchControls`, then read
`scan.battery_raw()` from completed sweeps. The scanner samples the battery
divider on PB1 (SARADC channel 3) about every 100 ms. A successful sample is
an uncalibrated count from 0 to 1023. `None` means no result yet or the latest
conversion timed out. The touch scanner uses a lamp-only slot and the digital
scanner borrows one column interval between MASTER conversions.

Use `scan.battery_low() == Some(true)` to display **LOW BATTERY**. The warning
starts at the last bar of the FM-1 gauge. Its nominal two-bar boundary is 561
counts. Once a state is known, three consecutive readings below 557 assert the
warning and three at or above 565 clear it. A missed sample breaks the run and
leaves a confirmed warning on. A healthy reading becomes unknown after a timeout.
The warning works with the USB stack detached and requires no P33 reads.

Claim `board.take_power()` before moving the panel into its task. From a
low-priority task, call `power.supply_status()` to read the P33 5 V detector,
charger enable and charge-full flag. `status.is_charging()` reports the
on-chip charger's indication. In one black FM-1 test the flags read clear and
cycling USB produced no visible change. A separate board-level charger can
operate independently of P33. A busy or timed-out P33 read returns an error.
Sampling supply status only reads the power-management registers.

The bootloader leaves the AC791N's core supplies lower than the stock firmware
runs them, and the 1.3 V supply on its linear regulator. Board startup tries
to set VDC14 to 1.60 V, SYSVDD to 1.38 V and switch the 1.3 V supply to the
DC-DC converter. This normally takes about 4 ms. On the FM-1 tested, Bluetooth
calibration crashed while the regulator carried that supply.

Check `board.supply_setup` before starting the radio. Reading this field
requires no P33 access. `power::SupplySetup::Complete { attempts }` reports
which attempt completed the sequence (1 through 3). It cannot confirm the
actual voltages under load. After three failures the BSP still returns the
board. `Failed(error)` reports the last bridge error, and earlier writes
may have taken effect. The Bluetooth port retains the original outcome.
After a failed setup, `BluetoothPort::start` returns `StartError::SupplySetup`
before installing interrupts or running calibration. Other board peripherals
remain available. The scanner displays the error before attempting startup.
`Unavailable` means the host build skipped setup.

Build `./fm1/scripts/build-example.sh rticx-battery` for the LCD diagnostic.
It shows **BATTERY OK** or **LOW BATTERY** above the live ADC value. Hold HOME
to preview the warning, then release it to see the live status again. A real
warning takes priority over the preview. The other rows show the chip's power
flags, MASTER and the lowest F key. Press PLAY to enter download mode.

[FM-1 battery divider](https://github.com/hugelton/felucca-bsp/blob/fc4284018dc845895081c8f8e740cc207cf4b584/boards/fm1/fm1_adc.h) ·
[fm1-base gauge thresholds](https://github.com/charlesvestal/fm1-base/blob/8820d6f4909e6fcd1f5d068f32598af077c27cf4/device/plat_fm1.c#L45-L63) ·
[Stock supply setup](https://github.com/hugelton/felucca-bsp/blob/a449b48788b52ed19b693f3d5a21bcd050fc0efe/chip/fm1_sys.h#L85-L154) ·
[P33 read protocol](https://github.com/hugelton/felucca-bsp/blob/fc4284018dc845895081c8f8e740cc207cf4b584/chip/fm1_sys.h) ·
[AC79 SDK charger flags](https://gitee.com/Jieli-Tech/fw-AC79_AIoT_SDK/blob/d179b4484759423312073f5fbb232501aa491047/include_lib/driver/cpu/wl82/asm/p33.h#L664-L700) ·
[fm1-base charging indication](https://github.com/charlesvestal/fm1-base/blob/8820d6f4909e6fcd1f5d068f32598af077c27cf4/device/plat_fm1.c#L64-L75)

### Reset and watchdog

`power.reset_cause()` returns the raw system reset flags and the P33 flags
captured at board startup. `power_on()`, `watchdog()` and `software()` decode them. If P33
could not be read, its flags are unavailable and the system flags are still
reported. `power.reboot()` restarts the installed firmware. PLAY can still
request the bootloader through `fm1::enter_download_mode()`.

Call `power.arm_watchdog(WatchdogTimeout::Sec2)` to allow two seconds between
feeds. A WaveGraph-style supervisor can feed after CPU0 receives a completed
CPU1 render job. Allow for intentional worker parking when saving to flash.
Dropping `Power` leaves the watchdog running. Call `disarm_watchdog()` to stop it.

Build `./fm1/scripts/build-example.sh watchdog` for the two-core diagnostic.
Press and release SAVE for a normal reboot. REC feeds for longer than one
watchdog period, then stalls CPU1 while CPU0 continues. The next boot shows
the reset flags. PLAY returns to download mode. The test starts only on REC.

[Felucca's watchdog and reset sequence](https://github.com/hugelton/felucca-bsp/blob/fc4284018dc845895081c8f8e740cc207cf4b584/chip/fm1_sys.h#L156-L223)

### Flash storage

Enable `fm1/flash-storage` and add `-C link-arg=-Tfm1-storage.x` alongside
`-Tfm1.ld` or `-Tfm1-assets.ld`. The default layout reserves physical
`0xD8000..0xDC000` for two independent 3,584-byte records. An application
can choose the number of slots and the number of 4 KiB sectors per copy.
The linker reserves two copies of each slot, growing the partition down from
`0xDC000`. The complete application, including initialized RAM and aligned
assets, must fit below it. The driver checks the installed image extent and
the flash mapping at boot. The reservation adds no bytes to the install image.

| Linker settings | Partition | Payload per slot |
| --- | --- | ---: |
| Defaults (2 slots, 1 sector per copy) | `0xD8000..0xDC000` (16 KiB) | 3,584 bytes |
| 1 slot, 4 sectors per copy | `0xD4000..0xDC000` (32 KiB) | 15,872 bytes |
| 3 slots, 2 sectors per copy | `0xD0000..0xDC000` (48 KiB) | 7,680 bytes |

For the single-bank layout, pass
`-C link-arg=--defsym=__fm1_storage_slots=1` and
`-C link-arg=--defsym=__fm1_storage_copy_sectors=4` with the linker scripts.
`store.slot_count()` and `store.max_len()` report the linked capacities.
For a sequencer, several clips can share one serialized bank and one atomic
SAVE. Grouping clips into separate slots makes those groups independently
replaceable. The application chooses the encoding and when to save.

```rust,no_run
# #[cfg(feature = "flash-storage")]
# fn example(board: &fm1::Board) -> Result<(), fm1::storage::Error> {
let mut port = board.take_storage().ok_or(fm1::storage::Error::Busy)?;
// SAFETY: this single-core BSP image links fm1-storage.x and the standard CRT.
// Its only DMA clients are the BSP's SRAM-backed audio and display drivers.
// It installs no unmaskable handlers or other clients of SPI0.
let mut store = unsafe { port.open(*b"SYN1") }?;
let patch = [1, 2, 12, 48]; // application format v1, waveform, attack, release
store.save(0, &patch)?;
store.save(1, &[0x90, 60, 100, 0x80, 60, 0])?;
let mut restored = [0; 32];
assert_eq!(store.load(0, &mut restored)?, Some(patch.len()));
assert_eq!(&restored[..patch.len()], &patch);
# Ok(()) }
```

Use a stable four-byte owner ID and encode the application's own version.
`load` returns `None` for two blank copies and `Some(0)` for a saved empty
record. Each copy uses its first 256-byte page for the
owner, format, slot and geometry, and its last page for the commit. All
intervening pages carry payload. A save verifies the payload
before writing the commit. CRC-32/ISO-HDLC covers the payload, the 12-byte
owner tag and the first 12 bytes of the commit, in that order. A load
validates both copies and checks the actual bytes copied to the caller. An
unchanged save performs zero writes. Each slot commits independently. This format is intended
for explicit user saves and alternates writes between the two copies.

The journal format is `F1S2`. Records from `F1S1` (fm1 0.2.1) or a different
geometry are unrecognized. Applications can call `reclaim` and seed defaults
when intentionally switching layouts. Reflashing just the application leaves
a valid bank in place. A factory-reset installer must explicitly replace its
reserved sectors.

Other firmwares may already use these addresses, including for samples.
Ordinary saves require blank or recognized copies. A usable copy can still
be read if the other copy is foreign. `reclaim(slot)` explicitly erases
unrecognized copies in that pair and preserves valid copies for this owner.
A power cut during erase or the ownership tag can also require reclamation
before the next save. With a previously committed record, loading it needs
no cleanup.

Blocking scans inspect each copy twice. A single bad read can hide a valid
commit or make a torn commit look valid. When only one inspection finds a
valid record, a third must confirm its generation, length, and payload
checksum. Other disagreements return `Error::Io`. This costs extra reads
while stopped and assumes stable media with at most one faulty inspection.
Repeated, consistent read errors can still misidentify a copy.

The driver supports the P25Q80 and UC25HQ80 on the stock 1 MiB FM-1.
Rust checks the linker layout and installed image before opening a store.
The updater uses its own 20 KiB staging area. It checks each complete request
before splitting it at physical page boundaries. Both paths use raw SPI0
and stage each program page in SRAM, so the source slice may live in flash.
The [Rust driver](src/storage/chip/ram.rs) masks both CPU0 interrupt gates,
checks the peer's boot reply and RUN/HOLD state, and runs the command
and flash BUSY polling from SRAM. If it loses SPI completion or cannot establish
that a write finished, it resets from SRAM. The board integration owns the
remaining DMA and exception exclusion contract on `StoragePort::open`.
On a dual-core image, call `fm1::storage::cpu1_checkpoint()` in the CPU1
worker before polling for a new job, including while it waits for CPU0
initialization. An in-flight job can publish its result first. CPU0 masks
its interrupts and waits up to 5 ms per raw transfer for CPU1 to park in
SRAM. Even `open()` or `load()` can spend this interval waiting and return
`Error::Busy` before issuing a flash command. This exceeds the
[2.90 ms audio refill interval](../fm1-rticx/README.md) at 128 stereo frames.
A held peer needs no handshake.
The checked BSP bootstrap retains its live reply until it has verified a hardware
hold. While that reply is present, every flash transfer requires a checkpoint,
regardless of how the CPU1 control register reads.
CPU0 releases a parked peer after restoring the controller and pins on each
raw transfer. A load or save can contain several transfers, and an erase keeps
interrupts masked while the flash is busy. Schedule storage operations when
audio can be paused. For a single incremental transfer, see below.

#### Incremental saves

Give one logical record a dedicated range of slots under a stable owner.
`Store::journal(0..2)` rotates through four F1S2 copies in physical order.
An empty ring accepts four snapshots. After a restart with one committed
snapshot, at most three more fit before the next erase. Never mix other
saves into that range. To spread wear further, reserve more slots at link
time. Changing the geometry requires a migration.

While stopped, mount the journal and restore with `load`. Both load APIs
check the returned bytes against the checksum and a fresh payload read.
Call `prepare_one` until there is enough room or it returns false. Each call
can erase and verify one old copy. Preparation preserves the most recent
commit and refuses unrecognized data. A torn tag or interrupted erase can
block access to blank copies further around the ring. If `prepare_one`
reports `Error::Occupied`, keep edits in RAM. Only when authorized to erase
all unrecognized contents of the reservation, release the journal, call
`reclaim` on each reserved slot while stopped, and remount. Otherwise keep
the foreign data intact. Keep the journal alive between saves.

Freeze the bytes with `begin_save` outside the refill window. Supply a
fresh opportunity for every step, including retries. This example assumes
the application has already admitted one transfer.

```rust
# #[cfg(feature = "flash-storage")]
# fn one_window(save: &mut fm1::storage::Save<'_, '_>) -> Result<(), fm1::storage::Error> {
use fm1::storage::{Error, Progress};
match save.try_step() {
    Ok(Progress::Complete) => { /* acknowledge just this snapshot */ }
    Ok(Progress::Pending) | Err(Error::Busy) => { /* retry next window */ }
    Ok(Progress::NeedsErase) => { /* keep edits in RAM and prepare when stopped */ }
    Err(error) => return Err(error),
}
# Ok(()) }
```

A changed six-page payload normally takes sixteen successful steps. One
program and one readback each cover the owner tag, six payload pages, and
the final commit. A matching length and checksum trigger a byte comparison
first. An unchanged six-page payload takes twelve reads across two passes.
If the second pass disagrees, the save returns `Error::Io` without writing.
After cancellation or failure during a write, remount with playback
stopped. This resolves a power loss or cancellation between writing and
verifying the commit. Dropping the save does no work.

The short path waits up to 250 us for CPU1 to park. It still masks CPU0
interrupts until the command finishes. A queued mix on CPU1 cannot service
an overdue DMA refill on CPU0. Budget for preemption, the command, and the
flash part's busy time. Qualify the workload on hardware before allowing
live saves. Keep an explicit stopped-only fallback.

The two cores each write one aligned word in shared on-chip SRAM. CPU0
withdraws its request on timeout. CPU1 withdraws its acknowledgment and
rechecks the request in SRAM before restoring interrupts or returning to
its caller. This closes the race between a late acknowledgment and an
immediate retry. Entry requires an exact request word. Release requires an
exact zero, several bit changes away from that request. Both cores use atomic
SRAM word accesses and the pi32v2 synchronization instructions. Both the
idle poll and the SRAM park routine return through the link register and
leave the stack untouched. This avoids restoring a worker pointer or return
address from a [bad CPU1 SRAM read](https://github.com/charlesvestal/fm1-x0x/issues/10).
The `flash-store-cpu1` build checks the linked instructions through release
and immediate retry. Felucca's [CPU1 idle protocol](https://github.com/hugelton/felucca-bsp/blob/fc4284018dc845895081c8f8e740cc207cf4b584/docs/FLASH.md#cpu1-and-ram-only-execution)
keeps its worker in SRAM between jobs and checks an idle flag at flash entry.
The FM-1 Rust worker can run its idle loop from XIP, so it acknowledges each
park request from SRAM.

Build `fm1/scripts/build-example.sh flash-store-cpu1` to exercise both
paths on the board. CPU0 first gives the worker `0x00200000`, a value some
FM-1s have read from a zero word on CPU1. The worker acknowledges that it is
still withholding checkpoints. **Busy check passed** and **SRAM park verified**
exercise the production gate with flash still mapped, before and after CPU0
sends the exact enable command. SAVE uses the incremental journal to write
a variation of the original demo patch in slot 0, reads it back through
the ordinary slot API, and dispatches a fresh job. **Saved - CPU1
resumed** means that job completed. The diagnostic accepts an empty slot or
an existing demo patch and never calls `reclaim`. All results appear on the LCD.
`B`, `N` and `P` are hexadecimal boot, refusal and cooperative results.
Expect `B=01 N=13 P=11`. A skipped phase shows `--`.

For a read-only test, build with
`FM1_FLASH_READ_ONLY=1 fm1/scripts/build-example.sh flash-store-cpu1`.
The **CPU1 flash READ ONLY** screen reports the probe and both default
slots. Blank, foreign, and corrupt records are left alone. **CPU1 resumed**
with `JOB=52454144 REPLY=52454144` means the worker answered a new job
after the reads. SAVE is inactive. Hold PLAY at boot to skip the probe,
or press it at the results screen to enter download mode.

Build `fm1/scripts/build-example.sh flash-store` for an on-device check.
On first boot after installation the example erases unrecognized sectors in
physical `0xD8000..0xDC000` (16 KiB). This can erase data left by other
firmware. It seeds each slot that lacks a valid demo record with Variation A.
Existing valid demo saves survive a reboot or reflash of this example. Once
both slots are initialized, a normal boot performs no erase or program.
The defaults live in the application image, so provisioning needs no padding
or writes to the flash between the application and its records.

The linker rejects direct references from `.fm1_storage_ram` into the BSP's
flash sections. Even a slice iterator can become an out-of-line call into
flash. If this fails in an unoptimized build, use the `firmware` profile.
Indirect transfers and CPU1 stack usage still need linked-image checks.

The flash and firmware update builds check relocations from the SRAM section and
execute the linked CPU0 routine with no flash instructions mapped. The
scripted SPI0 bus checks command bytes, chip select, polling, and register
restoration. It also checks that a busy NOR timeout resets from SRAM
without releasing CPU1. The dual-core build separately executes the
checkpoint with no stack mapped. Repeat these checks after changing
compiler options or the linker script.

From Variation A, press SAVE once and wait for **Saved and verified**.
Power-cycle to see Variation B restored for both the patch and the MIDI
phrase. PLAY enters download mode. The storage driver has been exercised
in emulation. Physical reboot retention and erase latency still need
measurement on an FM-1.

Design references include the [M-VAVE SDK flash contract][mvave-flash], its
[staged project records][mvave-project], the [Felucca BSP flash driver][felucca-flash],
[fm1-base storage][fm1-base-storage] and [Embassy's RP flash exclusion][embassy-flash].

[mvave-flash]: https://github.com/m-vave/fm1_open/blob/4c7496daac04a95ff10d1afdcc8f9ead2dbabc41/sdk/include/fm1.h#L141-L167
[mvave-project]: https://github.com/m-vave/fm1_open/blob/4c7496daac04a95ff10d1afdcc8f9ead2dbabc41/app/project.c
[felucca-flash]: https://github.com/hugelton/felucca-bsp/blob/fc4284018dc845895081c8f8e740cc207cf4b584/chip/fm1_flash.h
[fm1-base-storage]: https://github.com/charlesvestal/fm1-base/blob/8820d6f4909e6fcd1f5d068f32598af077c27cf4/device/storage.c
[embassy-flash]: https://docs.rs/crate/embassy-rp/0.10.0/source/src/flash.rs

### USB debug log

Enable the `usb-log` feature to keep short, printable ASCII lines in a
`usb_midi::UsbLog`. Recording only writes to RAM. The USB owner passes each
received batch to the log and can process those same events as usual.

```rust
# #[cfg(feature = "usb-log")]
# fn example(usb: &mut fm1::usb_midi::MidiDevice) -> ! {
use fm1::usb_midi::{PacketBuffer, UsbLog};

let mut log = UsbLog::new();
log.record("voice started").expect("short ASCII line");
let mut rx = PacketBuffer::default();
loop {
    usb.poll();
    let events = usb.receive(&mut rx);
    log.service(usb, events);
    // Handle application MIDI from `events` here.
}
# }
```

A snapshot fits in one USB transfer and retains the newest 44 bytes of complete
lines, including newlines. One record can contain up to 43 printable bytes.
Call `service` even with empty input to retry a busy endpoint. The reader
sends `F0 7D F7` on cable zero and prints the text between `F0 7D 01` and
`F7`. Reading preserves the history. From the workspace root, run
`cargo run -q -p fm1-cli -- log`. To restrict discovery to a custom MIDI port
name, pass `--port "WaveGraph"` to [`fm1 log`][usb-log-reader].

## Asynchronous LCD writes

Enable `async-display` on `fm1` or `fm1-rticx` and call
`fm1::display::on_spi1_interrupt()` from the CPU0 SPI1 handler.
Borrow the LCD with `lcd.as_async(&mut delay)?`, where `delay` implements
`embedded_hal_async::delay::DelayNs`. The RTICX TIMER5 handle provides
`timer.clock()` for this purpose. Other runtimes must supply a
`critical-section` implementation for the interrupt and task.

`write_rect_buffered(...).await?` copies the pixels into the BSP's SRAM and
leaves the last strip in flight. Prepare the next rectangle while it sends,
then call `flush().await?` after the final rectangle. The timer wakes the task
if SPI1 stalls for 50 ms. See the [RTICX waveform example][waveform-example].

The [HAL](../wl82-hal/#spi1-transfers) gives the handler a separate
handle that can mask the interrupt while leaving DONE latched. The
display checks and acknowledges DONE before reusing the strip. Dropping
a waiter leaves any pending transfer with the display. A timeout disables
SPI1 and reserves the strip until reset, even if DONE arrives later.

For a palette or another pixel format, render directly into SPI1's existing
3,840-byte strip. The callback gets the absolute panel row and exactly
`width` pairs. Fill every pair in big-endian RGB565 order. For example,
this draws alternating black and white lines without a second allocation.

```rust,ignore
writer.write_rect_rows(x, y, width, height, |row, pixels| {
    let color = if row & 1 == 0 { 0xffff_u16 } else { 0 };
    pixels.fill(color.to_be_bytes());
}).await?;
```

The driver opens one window. Up to 1,920 pixels fit in one transfer.
For larger rectangles it renders up to 960 pixels in complete rows while
SPI1 sends the previous half. A 240 x 240 draw uses two DMA transfers
for the window parameters and 60 for pixels. Success includes the last
transfer. Dropping the future can leave a partial rectangle. Start a fresh
rectangle to redraw it. The display waits for outstanding DMA before
reusing that memory, even if the writer was forgotten.

For a solid color, call `writer.fill_rect(x, y, width, height, rgb565).await?`.
SPI1 replays one strip from the BSP's SRAM across a single panel window.
The future completes after the last pixels are sent. Cancelling can leave a
partial rectangle on screen. A subsequent fill or write waits for the pending
strip before using the buffer again.

## microSD card

**Experimental.** Enabling `m-card` changes display startup even if the
application never opens a card. Cargo combines features across dependencies.
Keep it off in ordinary builds. This port still needs cold starts and
repeated warm resets with a card inserted in the adapter.

The FM-1 has no card slot. The [m-card][m-card] adapter adds one between the
LCD cable and the main board, with no soldering. The card shares SPI1 with the
panel and is selected whenever the panel is not.

Enable the `m-card` feature and share the native `Display` through an
[`embassy_sync`][embassy-sync] mutex. `display::sd::SdSpi` is an asynchronous
`embedded-hal` `SpiDevice` for a card driver. It holds the mutex for one
transaction, so drawing and card traffic take turns. Bind SPI1 to
`on_spi1_interrupt()` as for asynchronous LCD writes. `SdSpi::read_block` reads a
block in one go and waits up to 200 ms for the card to find it. The
[`fm1-fat32`](../fm1-fat32/README.md#microsd-card) crate starts the card and
reads files. It is the usual way to use this driver.

With the feature enabled, display initialization tries to put the card into
SPI mode before sending panel commands. It skips the reset if the card stays
busy programming a previous write. The `mipidsi` display owns SPI1 and cannot
share it with a card.

The card drives PC8 while the panel uses it for D/C. At startup the board
drives PC8 low with the card selected during the 100 ms startup delay.
Whether the card also drives the line on a warm reset needs measurement.
During a card transaction, the driver keeps PC8 as an input until eight
clocks after deselection have completed. The operation
reports a timeout if that last byte stalls. A stalled SPI transfer or a
forgotten active card session reserves the bus and DMA strip until reset.
Dropping a transaction normally waits for DMA before returning the bus.

While DMA receives, SPI1 repeats the last byte the CPU wrote to its buffer
register. A card takes that for commands, so the driver sends an idle `0xff`
before each DMA run. Reads of the panel's memory on a physical FM-1 showed the
repeated byte. The contents of the DMA buffer made no difference.

[m-card]: https://github.com/jvitkauskas/m-card
[embassy-sync]: https://docs.rs/embassy-sync/0.9.0/

## Drawing with embedded-graphics

Enable the optional `embedded-graphics` feature on `fm1` or `fm1-rticx`.
`fm1::display::graphics` re-exports `embedded_graphics` and `mipidsi`.
Both drawing paths use the BSP's SPI1 DMA strip and work without a heap.

Use `init_mipidsi` to draw directly to the 240 × 240 panel. It returns a
`mipidsi::Display` using the upstream `mipidsi::models::ST7789`. Each draw
finishes its transfer before returning.

```rust,no_run
# #[cfg(feature = "embedded-graphics")]
# fn draw(mut board: fm1::Board) {
use fm1::display::SpiClock;
use fm1::display::graphics::embedded_graphics::{pixelcolor::Rgb565, prelude::*};

let mut lcd = board.display.init_mipidsi(SpiClock::Div1, &mut board.timers).unwrap();
lcd.clear(Rgb565::BLACK).unwrap();
Pixel(Point::new(24, 5), Rgb565::GREEN).draw(&mut lcd).unwrap();
# }
```

To overlap drawing and transfer, use the native `Display` with a caller-sized
`Framebuffer<W, H>`. It stores two bytes per pixel and tracks the first and last
dirty rows. A full-screen canvas uses 115,200 bytes of pixel storage and belongs
in static RAM. The example sends one 96-pixel row at panel y = 37. A second write
without further drawing sends nothing. Call `mark_all_dirty()` for an initial
full repaint or when moving the canvas.

```rust,no_run
# #[cfg(feature = "embedded-graphics")]
# fn draw(lcd: &mut fm1::display::Display) -> Result<(), fm1::display::Error> {
use fm1::display::graphics::{
    Framebuffer,
    embedded_graphics::{pixelcolor::Rgb565, prelude::*},
};

let mut meter = Framebuffer::<96, 12>::new();
Pixel(Point::new(24, 5), Rgb565::GREEN).draw(&mut meter).unwrap();
lcd.write_framebuffer_buffered(8, 32, &mut meter)?;
// The meter can be redrawn while SPI1 sends the copied pixels.
lcd.flush()
# }
```

## Panel controls

The BSP splits PA once at startup. The two cascaded 74HC595 shift
registers own their data, clock, and latch pins through `embedded-hal`
`OutputPin`. Converting `Play` into a matrix or scanner moves that same
selector. The scanner keeps the multiplexed switch, LED, and touch lines
together because it changes their electrical roles during a sweep.

Pass a desired `Leds` value to `Controls::scan` every 100 µs. Each completed
11-column sweep yields an owned `Scan`. Use `is_down` for held switches,
`pressed` and `released` for edges, or iterate over `events()` to dispatch
changes. Process every completed scan when counting presses or encoder motion.

```rust
use fm1::panel::{Button, Controls, Encoder, Leds, PlayLedState};

fn scan_column(controls: &mut Controls, leds: &mut Leds, cutoff: &mut i32) {
    let Some(scan) = controls.scan(leds) else { return };
    *cutoff = cutoff.saturating_add(i32::from(scan.encoder_delta(Encoder::Knob1)));
    if scan.pressed(Button::Rec) {
        leds.toggle(Button::Rec);
    }
    if scan.pressed(Button::Play) {
        leds.set_play(PlayLedState::Both);
    }
}
```

`Scan::master()` returns an optional absolute ADC reading. `level.raw()` spans
0–1023. Encoder deltas count complete detents, positive clockwise. A button or key and
its LED are independent, so a lamp can stay lit after release. The transport LED
has four states (`Off`, `Green`, `Red`, `Both`). `Red` addresses the same warm
STOP channel as `PlayColor::Amber` on the fixed PLAY handle.

The keyboard runs from F3 to G5, left to right. Use `PianoKey::new` for a
physical index in `0..=26` or `PianoKey::from_midi_note` for a note in
`53..=79`. The application applies any octave shift or transposition.
`PianoKey::WHITE` and `PianoKey::BLACK` provide 16 and 11 keys in physical
order. For example, light the fourth white key in a 16-step pattern with
`leds.set(PianoKey::WHITE[3], true)`.

Use `scan.pressed_keys()`, `scan.released_keys()`, or `scan.held_keys()` to
visit just those keys in physical order. `scan.chord_pressed(Button::Glo,
Button::Fx)` fires once when the second button goes down, in either order.
The two switches can also be pressed together.

`scan.knob_deltas()` returns the four signed detent counts in
`Encoder::KNOBS` order. `scan.any_encoder_turned()` also includes SELECT,
PRESETS, and ALGORITHM.

With RTICX, start the clock with `Clock::start(board.timers.with_panel_scan_rate())`.
Call the returned timer's `on_interrupt()` and the panel's `scan(&leds)` on every
TIMER5 interrupt. Async deadlines retain their 10 ms unit.

### Piano velocity and aftertouch

Use `board.panel.into_touch_controls()` and call `scan(&leds)` at the same
10 kHz column rate. Its two snapshots describe the same sweep. Each press
has a velocity in 1–127, held constant until release. The lower 20 keys
(F3–C5) also measure pressure in 0–127. The upper seven (C♯5–G5) estimate
velocity through the shared LED line. Their `pressure()` returns `None`.

For the upper seven keys the probe briefly drives the switch row (PA6)
to measure velocity on PA10. The other three sweeps in each cycle read
the switches with PA6 left as an input. Two consecutive closed readings
confirm a press and six open readings release it. The scanner takes the
peak of two probe readings for the strike. If both conversions time out,
or the key was already down at startup, it uses velocity 64 for that press.

```rust
use fm1::panel::{Event, Leds, Switch, TouchControls};

fn scan_keyboard(
    controls: &mut TouchControls,
    leds: &Leds,
    mut note_on: impl FnMut(u8, u8),
    mut note_off: impl FnMut(u8),
    mut aftertouch: impl FnMut(u8, u8),
) {
    let Some((scan, touch)) = controls.scan(leds) else { return };
    for event in scan.events() {
        match event {
            Event::Pressed(Switch::Piano(key)) => {
                if let Some(velocity) = touch.velocity(key) {
                    note_on(key.midi_note(), velocity);
                }
            }
            Event::Released(Switch::Piano(key)) => note_off(key.midi_note()),
            _ => {}
        }
    }
    for (key, pressure) in touch.pressure_changes() {
        aftertouch(key.midi_note(), pressure);
    }
}
```

The scanner shares the ADC with MASTER. Each key has a measurement slot every
4.4 ms. Sampling can take several slots to distinguish the landing from contact
bounce. Measuring a held analog key briefly blanks its column. One sweep in four is
reserved for lighting, so indicators can look dimmer in this mode.

## Build and flash

The [`fm1` workflow][ci] runs host tests and builds every firmware example
when the crate or its build inputs change. Download the `fm1-firmware` artifact
from a successful run for the flashable `.fwsc` packages. CI verifies the
upstream compiler and LLVM archives against their pinned SHA-256 digests.

Firmware builds use Cargo 1.101.0 and the following toolchain on x86-64 Linux.
Host tests use stable Rust.

| Tool | Tested revision |
| --- | --- |
| [Patched Rust compiler][rust-fork] with Rust library sources | `pi32v2-1.101.0-1` |
| [pi32v2 LLVM tools][llvm-tools], including compiler-rt | `pi32v2-23.1.8-6` |

All BSP features and examples use Rust and assembly. Clang assembles the
startup code, the [assembly shim](runtime/shim.S), and the diagnostic
entry points. The flash driver uses pi32v2 inline assembly for interrupt
state, barriers, and the stackless CPU1 checkpoint. Firmware Hub packaging
separately builds the pinned Felucca loader from its upstream C sources.

Extract the two releases and set these paths for your installation.

```sh
export RUSTC=/path/to/pi32v2-rust/bin/rustc
export PI32V2_BIN=/path/to/pi32v2-llvm/bin
```

From the `fm1-rust` workspace root, `./fm1/scripts/build-example.sh blink`
writes `target/firmware/blink.fwsc` alongside its ELF and raw application
binary. Use `display` for the native RGB test card, `graphics` for the
embedded-graphics card, `tone` for the audio test, or `fft-smoke` for
the [in-place FFT diagnostic](#fft-hardware). The script enables each
example's required features.

1. On an FM-1 with M-Bootloader installed, hold **REC** while powering on to
   enter USB download mode. Connect the device with a USB data cable.
2. In [M-Flasher][flasher], back up the unit. Choose **Firmware**, select
   `target/firmware/blink.fwsc` and restart the unit after flashing. The
   package updates the application area and preserves the bootloader.
3. The PLAY LED should blink once per second. Hold **PLAY** for two seconds
   to return to download mode. In the display, graphics and tone examples,
   press **PLAY** to return. The graphics card normally reads **ST7789**.
   Hold **PLAY** at startup to select **FRAMEBUFFER**, then release it.

### Firmware Hub updates

Enable `firmware-update` and link `fm1-storage.x` for a USB-MIDI instrument
that accepts installs from the [Firmware Hub](https://thefirmwarehub.com/submit/).
Set `FM1_PRODUCT_ID` when compiling. Poll the USB device and pass every batch
to `FirmwareUpdate::service`, including empty batches. The service recognizes
the Hub identity and upgrade queries on cable zero. Ordinary MIDI events in
the batch remain available to the instrument.

On an upgrade request, stop audio, finish pending storage operations, and
lend the USB device and exclusive storage port to `FirmwareUpdate::install`.
Keep an active CPU1 worker polling `storage::cpu1_checkpoint` between jobs.
The session polls USB synchronously. Its idle callback can feed a watchdog.
Before erasing NOR, the first stage checks the flash part, UFW directory,
loader headers, and any boot area the writer could replace. It stages the
loader at `0xe0000..0xe5000`, verifies the body and header in flash, and
waits for host confirmation before writing the reboot record. On success
it holds CPU1, detaches USB, copies the verified record to retained RAM,
and resets into the package's loader.

Each read gets up to three five-second attempts within a two-minute USB session.
The installer keeps a 1 KiB package buffer and a 642-byte SysEx frame on
the CPU0 stack. Budget additional space for the caller, driver calls, and
idle callback. On failure after staging starts, cleanup tries to erase the
record sector first. If that erase fails, it leaves the rest of the loader
in place for recovery and reports the original error.

With a clone of `hugelton/felucca-bsp` containing the pinned loader revision:

```sh
FM1_FELUCCA_BSP=/path/to/felucca-bsp \
  ./fm1/scripts/build-example.sh firmware-update
```

This bench example uses the copied USB-MIDI path on the measured `0x6f01`
silicon. The LCD shows its test ID (`FM-1_00000002` by default), USB
connection status, and when the host asks it to stage a loader. Press PLAY
to return to download mode while the application is idle. Set the release's
assigned ID when building an application for publication.
Test the actual release file on hardware from V15 and from another custom
firmware. Check the running ID, interrupt and resume the same install, then
install another firmware from the running application. Include the flash
and silicon revisions tested in the app's release notes. The application
repository owns the Hub card and the release asset.

### CPU1 boot probe

The `cpu1-probe` feature exposes `fm1::cpu1`. Call the unsafe `probe()` for a
one-shot test or `start()` for a persistent worker once on CPU0 before board
startup. The fixed SRAM entry `fm1_cpu1_probe_word` either returns
`response(challenge)` or calls `ready(challenge)` and stays in its loop.
Only `BootStatus::Passed` indicates success. For a persistent worker, check
`healthy()` alongside an application progress counter. A failing worker
can report a terminal error with `fault_and_park()`. On CPU0 use `stop()`
for terminal shutdown and leave the worker's storage reserved until reset.
See the module's safety contracts and the [watchdog example](examples/watchdog.rs).

Build the dedicated image with `./fm1/scripts/build-example.sh cpu1-probe`.
Install `target/firmware/cpu1-probe.fwsc` as application firmware using the
M-Bootloader procedure above. Power-cycle the unit and read the PLAY LED.

| PLAY indicator | Observation |
| --- | --- |
| Steady green | CPU0 received the expected reply and checked CPU1's core number and three stack-register samples. |
| One amber pulse | CPU0 reached the startup deadline or poll limit without a reply. |
| Two amber pulses | A core or stack register failed validation. |
| Three amber pulses | The computed reply was wrong or changed during shutdown. |
| Four amber pulses | CPU1 reported an exception or CPU0 observed a new debug cause. |

Amber pulses repeat every two seconds. Press PLAY to return to download mode.
If the CPU0 reporter never starts, hold REC while powering on to reach the
bootloader. A CPU0 exception during the probe or a failed hold-register readback
stops startup. A dark LED alone cannot identify which instruction ran.

The reset prefix holds CPU1 before the CRT initializes RAM. CPU0 installs
the peer's SRAM entry at `0x01c7fff8`, also the SOFT6 vector, and temporarily
opens the PC limits for the ROM handoff. CPU1 leaves the ROM context with
`rti`, checks `cnum`, `usp`, `sp` and `ssp`, then calls a fixed Rust function
with one timer-derived integer. It publishes its reply and parks in SRAM.
CPU0 bounds the wait to 480,000 TIMER4 ticks (20 ms at 24 MHz), asserts hold,
and restores the vectors, divider, PC limits and top-RAM protection before
initializing the board. Both 1 KiB peer stacks and the two 32-byte mailbox
lines belong to the probe for the lifetime of the image.

For a persistent worker, choose one startup order in CPU0 initialization
with interrupts masked. Use `cpu1::start()` before `Board::take()` for an
early launch. If a peripheral needs the board clock while CPU1 is held,
take the board first, finish setup (including Bluetooth calibration), then
call `cpu1::start_with_timers(&board.timers)` before starting audio.
The second path reads the running counter for the same 20 ms deadline.
It leaves TIMER4 running even on failure. Either path requires the CPU1
reset prefix and permits only one attempt per boot. Leave cache RAM
unclaimed for a dual-core application.

`cpu1::ready(challenge)` can return on CPU1 before CPU0 decides whether
startup succeeded. Even a timeout can leave a worker stopped partway
through its next operation. Keep the worker safe to stop throughout
startup. For example, let CPU0 publish the first job with a release store
only after `BootStatus::Passed` and let CPU1 wait for it with an acquire
load. A failed launch does not return buffers or locks to CPU0.

Persistent workers can place the user stack at ROM entry using the BSP's
[CPU1 stack monitor](runtime/CPU1-STACK.md). A single push below the stack
floor changed memory and raised an exception on both cores of a physical FM-1.
The BSP uses the monitor for fault reporting. See the
[hardware results](../docs/cpu1-stack-qualification.md#fm-1-hardware-result).

The CPU1 diagnostics explicitly link the probe startup archive. In the
one-shot image, all Rust on CPU1 is the
integer function in `examples/cpu1-probe.rs`. It has no access path to
application callbacks, BSP peripherals or the CPU0 critical-section backend.
Even a capture-free user function could reach a static protected by that
backend on both cores. Masking CPU0 interrupts only excludes CPU0 handlers.
The pi32v2 compiler runtime already takes the hardware `lockset` lock inside
atomic read-modify-write helpers. A future critical-section backend using
that lock must account for an atomic operation inside a critical section.
Assembly seeds and publishes the mailbox words. CPU0's Rust code checks
the register samples after hold for a one-shot probe. For a persistent
worker it checks the samples after the reply barrier and again before
returning success. A failed check forces a hold even if a later sample
looks correct. This relies on aligned SRAM word transfers, the chip's
synchronization instruction, and the hardware hold.
A passing boot tests those operations on that unit for this exchange.

The [FM-1 hardware traces][cpu1-traces] record nine successful starts across
whole-chip resets and a timeout on a late re-release. The [documented boot
sequence][cpu1-sequence] gives the register and ROM details. The probe runs
once per boot using the bootloader's power configuration. [Other FM-1 firmware
has reported unit-dependent SRAM misreads under dual-core load][cpu1-units].
The [persistent audio-block probe](../fm1-rticx/README.md#persistent-cpu1-audio-probe)
uses the same early hold and checked boot to keep a fixed worker in SRAM.
RTICX tasks and resource ceilings on the FM-1 continue to execute on CPU0.

[cpu1-traces]: https://github.com/jvitkauskas/pi32v2-isa/blob/058b89bb835d12b194a9f13f51ec153c1d6cc24b/hw/fm1-2026-10-24-app4/README.md
[cpu1-sequence]: https://github.com/jvitkauskas/pi32v2-isa/blob/058b89bb835d12b194a9f13f51ec153c1d6cc24b/docs/CPU1.md
[cpu1-units]: https://sbegueria.github.io/fm1-dev-wiki/Second-Core.html

### SRAM and stack watermarks

`fm1.ld` gives an application one 496 KiB SRAM region,
`0x01c00000..0x01c7c000`. The two default CPU0 stacks take the top 16 KiB,
leaving up to 480 KiB for the following sections in address order.

| Section | Contents |
| --- | --- |
| `.fm1_radio` | The Bluetooth driver's baseband buffer and PLL table, first in SRAM when linked |
| `.fm1_stage`, `.fm1_plugins`, `.fm1_app` | Uninitialized application storage with separate output names for existing linker scripts |
| `.fm1_uninit` | Storage the startup code neither copies nor clears |
| `.bss` | Zeroed statics |
| `.fm1_storage_ram` | Flash transaction and CPU1 park code, when linked, at `0x01c40000` or above |
| `.data` | Initialized statics and other SRAM code, copied together with `.fm1_storage_ram` |
| `.cpu1_scratch` | CPU1 mailbox and probe stacks when linked |
| `.fm1_loader_id` | 48 bytes when the application links `identity::bootloader()` |

An ordinary zero-initialized `static` needs no attributes. For a large
buffer that the firmware fills before reading, use
`#[unsafe(link_section = ".fm1_uninit")]` on dedicated `MaybeUninit`
storage. Startup then doesn't spend time clearing it.

The region includes memory that the bootloader, its update stage and the
download plug-ins use at other times. An application never returns to them.
It must hand over by a reset, as `enter_download_mode()` does. Check the
[m-bootloader memory map][loader-spec] for the target loader.

A direct call on pi32v2 reaches 4 MiB. Code at the bottom of SRAM would be out
of reach of code in flash, so `.data` starts at `0x01c40000` or above.
With the default stacks, `.data`, `.cpu1_scratch`, and `.fm1_loader_id`
therefore share at most 224 KiB of the 480 KiB budget.

Include `fm1-stack-watermark.x` after `fm1.ld` or `fm1-assets.ld` in the
final application linker script to paint the stacks at startup. Include it
after any custom stack layout, including `fm1-cpu1-stack.x`. Reserve the
entire range exclusively and set `__fm1_cpu0_stack_floor` for a custom
CPU0 supervisor stack. The defaults are 8 KiB per CPU0 stack and 1 KiB per
CPU1 probe stack. Call `fm1::stack::watermarks()` on each core outside
deadline-sensitive work. Untouched slots or values matching the paint can
overstate free space. Keep the hardware stack monitor enabled.

[loader-spec]: https://github.com/jvitkauskas/m-bootloader/blob/eb4f2c1f83f30f99508d065cb98089e086b2440e/docs/SPEC.md

## Use from another crate

Add `fm1 = "0.3.7"` under `[dependencies]` in your application's
`Cargo.toml`, or create a new binary crate with the [published BSP][crate].

```sh
cargo new --bin my-app
cd my-app
cargo add fm1@0.3.7
```

Keep the target specification in the application root so Cargo can load it
before building dependencies. The [blink example][blink-example] shows how
to use `fm1::entry!` and supply a panic handler in `src/main.rs`.

```sh
release=https://raw.githubusercontent.com/fm1-rust/fm1-rust/refs/tags/fm1/v0.3.7/fm1
curl -fsSLo pi32v2-none.json "$release/targets/pi32v2-none.json"
# For a new project, replace Cargo's generated main.rs with the blink example.
curl -fsSLo src/main.rs "$release/examples/blink.rs"
```

You can type-check the example on the host with `cargo check`. To build
firmware, install the host packager and set `RUSTC` and `PI32V2_BIN` as shown in
[Build and flash](#build-and-flash). The `fm1` build script supplies the
startup code and linker script.

```sh
(
  unset RUSTC RUSTFLAGS CARGO_ENCODED_RUSTFLAGS CARGO_BUILD_TARGET
  cargo install --locked --git https://github.com/fm1-rust/fm1-rust \
    --tag fm1/v0.3.7 --no-default-features fm1-cli
)
export RUSTC_BOOTSTRAP=1
export CARGO_TARGET_PI32V2_NONE_LINKER="$PI32V2_BIN/ld.lld"
export RUSTFLAGS="-C link-arg=-Tfm1.ld"
cargo build --release --target ./pi32v2-none.json \
  -Zjson-target-spec -Zbuild-std=core,compiler_builtins \
  -Zbuild-std-features=compiler-builtins-mem
fm1 package --app-only target/pi32v2-none/release/my-app
```

For a different binary name, replace `my-app` in the packaging command.
Select `target/pi32v2-none/release/my-app.fwsc` in [M-Flasher][flasher].

The patched compiler stores `lib.rmeta` and `lib.rmeta-link` as raw data in
Rust archives. LLD warns about these entries even with LTO because it still
receives `compiler_builtins` intact. To use the same workaround as the
examples and CI, set `CARGO_TARGET_PI32V2_NONE_LINKER` to the absolute path
of `fm1/scripts/pi32v2-ld.sh` in this checkout before building. It removes
just those entries from temporary copies before running LLD. Cargo keeps
the original archives, and CI treats other linker messages as errors.

### GitHub Actions CI

Add this workflow to your repository as `.github/workflows/fm1.yml`. It
builds your project's default Cargo targets in release mode and links firmware
binaries for the FM-1. The workflow supplies the target specification and
patched toolchain. Run host unit tests in a separate job with `cargo test`.

```yaml
name: FM-1
on:
  pull_request:
  push:
    branches: [main]
permissions:
  contents: read

jobs:
  firmware:
    uses: fm1-rust/fm1-rust/.github/workflows/pi32v2-build.yml@main
```

For reproducible CI, replace `main` with the full commit SHA of the workflow
you tested. The workflow caches the two verified release archives.

Firmware CI runs LLVM's machine verifier with `-Cllvm-args=-verify-machineinstrs`.
It checks register liveness during code generation. For example, it detected
[incorrect liveness information after register-pair spills in WaveGraph's USB
and audio handlers](https://github.com/jvitkauskas/pi32v2-rust/issues/4).

For a workspace member such as `wavegraph-fm1`, add the following `with`
block to the `firmware` job. This example uses a committed `Cargo.lock` and
uploads the linked ELF for a binary named `wavegraph-fm1`.

```yaml
    with:
      args: |
        --locked
        --package=wavegraph-fm1
      artifact-name: wavegraph-fm1-elf
      artifact-path: target/pi32v2-none/release/wavegraph-fm1
```

`args` takes one Cargo argument per line. For example, add `--example=blink`
to select a firmware example or `--features=audio` to enable a project
feature. Library crates can omit both artifact inputs.

For a custom build or a flashable `.fwsc`, set `script` to a checked-in
executable, for example `ci/firmware.sh`. It runs from your checkout root
with `args` as positional arguments. The workflow sets `RUSTC`,
`RUSTC_BOOTSTRAP`, `PI32V2_BIN`, `PI32V2_TARGET` and the
target linker and linker flags. Use `"$PI32V2_TARGET"` in the Cargo command
above. If a script replaces `RUSTFLAGS` to use another linker script, include
`$PI32V2_RUSTFLAGS` to keep the warning policy and verifier without inheriting
`-Tfm1.ld`. Downstream workflows have `fm1` on the host PATH. Run
`fm1 package --app-only <ELF>` for `fm1.ld` or `fm1 package <ELF>` for
`fm1-assets.ld`. Set
`artifact-path` to the resulting file or a single glob relative to your
checkout.

## License

Original BSP code is licensed under the [MIT License][mit].

### Upstream sources

Julius Vitkauskas’s [Rust blink example][blink-origin] and its [C predecessor][c-blink]
supply the startup assembly, linker layout, pi32v2 target, timer interrupt,
PLAY wiring, return-to-bootloader sequence and ST7789 bring-up. His [MIT-0
license][mit-0] permits us to distribute these adaptations under MIT.

`fm1` incorporates Rust code adapted from Felucca’s C headers under the
[Mozilla Public License 2.0][mpl]. The default build uses the [panel input
scanner][panel-driver], [ADC setup][adc-driver], [TRS MIDI receiver](src/trs_midi/hw.rs),
[USB controller][usb-controller], and [USB endpoint driver][usb-driver]. The `audio` feature
enables the port of the [ALNK0 audio driver][audio-driver] by Leo Kuroshita
(Hügelton Instruments) and Kerem Kilic (Ellic Studio).
The `firmware-update` feature ports Felucca's [MPL-2.0 first-stage update
protocol][update-driver] to [Rust](src/usb_midi/update/stage.rs). The Hub
packager builds the second-stage loader from the same upstream revision.

The panel matrix and headphone switch wiring follow the [Felucca board map][felucca].
The physical control names follow [Charles Vestal’s panel map][panel-labels].
The green PLAY indicator uses the position measured by [Araminta][play-green].
Piano expression uses Felucca’s row-drive and probe wiring and the strike curves
from Charles Vestal’s [MPL-2.0 `fm1-base` touch library][touch-driver].

The [cache RAM driver](src/cache_ram.rs) and its [SRAM routine](runtime/cache_ram.S)
adapt Henri David's MPL-2.0 [Felucca cache RAM implementation](https://github.com/hugelton/felucca-bsp/blob/1469240242ff4bd7a5d8b0fe4ea910cb3c894daa/chip/fm1_cache_ram.h).

The `usb-host` controller adapts the MPL-2.0
[USB host in felucca-bsp](https://github.com/hugelton/felucca-bsp/blob/eb01a61b0a0fb0a356aadd34838ae6f215f1654b/chip/usb_host.c)
by Adrien Tibi (Recursive Field Instruments) and Kerem Kilic (Ellic Studio),
with the [mass-storage extension](https://github.com/mlcmgmt/fm1-usb-stick/tree/4b7a95b71637f42cf123645ae10ef39da9f95d19/upstream)
by Midlife Crisis Management. Their firmware informed the reset timing
and endpoint programming. Embassy handles USB enumeration and mass storage.

The root reset frame check, EP0 status length, and delay before the
first SCSI command follow [FLUTTER's FM-1 hardware observations](https://github.com/substatica/flutter-fm1/blob/beta-usb-stick/docs/DESIGN.md)
and [USB host changes](https://github.com/substatica/flutter-fm1/blob/beta-usb-stick/patches/bsp/0001-usb-host-msc.patch).

### Bluetooth sources

The `bluetooth` feature includes [WL82 startup](src/radio/) and the
[Bluetooth driver](src/bluetooth/)
translated from [`felucca-bsp`][ble-notice]. The [interrupt entry
points](runtime/ble_entry.S) adapt [Henri David's WL82 code][ble-irq].
See the [protocol stack's source history][ble-stack] for the relationship
between Optimist, `fm1-base`, and `felucca-bsp`.

- [MPL-2.0][mpl] covers the radio headers, copyright (C) 2026 Henri David,
  and platform code by Leo Kuroshita (Hügelton Instruments) and Charles
  Vestal, copyright (C) 2026.
- [Apache-2.0][apache] covers the [startup table][ble-table] and
  [calibration code][ble-cal]. Optimist recorded and packed the radio writes
  from M-VAVE's FM-1 V15 firmware, copyright (c) 2026 Zhuhai Shengke / M-VAVE.
  The radio initialization and calibration originate in the JieLi AC79
  AIoT SDK, copyright (c) 2024-2026 Zhuhai Jieli Technology Co., Ltd.
  Charles Vestal rewrote the calibration in C, copyright (C) 2026.
  The Rust port translates the packed table and uses an unsigned right
  shift for a constant division by four in the calibration data.

### Contribution

Changes to files with their own license notices follow those notices. Unless
you explicitly state otherwise, you license other contributions you
intentionally submit to this crate under the [MIT License][mit].

[crate-badge]: https://img.shields.io/crates/v/fm1?logo=rust
[crate]: https://crates.io/crates/fm1
[docs-badge]: https://docs.rs/fm1/badge.svg
[docs]: https://docs.rs/fm1/
[ci-badge]: https://github.com/fm1-rust/fm1-rust/actions/workflows/fm1.yml/badge.svg?branch=main&event=push
[ci]: https://github.com/fm1-rust/fm1-rust/actions/workflows/fm1.yml
[chat-image]: https://img.shields.io/badge/discord-join_chat-blue.svg
[chat-link]: https://discord.gg/2yUMXqcHpk
[fm1-rticx]: https://docs.rs/fm1-rticx/
[ble-stack]: ../fm1-bluetooth/README.md
[ble-monitor]: ../tools/ble-hercules/README.md
[ble-rx]: https://github.com/w0ts/optimist/blob/0c8769e946f89d3a463155b0a17982fe69774558/docs/BLE-HW-FACTS.md#L268-L272
[usb-log-reader]: https://github.com/fm1-rust/fm1-rust/tree/main/fm1-cli
[waveform-example]: https://github.com/fm1-rust/fm1-rust/blob/862c16498a68b92a2d174140edf0e73e021aaf22/fm1-rticx/examples/rticx-waveform.rs
[mit]: https://github.com/fm1-rust/fm1-rust/blob/main/fm1/LICENSE
[mit-0]: https://spdx.org/licenses/MIT-0.html
[mpl]: https://www.mozilla.org/MPL/2.0/
[apache]: https://www.apache.org/licenses/LICENSE-2.0
[ble-notice]: https://github.com/hugelton/felucca-bsp/blob/135fe4ba3ae1c7988a0c95e41eda4cf22d556844/NOTICE#L72-L84
[ble-irq]: https://github.com/hugelton/felucca-bsp/blob/135fe4ba3ae1c7988a0c95e41eda4cf22d556844/chip/fm1_ble.h
[ble-table]: https://github.com/hugelton/felucca-bsp/blob/135fe4ba3ae1c7988a0c95e41eda4cf22d556844/chip/ble_rf_tables_v15.h
[ble-cal]: https://github.com/hugelton/felucca-bsp/blob/135fe4ba3ae1c7988a0c95e41eda4cf22d556844/chip/fm1_rf_cal.h
[blink-origin]: https://github.com/jvitkauskas/pi32v2-isa/tree/701a76faf103d1889d9bdf67987b872899c27257/examples/fm1-blink-rust
[c-blink]: https://github.com/jvitkauskas/pi32v2-isa/tree/701a76faf103d1889d9bdf67987b872899c27257/examples/fm1-blink
[blink-example]: https://github.com/fm1-rust/fm1-rust/blob/fm1/v0.3.7/fm1/examples/blink.rs
[rust-fork]: https://github.com/tidelands/pi32v2-rust/releases/tag/pi32v2-1.101.0-1
[llvm-tools]: https://github.com/tidelands/pi32v2-llvm/releases/tag/pi32v2-23.1.8-6
[audio-clock]: https://github.com/fm1-rust/fm1-rust/blob/main/docs/audio-clock/README.md
[flasher]: https://github.com/jvitkauskas/m-flasher/blob/main/docs/usage.md
[felucca]: https://github.com/hugelton/felucca-bsp/tree/2a5af3dfc8bccb92e37d48a3e7e0bf9a5827e51f/boards/fm1
[play-green]: https://github.com/Wulgaren/Araminta/blob/62911ec19b1010b16d2ab508e91eed08775386e6/firmware/src/ui_input.c#L29-L30
[adc-driver]: https://github.com/hugelton/felucca-bsp/blob/f869dfa8dc3c081f040407e370d303349e4444d5/boards/fm1/fm1_adc.h
[audio-driver]: https://github.com/hugelton/felucca-bsp/blob/f869dfa8dc3c081f040407e370d303349e4444d5/boards/fm1/fm1_audio.h
[usb-controller]: https://github.com/hugelton/felucca-bsp/blob/f869dfa8dc3c081f040407e370d303349e4444d5/chip/fm1_usb.h
[usb-driver]: https://github.com/hugelton/felucca-bsp/blob/f869dfa8dc3c081f040407e370d303349e4444d5/chip/usb.c
[update-driver]: https://github.com/hugelton/felucca-bsp/blob/1469240242ff4bd7a5d8b0fe4ea910cb3c894daa/chip/ota.c
[panel-driver]: https://github.com/hugelton/felucca-bsp/blob/f869dfa8dc3c081f040407e370d303349e4444d5/boards/fm1/fm1_input.h
[panel-labels]: https://github.com/charlesvestal/fm1-base/blob/7932dff6f1474cc8c3420e0df75eb75879e47319/device/panel.c
[touch-driver]: https://github.com/charlesvestal/fm1-base/blob/7932dff6f1474cc8c3420e0df75eb75879e47319/lib/touch.c

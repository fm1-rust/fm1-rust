# FM-1 TrouBLE monitors and wireless MIDI keyboard

Exercise the WL82 through the in-process [HCI controller](../../fm1-bluetooth/src/hci.rs)
and the published [TrouBLE host](https://docs.rs/trouble-host/0.8.0/).
The default build tests scanning. The `connect` feature also tests an
open connection to the DJControl Mix Ultra, an ATT MTU exchange, and
HCI transmit credits. The `midi` feature adds MIDI input over that
connection. The `encrypted` feature requires link encryption before
TrouBLE can begin discovery. The [Hercules monitor](../ble-hercules/README.md)
exercises the separate built-in MIDI host. The `--peripheral` build turns
the FM-1 into a [wireless MIDI keyboard](#wireless-midi-keyboard).

The `--rticx` build runs the encrypted monitor while playing a tone,
scanning the panel, and drawing the audio waveform. Each app starts
one controller on CPU0 and keeps it alive across connections. Starting
a new controller requires a board reset.

## Build

Set `RUSTC` to the patched pi32v2 compiler and `PI32V2_BIN` to its LLVM
bin directory. From the repository root run `./tools/ble-scan/build.sh`.
The app-only image is `tools/ble-scan/target/firmware/ble-scan.fwsc`.
For the report parser tests, use a regular host toolchain and run
`cargo test --locked --manifest-path tools/ble-scan/Cargo.toml`.

## RTICX audio and Bluetooth

Run `./tools/ble-scan/build.sh --rticx` and flash
`tools/ble-scan/target/firmware/rticx-ble-waveform.fwsc` with M-Flasher.
This firmware plays a continuous tone, including during scans and pairing.

1. Start with MASTER down. Raise it slowly and listen for a steady 220 Hz
   tone. The trace shows the left channel after MASTER gain. Hold FX for
   440 Hz and release it to return to 220 Hz.
2. Turn on the Hercules. Look for `RTICX D / ENCRYPTED` and `MIDI READY`.
   Spin both platters and move the faders. Check that `EVENTS` and
   `BLOCKS` advance, `BAD` and `XR` stay at zero, and the tone stays clean.
3. Tap PLAY to disconnect and reconnect. Power cycle the Hercules, then
   try booting with it already on. A short PLAY press also retries a
   failed setup. Let a pending connect attempt finish first. A stopped
   host or failed radio startup needs a reboot.
4. Photograph the counters after the test. Hold PLAY for two seconds to
   return to M-Flasher. Holding PLAY at boot also enters download mode.

For an RX trace, build with `./tools/ble-scan/build.sh --rticx --features handoff`.
Hold FX after connecting or reconnecting. The 440 Hz tone and waveform
continue while the text shows the most recent handoff. Release FX to
return to the live counters.

- `IN` and `UP` show the flags before and after link setup, followed by
  its duration in microseconds (`US`) or milliseconds (`MS`).
- `L0` and `L1` show discarded discovery completions. `D0` and `D1`
  show the first connected completion in each slot, including an error
  with a damaged header. A dash means no such sample. The last three
  columns show both headers and RX status.
- In the hex `FL` byte, bits 0 and 1 are the two filled flags. Bits 2,
  3, 4, and 5 give RXTOG, the software cursor, expected SN, and central
  role. The registers can change between reads.
- `OLD` and `NEW` give times in microseconds from `IN` for the discovery
  and connected rows. The optional trace stores 84 bytes in SRAM. It reads
  headers only while the driver holds a filled slot.
- `PRE` and `ONE` count stable snapshots with one filled slot during
  handoff and steady reception, respectively. The adjacent `OFF` counts
  the subset in which only the slot opposite the software cursor was
  filled. During handoff the cursor is provisional and a discovery
  completion can contribute to `PRE`. Steady reception begins once
  both slots have carried connected reports and the cursor is established.
- `PAIR` counts stable full-ring observations during steady reception.
  `DIF` counts observations where RXTOG disagreed with that cursor.

All counters span reconnects and saturate at 65535. A held slot can
appear more than once, including after the driver drains half a pair.
The counts alone cannot establish the order in which hardware wrote the
descriptors. Photograph the FX screen after fresh MIDI on reconnect,
especially if `ONE`'s `OFF` or `DIF` increases. Neither comparison changes
which slot the driver consumes.

If you see `WL82 BUSY / RESET`, record which transition failed and
whether `BLOCKS` still advances. The driver could not confirm that the
radio stopped. Its DMA slots stay reserved until you reset the FM-1.
`STOP TIMEOUT` refers to a separate wait for disconnection.

`BAD` counts invalid MIDI headers on the current attempt. `MISS` counts
link establishment timeouts since boot. The other diagnostics also span
reconnections.

- `XR` counts audio overruns. `GAP` is the longest interval between
  serviced audio interrupts, in microseconds. Each block spans 128 frames
  at 544 crystal ticks per frame, about 2901 microseconds at 24 MHz.
- `PANEL` is the longest interval between TIMER5 entries in microseconds.
  A column scan is due every 100 microseconds. Both gap measurements
  include delays from other interrupts.
- `U` and `S` show the remaining bytes of untouched stack paint for the
  user and supervisor stacks. The linker reserves 24 KiB each. These
  estimates can overstate the remaining space if a frame skips writes.

The [RTICX app](src/rticx.rs) calibrates the radio before starting ALNK0.
Audio runs at priority 4 and panel scanning at 3. The Bluetooth host
runs on SOFT1 at priority 2 and can preempt both the display task on
SOFT0 and SPI1 completion at priority 1. The BSP owns the radio interrupts.
The host task polls both the TrouBLE runner and the client with one waker.
Its [Embassy clock](src/clock.rs) uses the 100 Hz BSP tick and one
alarm for the earliest deadline. Keep every Embassy timer in that task.
The display uses the independent RTICX delay queue.

### Diagnosing startup

The test D image prints the radio startup result before enabling RTICX.
Only the display task starts immediately. It paints text and a waveform,
waits for the RTICX clock, then queues the host and yields.

`POLL` counts completed passes through the host and client, modulo 2^30.
`WAIT` means the last pass returned pending. The counter is independent
of how often the MIDI status changes. While the first host frame is
pending, REC blinks if passes keep completing.

With the Hercules off, compare two `POLL` readings ten seconds apart.
The 10 ms scan timer accounts for about 1,000 polls in a quiet scan.
Nearby advertisements can add more. Check that the waveform keeps
moving both during scanning and while receiving MIDI.

If the display stops updating, note the last line and the lit button
besides PLAY and whether REC blinks. The panel task reports progress even
when the display cannot run. The light goes out after the first host
snapshot reaches the LCD.

| Button | Last checkpoint |
| --- | --- |
| HOME | Waiting for the display task |
| EDIT | Display task entered or reading the first host snapshot |
| SEQ | Starting asynchronous text update |
| ARP | Text complete, starting waveform |
| GLO | Waiting for the RTICX timer |
| SAVE | Requesting the Bluetooth task |
| ENV | Taking the prepared controller |
| LFO | Building the TrouBLE host |
| FX | Polling the runner |
| SEL | Polling the client |
| OCT- | Capturing a host snapshot |
| OCT+ | Host status or error published, waiting for the screen |

Run `cargo test --locked --manifest-path tools/ble-scan/Cargo.toml --features rticx --bin rticx-ble-waveform`
to check wakeups, simulated scanning, connection timeout, retry, and
display updates on the host. Radio timing and audio continuity need a board.

## Wireless MIDI keyboard

Run `./tools/ble-scan/build.sh --peripheral` and flash
`tools/ble-scan/target/firmware/ble-peripheral.fwsc` with M-Flasher.
This app uses one open BLE-MIDI connection. A nearby host can connect
without pairing.

1. Wait for `ADVERTISING`. On a Mac, open MIDI Studio in Audio MIDI Setup,
   click Configure Bluetooth, and connect to `FM-1 MIDI`.
2. `CONNECTED` means the link is up. `MIDI READY` and a green PLAY LED
   mean the host subscribed to notifications.
3. Route the input to an instrument in your DAW. Play the keys or tap
   PLAY to send middle C (MIDI note 60). Check that `TX` increases for
   both the press and release.
4. Send notes 53 through 79 back from the DAW. Check that `RX` increases,
   the corresponding keys light while held, and `BAD` stays at zero.
   The keyboard does not echo incoming events.
5. Disconnect and look for `ADVERTISING` again. Reconnect and play a few
   notes. Hold PLAY for two seconds to return to M-Flasher.

Run the keyboard tests on the host with
`cargo test --locked --manifest-path tools/ble-scan/Cargo.toml --features peripheral --bin ble-peripheral`.

## Default scanner on the FM-1

1. Save the app you want to restore. Install the scanner with M-Flasher.
2. Disconnect the DJControl Mix Ultra from USB and other Bluetooth hosts.
   Turn it on after the FM-1 shows `SCANNING`.
3. Check that `ADV` (advertisements) and `RSP` (scan responses) increase.
   The monitor shows the Hercules when its name appears, along with its
   address, address type (`PUB` or `RND`), and whether it advertised the
   BLE MIDI service. Other MIDI advertisers can also appear. A name alone
   does not authenticate a device.
4. Each round scans for three seconds. `PAUSED` means the host has finished
   disabling scanning. The results should stay still for one second.
   The next round clears them and must rediscover the controller. If a
   report arrives during the pause, the monitor stops with an error.
5. Turn off the controller for a full round. Its name should disappear
   until you switch it back on. Hold PLAY for two seconds to return to
   M-Flasher.

### Repeat the startup check

After changes to board startup or RF calibration, keep the same scanner
image installed for a series of starts. Record the revision, FM-1,
bootloader version, and power source. Count power cycles separately
from software resets, including resets through M-Flasher. The P33 power
controller can retain settings across a software reset.

If all three supply setup attempts fail, the scanner stops before
`02 START WL82`. It displays the last P33 bridge error. `P33 BUSY`
means the bridge was already selected or busy. `P33 TIMEOUT` means
a byte transfer did not finish within the poll limit. Hold PLAY for
two seconds to exit. A successful setup only confirms that the bridge
transactions completed. The peripheral and waveform images display
the same P33 errors if the BSP refuses to start the radio.

For each start, release PLAY and check for `SCANNING`, then `PAUSED`,
then `SCANNING` again. Check reception with a known advertiser as in
the steps above. Record starts and successful receptions separately.
Report the number of successful starts out of all attempts, including
any hangs, restarts, or unexpected returns to USB download mode.
`02 START WL82` is the last message drawn before controller startup.
It cannot identify the instruction that stopped making progress.

## Test a connection

Run `./tools/ble-scan/build.sh --features connect` and install the
resulting `ble-scan.fwsc` with M-Flasher. Disconnect the Hercules from
USB and other Bluetooth hosts.

1. Check for `HCI CONNECT` on the FM-1. Turn on the Hercules after
   `SCANNING` appears. The monitor selects it by name, stops scanning,
   and connects to the address and address type from the report.
2. Look for `ACL OK`, an ATT MTU above 23, and `TX DONE` of at least
   one. TrouBLE proposes an MTU of 247 bytes. Each `TX DONE` counts a
   host packet reported in an HCI Number Of Completed Packets event.
   Moving controls has no effect here. This build stops before service
   discovery and subscription.
3. Tap PLAY after `ACL OK`. The FM-1 requests a disconnect and waits
   for confirmation. Expect `LOCAL STOP`, then a new scan and another
   `ACL OK` when the Hercules advertises again.
4. Power off the Hercules. Expect `LINK LOST` followed by `SCANNING`
   in the next round. Switch the Hercules back on and verify that the
   MTU and transmit count return. Hold PLAY for two seconds to return
   to M-Flasher.

`MTU DEFAULT` is inconclusive. TrouBLE 0.8 completes client setup for
both a valid MTU response and an ATT error. An MTU of 23 alone cannot
distinguish these cases. `NO TX CREDIT` means the host completed client
setup without seeing a returned transmit credit before the deadline.
The monitor allows five seconds to connect and four seconds for the MTU
exchange and credit. It retries after a timeout or a lost link.

## Test MIDI input

Run `./tools/ble-scan/build.sh --features midi` and install the app-only
image with M-Flasher. Keep the Hercules disconnected from USB and other
Bluetooth hosts. The display says `MIDI INPUT / OPEN LINK`.

1. Turn on the Hercules during `SCANNING`. Look for `MIDI READY` after
   discovery. This means the controller accepted the subscription.
   The monitor shows the negotiated MTU and the MIDI I/O value handle.
2. Move a fader, turn a jog wheel, and press a button. Check that `NTF`
   (notifications), `EVENTS` (decoded MIDI events), and the last message
   update. One notification can contain several events. The message
   shows the event type and up to three MIDI bytes in hex, padded with
   zeros. `BAD` counts invalid BLE-MIDI headers. It should stay at zero.
3. Tap PLAY on the FM-1 and check for `LOCAL STOP`. After reconnection,
   move a control again. Repeat after power cycling the Hercules. Each
   round discovers handles and resets the counters and decoder. Hold
   PLAY for two seconds to return to M-Flasher.

If discovery or subscription fails, note the status and any hexadecimal
`ATT ERR` code. `AUTH NEEDED` indicates that the peer requested
authentication, encryption, or a longer encryption key. The open
`midi` build does not pair. It retries after a failed attempt.

The client caches up to eight primary services for peers that reject
direct UUID lookup. The monitor uses four receive slots at both L2CAP
and the GATT notification listener to handle a full HCI receive batch.
TrouBLE 0.8 does not report missed notifications through its listener.
The counters describe received data and cannot prove lossless delivery.

## Test encrypted MIDI input

Run `./tools/ble-scan/build.sh --features encrypted` and install the
resulting `ble-scan.fwsc` with M-Flasher. Disconnect the Hercules from
USB and other Bluetooth hosts.

1. Check for `MIDI INPUT / PAIRING`. Turn on the Hercules during
   `SCANNING`. The monitor allows twelve seconds for connection setup,
   including pairing or resuming a bond.
2. Look for `MIDI INPUT / ENCRYPTED` and `MIDI READY`. Move the
   controls and check that `NTF` and `EVENTS` increase while `BAD`
   stays at zero.
3. Tap PLAY on the FM-1. Verify that `ENCRYPTED` clears at `LOCAL STOP`.
   Confirm encryption and fresh MIDI events after reconnection. Repeat
   after power cycling the Hercules.

The controller handles LE Legacy Pairing and AES-CCM in `fm1-bluetooth`.
It reports a successful connection to TrouBLE only after encryption
succeeds. A failed attempt never falls back to an open link.
The monitor selects the device by advertised name. Just Works
pairing does not authenticate that identity.

### Encrypted monitor diagnostics

The monitor answers an early ATT Exchange MTU Request with its receive
limit of 247 and declines connection parameter changes during pairing.
The requests can arrive before encryption. Attribute access and MIDI
still require a successful encrypted connection.

The display shows the operation about to run at each numbered boot
checkpoint. Record the last visible line if scanning never starts.
Holding PLAY for two seconds from startup requests USB download mode
before starting the radio. To bypass the app entirely, hold REC while
powering on the FM-1.

Power cycle the Hercules several times with the FM-1 running. After
each cycle, check for fresh MIDI events on an encrypted link without
pressing PLAY. `MISS` counts attempts since boot where the local link
deadline expired before the first valid packet. It remains visible
after recovery so a successful retry cannot hide an unreliable link.

After a miss, `3E RETRY` appears in yellow. The monitor waits one
second before scanning again, then two seconds after a second miss.
Each attempt requires a fresh advertisement or scan response. A third
consecutive miss shows `NO FIRST PACKET` and waits for PLAY. HCI 3E
alone cannot identify a local timeout. An early peer termination can
also produce that status.

Other setup errors still pause until a short PLAY press.
If the monitor shows `AES FAULT / RESET`, reset the FM-1. The accelerator
is unavailable until reset. A short PLAY press cannot retry this fault.

On any other setup failure, photograph the screen before retrying. The first
error and its protocol phase appear above the raw negotiation fields.
`RSP` shows the six Pairing Response bytes after the opcode. `SEC`
shows the Security Request flags when supplied. `HCI` shows the final
connection status. All codes are hexadecimal. A local disconnect can
produce HCI 16 after an earlier pairing failure. Use the first error
to identify the reason. Ordinary loss of an established link still
triggers automatic reconnect.

The monitor services connection events during MTU negotiation. For an
encrypted link it gives the host 100 ms to process a peer-initiated MTU
exchange before starting the GATT client. The client still has four
seconds to finish the exchange.

If the MTU probe fails, photograph the display before tapping PLAY.
The link has already closed by the time this screen appears.

- `TX` and `RX` show the first ATT opcodes submitted by and delivered to
  the host. `02` requests an MTU, `03` answers one, and `01` reports an
  ATT error. A dash pair means no opcode was observed.
- `ACK 1` means the link acknowledged the host packet containing that
  first opcode. `TX DONE` counts completed host packets across channels.
- `PRE` shows the first ATT and signalling opcodes seen during setup.
  In `PRE ATT 02+ SIG 12+` the two plus signs mean the controller queued
  an MTU response and a parameter update rejection. They do not confirm
  delivery. `HELD` marks a buffered encrypted MTU request. `POST` shows
  signalling and SMP opcodes delivered after handoff.
- `RSP` on this screen is the Pairing Response. The normal scanning
  screen counts advertisements and scan responses from all peers.
- `MTU` is the host's value when the probe ended. It starts at 23.
  `PEER` gives the receive limit in the early request when answered locally.

A short PLAY press restarts scanning. If the controller stays silent,
power cycle it while the FM-1 shows `WAITING FOR HERCULES`.

## Foreground monitors

The host uses a fresh random static address from the BSP. Legacy active
scanning uses a 37.5 ms window every 40 ms without duplicate filtering.
TrouBLE connects directly to a single peer without programming a
controller accept list. The foreground loop polls the same host runner
on CPU0 across rounds. It tracks up to eight MIDI source addresses per
round to associate a service list with a later scan response.

The display takes a snapshot every 100 ms. The central monitors transfer
one row at a time and poll the host between rows. The keyboard also
scans the LED matrix in the foreground. It paints at most one changed
character per column scan to keep the PLAY LED steady.

The [shared clock](src/clock.rs) extends the BSP's wrapping
100 Hz TIMER5 count for Embassy time. Its single alarm wakes the shared
foreground task. The [critical-section implementation](src/runtime.rs) uses the BSP's
interrupt save and restore routines for TrouBLE's packet pool. This is
valid only because CPU0 is the sole core running this app. The scanner
leaves CPU1, USB, and audio idle. It needs neither a heap nor a separate
executor.

# FM-1 USB check

Flash one app-only image on a qualified black FM-1. For the three device
modes, connect the FM-1 straight to a computer with a USB data cable.
Turn MASTER down before tapping **SEL**. Raise it to hear the local
tones. MASTER controls the speaker and headphones. The USB recording
level stays fixed even with MASTER fully down.

## Short test

1. Tap **SEL**. Wait for green PLAY. Record **FM-1 USB Instrument** at
   44.1 kHz stereo while playing a chord on the FM-1. Check for clean,
   continuous tones, about 441 Hz on the left and 882 Hz on the right.
   A MIDI monitor should see notes 53 through 79 on channel 1 with
   matching note-offs. Use a dedicated track because each new session
   sends All Notes Off on channel 1.
2. While still in **SEL**, run `fm1 log` for recent key counts. If several
   MIDI devices answer, use `fm1 log --port 'FM-1 USB Instrument'`.
   Sending note 60 on channel 1 back to the board should light its key
   until note-off. The board does not echo received notes.
3. Stop recording and tap **HOME**. Tap **SAVE** to mount **FM1**.
   Copy `LOGS.TXT` and eject the disk on the computer. The board
   returns to the menu after a USB eject command. If the OS only
   unmounted the disk, tap **HOME** once the disk is unmounted.
4. Try **SEL** again. Check that the Mac sees the instrument again and
   that you can start a fresh recording. Tap **HOME** to choose another
   mode. Hold **PLAY** for two seconds to return to M-Flasher.

Each visit replaces that mode's counters. The disk freezes the latest
completed visits, including the P33 boot result and previous USB ejects.
The REC lamp and `fifo_frames` indicate samples accepted into the CPU
queue. Listen to the recording to verify delivery. `late_dac` counts
late local refills. `event_rx` includes SysEx packets. A successful
`fm1 log` increments `log_replies`.

**SAVE** presents a read-only 4 MiB FAT16 volume generated from RAM and
fixed test bytes. It never opens the FM-1's preset storage. To check a
two-sector read on macOS, run this before ejecting the volume.

```sh
shasum -a 256 /Volumes/FM1/PRESETS.BIN
```

The 1,024 bytes run from 00 to FF four times. The expected SHA-256 is
`785b0751fc2c53dc14a4ce3d800e69ef9ce1009eb327ccf458afe09c242c26c9`.

## Optional checks

- **FX** opens **FM-1 Panel Log**. On macOS, find the new port with
  `ls /dev/cu.usbmodem*`. Substitute its name in
  `screen /dev/cu.usbmodem1234 115200`. PLAY turns green when the
  terminal asserts DTR. Turn a knob, play a key, and type a few letters.
  Check for events, increasing `rx`, and zero `lost` under normal use.
  Quit screen with Ctrl-A, then backslash, then Y. Tap **HOME**.
- **REC** is for a known-good FAT32 stick on a powered OTG adapter.
  Copy logs first. After any device mode, REC reboots the installed app
  to change roles and clears the counters. Tap REC at the fresh menu,
  disconnect the computer, attach the powered stick directly without a
  hub, and tap **SEL**. The board compares eight separate 512-byte reads
  against one 4 KiB read, mounts FAT32, and reads the root directory.
  Without a scratch marker, expect **FAT32 root OK** and no writes.
  When prompted, remove the adapter and retrieve the host log.

## Get the USB host log

USB0 can talk to the stick or the computer, one at a time. At the host
result screen, including after an error, **keep the FM-1 powered**.
Remove the powered OTG adapter, connect the Mac directly, then **tap
SAVE**. This requests a reset into the read-only FM1 disk. It works
independently of the stick. On the Mac run

```sh
cat /Volumes/FM1/LOGS.TXT
diskutil eject /Volumes/FM1
```

For a one-line verdict, tap **HOME** instead of SAVE on the result
screen, then **SEL** at the menu. Run `fm1 log` before playing keys.
New key events can displace the summary from the MIDI log. **HOME**
and **SAVE** from instrument mode still give the full report on disk.

The report includes the result, recording counters, audio error, USB
phase, payload byte count, any driver and transport errors, and up to
eight recent operations. Each row includes the starting logical block
address (LBA), sector count, elapsed microseconds, and outcome. A flush
applies to the whole drive. The longest operation covers all phases,
including verification. The screen's maximum covers recording only.

A command starts with the command wrapper (`CBW`), transfers data
(`OUT` for a write or `DATA` for a read), and ends with the status
wrapper (`CSW`). `SENSE` indicates a follow-up error query. The byte
count excludes both wrappers. A timeout with a complete payload does
not establish whether the stick saved it. Never replay a failed write.

The bench uses the same optional bulk IN observation as usb-browser.
If USB0 is still requesting a packet (0x20) at 500 ms, it keeps the
same request pending for up to two seconds total. `late_in` counts
replies during that extra interval. `last_extra_ms` and `usb_frame_delta`
describe the last observation. The local frame counter alone cannot
show whether the stick saw the request.

This diagnostic reserves 0x01c7c000..0x01c7c80c in the same retained
SRAM used by the standalone stack survey. Only the CPU0 foreground
accesses it. The next boot consumes the checked text once and keeps it
in RAM for that session. A missing or invalid record opens the normal
menu. Copy the log before another reset, power loss, or M-Flasher.
The handoff never writes log data to the stick or onboard flash.

Before showing the SAVE prompt, accepting the release, and entering
each write stage, the board leaves a short progress message in that
same SRAM. A completed report replaces it before the result page is
drawn. If the board restarts unexpectedly, leave it powered, remove
the OTG adapter, connect the computer, and tap **SAVE** at the menu.
An intact progress message starts with `HOST interrupted`. It reports
the last stage entered, without granting permission to resume. The
`boot` line describes the reset that started the exporting session.
A normal handoff from the result screen requests a software reset.

## Scratch drive test

Use a backed-up stick you can afford to erase. Allow at least 4 MiB free
on FAT32 with 512-byte logical sectors, either at sector zero or in the
first supported MBR partition. GPT, exFAT, and FAT16 do not work here.
The test never formats media. A failed write or power loss can still
damage the filesystem. Keep the FM-1 and the adapter powered until the
screen invites you to remove the adapter.

For a slow drive, let the computer allocate a blank recording first.
Run the following command from the repository root in a directory
where `FM1TAKE.WAV` is absent. It creates the file in that directory
and refuses to overwrite an existing file.

```sh
cargo run --locked --manifest-path tools/usb-check/Cargo.toml --example blank
```

1. Copy [FM1WRITE.TXT](FM1WRITE.TXT) and the generated `FM1TAKE.WAV`
   to the root of the stick. The marker contains `FM-1 scratch drive`
   followed by one LF. Move previous takes and `FM1TEST.BIN` off the
   drive first. Eject on the computer.
2. At the fresh FM-1 menu tap **REC**, swap the computer cable for the
   powered OTG adapter with the stick attached directly, and tap **SEL**.
   Wait for **Fill blank WAV?**. Hold **SAVE** for two seconds and
   release it when prompted. **HOME** skips the test before the hold.
   Recovery needs the same fresh confirmation.
3. **Checking blank WAV** rechecks the marker, exact size, reservation
   header, and every zero byte. Recording starts automatically.
   Wait for **WAV write + verify OK** with **524288 PCM frames**.
   Retrieve the host log even on failure. The board stays
   muted. It records fixed tones at 441 Hz left and 882 Hz right before monitor
   gain, paced by the DAC. A complete take lasts about 11.89 seconds.
   Allow extra time for file operations and two full readbacks.
4. After copying the log and ejecting FM1, power off both the FM-1 and
   the stick. The adapter may keep the stick powered independently.
   After power-up repeat **REC**, connect the powered stick, and tap
   **SEL**. Expect **Saved WAV verified** and **524288 PCM frames**
   without a write prompt. Eject as directed and check the WAV on the Mac.

Replace NAME with the actual volume name.

```sh
shasum -a 256 "/Volumes/NAME/FM1TAKE.WAV"
```

The 2,097,664-byte full take should hash to
`646e07fc16dc16cea62d27328b5dd389ccb410dc547df70e39440f59b6216041`.

To exercise file creation, append, and deletion separately, start with
only the marker and neither test file present. The **Write ~2 MiB WAV?**
prompt selects that path. After confirmation the board tests a temporary
file, then allocates and zero-fills the WAV itself. **PREPARING WAV**
can take a minute. A run using the blank file skips those operations.

### Recording counters

The **OTG stick / FINAL** menu identifies this recorder.
The `prepare_*` fields separate preparation from recording.
With a blank file, `prepare_writes=0` is expected.
`produced_frames` counts the DAC blocks
produced during capture in stereo frames. `confirmed_frames` remains
zero if the writer returns before its final successful sync and flush.
Earlier data may already be on the stick.
If the FIFO fills, the test fails. A completed checkpoint can still
be recovered on the next boot. Only a full take passes the recording test.

| Field | Meaning |
| --- | --- |
| PCM frames | Frames in the acknowledged checkpoint, including on an audio error |
| ms | Time from mounting for the recording through the final device flush, excluding verification |
| Peak FIFO | Largest number of queued 128-frame blocks out of 352 slots |
| Max | Longest block read or write during recording, rounded up to the next millisecond |
| WR, Multi, RD | Successful write commands, the subset writing multiple sectors, and successful disk reads |

### Recovery check

For another run, move the previous WAV off the stick on the computer
and eject it first. Repeat the write test. A few seconds into **RECORDING**,
tap **FX** once. Wait for **Checkpoint saved** and copy the log.
Only then power-cycle both devices. Repeat **REC** and **SEL**. At
**Finish verified WAV?** hold **SAVE** for two seconds. Expect **WAV recovered**
with the same frame count. A short take has a different checksum.
Remove the marker on the computer when finished.

This controlled stop leaves the data length at zero. Recovery checks
the exact diagnostic header and every saved sample. Only the new
reservation signature permits zero-filled space after a verified tone
prefix. A gap or any nonzero tail data fails the check. After explicit
confirmation the recorder trims unused space and fixes both lengths.
It cannot repair torn sectors or a damaged FAT. Never unplug
the stick during a write. If the board reports a failure, save the
log and check the drive on the computer before trying again. It
refuses to replace an existing probe, a completed take, or unknown data.

### What the test covers

The board first checks SYNCHRONIZE CACHE support. A failure here stops
the run before the first edit. The sector check uses a newly allocated
file, reads back a 512-byte pattern, appends 37 bytes, verifies both
parts, and removes only that file. It remounts between steps. It never
borrows a raw sector from the partition table or unallocated space.

When creating the file, the writer uses `Volume::set_len` and flushes
the allocation before requesting audio. The directory length includes
unused space until a controlled stop or recovery trims it. A full-length
file alone cannot establish a successful recording.

The 352-sector FIFO holds 352 x 128 / 44100 seconds of audio, about
1.02 seconds. A gap in the DAC clock or a full FIFO fails
the test. A healthy drive receives a final checkpoint of the valid prefix.
Each audio block occupies a 512-byte sector. Issuing a separate command
for each one would require about 345 commands per second before filesystem
overhead. During recording a static RAM buffer combines up to 64 adjacent
sectors into a 32 KiB write. It drains before physical reads, discontinuities, and
flushes. A four-sector read cache keeps recently used FAT and directory
sectors coherent with completed writes. Verification uses a fresh mount
outside both buffers.

The writer follows the existing FAT chain without allocating new clusters
during capture. It requests a device cache flush at the end of each file
operation. Host tests drive the
same FIFO with a simulated DAC clock and command latency. They also simulate
loss of power between ordered whole-sector writes during reservation,
capture, and finalization. They cannot establish device write ordering
or durability on real flash.

## How the image works

MIDI, CDC-ACM, and mass storage each need the same EP1 bulk pair. HOME
drops the current class futures and bus, detaches USB0, and leaves it
detached until the next selection. The Mac sees a new device each time.
The examples share a development USB ID. If a computer retains the old
class after unmount, return to the menu and reconnect the cable.

The [instrument](../../fm1/examples/usb/instrument.rs) adds stereo capture
on EP4 IN. A single DAC stream supplies the clock. Before returning to
the menu the board fills both halves with silence. Only the CPU FIFO is
borrowed across a capture session. USB endpoint DMA storage stays reserved.

Use the same board, trusted loader, and DMA conditions as the
[device examples](../../fm1/README.md#embassy-usb-devices) and the
[USB browser](../../fm1-fat32/README.md#usb-browser). The chip ID check
alone cannot establish transfer bounds or retirement. A copy-engine fault
halts this diagnostic until reset.

## USB role detection

Build the separate `usb-role.fwsc` diagnostic with
`./tools/usb-check/build.sh --role`. Use M-Flasher to load this app-only
image on the same qualified black FM-1 (`0x6f01`) as the menu. The test
reads a drive or answers MIDI identity queries. It never stages an update
or writes to a drive. It has no Hub loader.

Cold boot on battery with **no USB cable**. Check for `USB ROLE  R4`,
`Waiting for USB`, and `D+ 0   D- 0   PD 0`. The detector has no idle
deadline. Run the following sequence on a single boot, starting with
either peer.

1. Connect one trusted FAT32 stick through a powered OTG adapter without
   a data hub. Power the stick first. Expect `D+ 1   D- 0`, then
   `FAT32 OK / entry read` or `FAT32 OK / empty root` within 15 seconds.
   The diagnostic closes the volume and watches for a change. A failed
   read also leaves its result on screen until removal or a rescan.
2. Unplug the whole adapter. Wait for `Waiting for USB`. Connect a
   computer directly with a USB data cable. Expect `D+ 0   D- 0   PD 1`,
   then `USB MIDI configured` and a MIDI port named **FM-1 USB Role**.
   A SysEx query of `F0 00 32 45 00 00 00 40 7F F7` should return the
   bench ID `FM-1_00000003`. Note the hexadecimal session number beside
   `ID only`. An install request displays `Update blocked`.
3. Suspend and wake the computer with the cable attached. Check that
   MIDI answers the query again. If the screen showed `USB MIDI suspended`,
   the resumed session should have a new number. A sleeping host normally
   holds D- low. The experimental removal check tests that line during suspend.
4. Unplug the computer. Wait for `Waiting for USB`, then reconnect the
   powered adapter and stick. Repeat with the adapter empty at first
   and insert the stick later. Expect a fresh root read each time.
5. Reconnect the computer and compare session numbers. The new number
   should differ even if the computer reconnects quickly. The bench
   retains its identity service between drivers. A blocked update from
   the previous connection must clear and the identity query must work.

Also try unplugging during enumeration and while the computer is asleep.
Watch for a return to detection. Repeated suspend and resume indications
on an open cable may indicate that the D- test itself triggers resume.
Record the previous screen and pad readings if the transition stalls.

**HOME** starts a fresh scan without rebooting. **PLAY** returns to
M-Flasher. A quick change between roles may skip the visible wait.
Between two sticks, allow the detector to see an empty socket for
100 ms or use HOME.

`PD 1` means the PHY detected a D+ pull-down. A charging adapter can
produce the same reading. The diagnostic retries detection after a USB
register timeout, removal, or two seconds without configuration, including
after reset or deconfiguration. A transient detector fault overlays the
pad row. Recovery with the same stick leaves its last read result intact.

The LCD holds the last detector sample while a driver owns USB0.
If detection fails, record the readings with the socket open and with
each peer attached, the connection order, and the HOME result. For a
drive, include its model, how it was powered, and any FAT32 error.

## Build

From the checkout root with the [pi32v2 toolchain](../../fm1/README.md#build-and-flash)
configured, run the following commands.

```sh
cargo test --locked --manifest-path tools/usb-check/Cargo.toml
./tools/usb-check/build.sh
```

The default output is `tools/usb-check/target/firmware/usb-check.fwsc`.
The `fm1-fat32-firmware` CI artifact includes the image. This standalone
tool keeps the FAT32 host and graphics dependencies out of the BSP's
default build.

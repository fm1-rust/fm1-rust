# fm1-fat32

[![crates.io](https://img.shields.io/crates/v/fm1-fat32?logo=rust)](https://crates.io/crates/fm1-fat32)
[![docs.rs](https://docs.rs/fm1-fat32/badge.svg)](https://docs.rs/fm1-fat32/)
[![Build status](https://github.com/fm1-rust/fm1-rust/actions/workflows/fm1-fat32.yml/badge.svg?branch=main&event=push)](https://github.com/fm1-rust/fm1-rust/actions/workflows/fm1-fat32.yml)
[![Project Chat][chat-image]][chat-link]

Browse FAT32 directories and stream files on the FM-1. The library is
read-only by default, forbids unsafe code, and needs neither an allocator nor the
standard library. [Embassy](https://docs.rs/embassy-usb/0.7.0/embassy_usb/host/) handles
USB enumeration and mass storage. [sdmmc-async](https://docs.rs/sdmmc-async/)
provides the block interface, FAT32 implementation, and file cursors. The
optional `m-card` feature reads a [microSD card](#microsd-card) instead.

```toml
[dependencies]
fm1-fat32 = "0.3.0"
```

**Power the stick externally.** Plug one drive directly into a powered
OTG adapter. The FM-1 cannot supply VBUS. Hubs are unsupported. Use a
setup meeting the [USB host DMA requirements](https://github.com/fm1-rust/fm1-rust/blob/fm1/v0.3.1/fm1/README.md#usb-drive-host).
Both USB examples use the same USB0 port as USB MIDI and the downloader.

## USB writes

**Experimental.** Use an expendable FAT32 stick. The `usb-write` feature
enables writes in the existing Embassy and sdmmc-async stack. Opening
the drive still yields a read-only handle. Call `Drive::into_writable`
before mounting to get a `WritableDrive` that implements `BlockWrite`.
The m-card adapter stays read-only.

The `BlockWrite` implementation writes one 512-byte sector at a time.
`WritableDrive::write` can send up to 65,535 adjacent sectors in one
WRITE(10). It checks the whole range before issuing the command. A failed
or cancelled transfer may have changed part or all of it. Discard the mount
and reconnect on failure. Never replay the write automatically.

To finish a file, call `Volume::flush_file` to update the directory entry,
then `Volume::sync` for filesystem metadata. Retrieve the drive with
`Volume::into_device` and await `WritableDrive::flush` to send SYNCHRONIZE
CACHE(10). The [USB check](https://github.com/fm1-rust/fm1-rust/blob/fm1/v0.3.1/tools/usb-check/README.md#scratch-drive-test)
requires the stick to accept this command before making any edits. FAT32
updates span multiple sectors and power loss can damage the filesystem.

## USB browser

Build the app-only image from the workspace root with the
[pi32v2 toolchain](https://github.com/fm1-rust/fm1-rust/blob/fm1/v0.3.1/fm1/README.md#build-and-flash).

```sh
./fm1/scripts/build-example.sh usb-browser
```

Flash `target/firmware/usb-browser.fwsc`. The app opens ROOT as soon as it
mounts a drive. It accepts a FAT32 volume starting at sector zero or in the
first supported MBR partition, with 512-byte logical blocks. This build
does not support GPT, exFAT, or FAT16.

| Control | Action |
| --- | --- |
| SELECT encoder | Move through the directory, six entries per page |
| SEL | Open the highlighted folder or file |
| HOME | Close the file or return to the parent folder |
| PLAY | Drop the current mount and rescan |
| Hold PLAY at boot or for two seconds while running | Return to download mode |

Opening a file shows its size and first 32 bytes. To see a waveform, open
a rekordbox DAT or EXT file under `PIONEER/USBANLZ`. The browser recognizes
the PMAI header and streams records through [wavegraph-rbox](https://docs.rs/wavegraph-rbox/),
an example dependency. It does not load the playlist database or decode audio.

A PWAV overview covers the whole track. A PWV3 detail view and the PQTZ
beat strip cover the first 7.2 seconds. Amber marks beat one of a bar.
The overview and beat strip have different time scales. The display uses
only the records present in the selected file.

Long filenames are kept intact for opening. Labels longer than 22 characters
are shortened in the middle. The browser remembers the selected row in
up to 24 parent folders and holds a 1,024-byte UTF-8 path.

The browser checks for removal while waiting for input, even on a cached
file view. Removal discards the mount and all cursors. A read error shows
the failing operation briefly before the app attempts a fresh connection.
Tap PLAY to rescan after a fast swap.

## Read a file

The default `usb` feature uses the [BSP's USB host](https://github.com/fm1-rust/fm1-rust/blob/fm1/v0.3.1/fm1/README.md#usb-drive-host).
With `default-features = false`, any asynchronous `BlockDevice` can supply
the sectors without linking the BSP or Embassy.

After qualifying USB0 and starting the Embassy clock, borrow a fresh
port and create a bus state per attempt. Open logical unit zero once.
The resulting drive implements `BlockDevice` directly.

```rust
use fm1::usb_host::{Error as UsbError, StorageHost};
use fm1_fat32::{Error, Volume, usb};

async fn header(host: &mut StorageHost) -> Result<[u8; 4], Error<UsbError>> {
    let port = host.embassy_port();
    let bus = usb::BusState::new();
    let device = usb::enumerate(&port, &bus).await.map_err(Error::Device)?;
    let drive = device.open().await.map_err(Error::Device)?;
    let mut volume = Volume::mount(drive).await?;
    let mut file = volume.open_file("/FM1DEMO.DAT").await?;
    let mut bytes = [0; 4];
    if volume.read_file(&mut file, &mut bytes).await? != bytes.len() {
        return Err(Error::TruncatedFile);
    }
    Ok(bytes)
}
```

Use slash-separated paths. ASCII letters match case-insensitively. Keep a
`File` cursor per stream. Borrow the mount and one cursor temporarily with
`Reader::new(&mut volume, &mut file)` for asynchronous `embedded-io-async`
reads and seeks. Each `read` stops at the next sector boundary to give the
caller a chance to service another stream. Use `read_exact` for larger buffers.

The USB driver stages a sector before publishing it to the cache. Discard
the mount and all cursors on removal, failed I/O, or cancellation of a
pending USB read. Never wait for the USB host inside the audio interrupt.

Both apps use RTICX. The panel interrupt services Embassy timers and the
long PLAY gesture even during USB waits. The example linker script reserves
32 KiB for the CPU0 user stack and 24 KiB for the supervisor stack.

## microSD card

**Experimental and read-only.** This port still needs testing on an adapter.
Enabling `m-card` also changes LCD initialization, even if the application
never opens the card.

The `m-card` feature reads a card on the [m-card][m-card] adapter, which plugs in
between the LCD cable and the main board. It needs no external power and leaves
USB0 free. Use `--no-default-features --features m-card` for the card
alone. Share the display through an `embassy-sync` 0.9 mutex, start the
card, and mount it.

```rust
# #[cfg(feature = "m-card")]
# mod example {
use embassy_sync::{blocking_mutex::raw::NoopRawMutex, mutex::Mutex};
use embedded_hal_async::delay::DelayNs;
use fm1::display::Display;
use fm1_fat32::{Error, Volume, sd};

async fn header<D: DelayNs + Clone>(
    lcd: &Mutex<NoopRawMutex, Display>,
    delay: D,
) -> Result<[u8; 4], Error<sd::Error>> {
    let card = sd::open(lcd, delay).await.map_err(Error::Device)?;
    let mut volume = Volume::mount(card).await?;
    let mut file = volume.open_file("/FM1DEMO.DAT").await?;
    let mut bytes = [0; 4];
    if volume.read_file(&mut file, &mut bytes).await? != bytes.len() {
        return Err(Error::TruncatedFile);
    }
    // The card releases the display between reads.
    lcd.lock().await.flush().expect("LCD");
    Ok(bytes)
}
# }
```

Bind SPI1 to `fm1::display::on_spi1_interrupt` and pass a timer with
microsecond resolution, such as `fm1_rticx::time::DeadlineClock`. `sd::open`
tries the clocks from 20 MHz down and keeps the fastest one at which every test
read succeeds at once. How far that goes depends on the adapter and the card. A
bad response or CRC that persists after two retries lowers the clock for
good. A missing response or data block gets the same two retries, then
returns a timeout without changing the clock. `Card::clock` reports the
current clock.

Nothing detects a card being inserted or removed. After a card error or a
cancelled read, discard the mount and call `sd::open` again. The driver stages
one 512-byte sector and updates the cache only after bus release and a valid
CRC. A stalled SPI1 controller requires a board reset.

```sh
./fm1/scripts/build-example.sh sd-card
```

Flash `target/firmware/sd-card.fwsc`. It shows the card's size and clock
divider and the first entries of its root directory. It then reads sectors from
both ends of the card towards the middle, each one twice, and compares the two.
Tap PLAY to start the card again. Tap SAVE for a normal reboot through the
bootloader once the current transfers finish. Leave the card inserted and
power connected to compare repeated warm starts with a cold start. Check
that the listing returns and the sector count advances after each boot.

Hold PLAY at boot or for two seconds to return to download mode. A solid red
PLAY lamp means the shared SPI1 bus failed. The screen may be stale. The
reader stops, so only the download shortcut remains available.

In the [original hardware tests](https://github.com/fm1-rust/fm1-rust/pull/223)
on one FM-1 with an 8 GB SDHC card, the search chose 10 MHz and a hard
sector lowered it to 8.6 MHz. A 2 MB read from a file took 3.5 s, about
570 KB/s.

`sdmmc-async` starts the card. The blocks are read by `SdSpi::read_block` in the
BSP, which keeps the card selected until the data arrives. That card dropped the
start of a block when it was deselected while the driver waited for it.

[m-card]: https://github.com/jvitkauskas/m-card

## USB66 stress test

Run `./fm1/scripts/build-example.sh usb66-stress` from the repository root
for the read-only [whole-command IRQ bench](../docs/usb-dma/usb66.md).
The experiment compares the same 4 KiB read with and without interrupt
service of the command and status wrappers. Use only a qualified board
and expendable media. The separate `usb-command` feature exposes
`Drive::read_eight_irq` without the bench hooks.

With `usb-queue`, use `Drive::read_queued_irq` for two eight-sector reads
with one permanent cache page. The first result is delivered by the
callback. Use `Drive::take_queued` to claim the successor once by exact
LBA. Keep polling after withdrawing interest. Discard the attachment
on a transport error or an abandoned operation.
Run `./fm1/scripts/build-example.sh usb-queue-stress` for the read-only
[queue and cancellation test](../docs/usb-dma/usb66q.md).

## USB diagnostic

```sh
./fm1/scripts/build-example.sh usb-diagnostic
```

Flash `target/firmware/usb-diagnostic.fwsc`. No test file is needed. After
attachment the test reads whole 4 KiB groups from alternating ends of
the drive towards the middle. It skips a final partial group and repeats.
Each group compares eight 512-byte reads with one 4 KiB read, alternating
which goes first. A match establishes repeatability for that group. The
drive may cache data, and neither copy is an independent reference.

| Control | Action |
| --- | --- |
| SEL | Pause after the current group or resume |
| HOME | Enter the browser. At ROOT, return to the previous run or pause state |
| PLAY | Reconnect with fresh counters |
| Hold PLAY for two seconds | Return to download mode |

The dashboard reports cumulative KiB/s and the longest successful request
in microseconds. TIMER4 measures the entire read including retries. Display
updates, comparisons, and pauses are outside these intervals. The FAT32 row
counts reads that reached the drive while mounting or browsing.

- `VERIFIED` counts matching groups.
- `RETRY` counts packet reissues.
- `BOT` counts bulk-only recovery resets. Embassy USB 0.7.0 skips the
  bulk-only reset on open. During recovery it waits six seconds after
  each successful reset request before clearing the endpoint halts.
  A bad status tag can cause two such waits, one on detection and
  another before the read retry.
- `LATE` counts pending bulk IN packets that completed during observation.

Both apps use `with_bulk_in_probe()`. If USB0 still shows `BULK IN  CSR 0x20`
at 500 ms, the driver observes the same request for up to 1,500 ms more.
It never resends the request or reads its DMA buffer while waiting. The
usual byte count and status checks still apply.

A diagnostic failure detaches the controller and keeps the report on
screen until PLAY. Photograph the screen before restarting. A register
timeout identifies a local SIE access. A packet timeout shows the direction
and last endpoint status byte. For a failed read the report includes the
operation, phase, starting sector, sector count, bytes received, and time.
CBW is the command, DATA is its payload, and CSW is its status reply.
A mismatch identifies the sector and zero-based byte within it.

The gap before the read includes any idle time, measured in 10 ms ticks.
If a bulk IN packet remains pending, `USB FRAMES` replaces the gap line.
It shows the local frame counter advance during the extra observation.
Expect about one frame per millisecond. Zero indicates no observed advance.
A question mark means the samples were inconclusive. A running counter
alone cannot establish whether the stick received a token or sent a NAK.

## Check on a computer

```sh
cargo test --locked -p fm1-fat32 --no-default-features
cargo test --locked -p fm1-fat32 --no-default-features --features m-card
cargo test --locked -p fm1-fat32 --all-features
cargo test --locked -p fm1 --features usb-host --lib -- usb_host
cargo test --locked -p fm1 --features m-card --lib -- sd_card
```

Host tests cover sector images, cursor cancellation, and controller
behavior. Check power, DMA, timing, and disconnects on the board.

## License

Licensed under the [MIT License][mit].

### Contribution

Unless you explicitly state otherwise, you license contributions you
intentionally submit to this crate under the [MIT License][mit].

[mit]: https://github.com/fm1-rust/fm1-rust/blob/main/fm1-fat32/LICENSE
[chat-image]: https://img.shields.io/badge/discord-join_chat-blue.svg
[chat-link]: https://discord.gg/2yUMXqcHpk

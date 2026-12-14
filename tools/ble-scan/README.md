# FM-1 TrouBLE scan monitor

Exercise the WL82 through the in-process [HCI controller](../../fm1-bluetooth/src/hci.rs)
and the published [TrouBLE host](https://docs.rs/trouble-host/0.8.0/).
This is a scanner. For pairing, encryption, and MIDI traffic, use the
[Hercules monitor](../ble-hercules/README.md).

## Build

Set `RUSTC` to the patched pi32v2 compiler and `PI32V2_BIN` to its LLVM
bin directory. From the repository root run `./tools/ble-scan/build.sh`.
The app-only image is `tools/ble-scan/target/firmware/ble-scan.fwsc`.
For the report parser tests, use a regular host toolchain and run
`cargo test --locked --manifest-path tools/ble-scan/Cargo.toml`.

## On the FM-1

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

## Implementation

The host uses a fresh random static address from the BSP. Legacy active
scanning uses a 37.5 ms window every 40 ms. There is no accept list or
duplicate filtering. The foreground loop polls the host runner and the
scan session on CPU0. It tracks up to eight MIDI source addresses per
round to associate a service list with a later scan response.

The [application runtime](src/runtime.rs) extends the BSP's wrapping
100 Hz TIMER5 count for Embassy time. Its single alarm wakes the shared
foreground task. The critical-section implementation uses the BSP's
interrupt save and restore routines for TrouBLE's packet pool. This is
valid only because CPU0 is the sole core running this app. The scanner
leaves CPU1, USB, and audio idle. It needs neither a heap nor a separate
executor.

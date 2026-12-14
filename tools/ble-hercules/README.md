# FM-1 BLE MIDI monitor

This standalone app connects to a Hercules DJControl Mix Ultra as a BLE
MIDI central. It displays incoming MIDI and retries after a lost link.
It does not play audio, access USB storage, or drive controller LEDs.

## Build

Set `RUSTC` to the patched pi32v2 compiler and `PI32V2_BIN` to the
directory containing its LLVM tools. From the repository root, run
`./tools/ble-hercules/build.sh`. The app-only image is
`tools/ble-hercules/target/firmware/ble-hercules.fwsc`.

The firmware build selects the single-block software backend for `aes`
with `cpubits="16"`. This controls how many blocks the software backend
processes together. On pi32v2 it avoids a second implementation for
parallel blocks and reduces peak interrupt stack use. The build script
applies this setting only to `aes` in the monitor's firmware profile.
Recheck stack use and timing when changing the backend or toolchain.

For host tests, use a regular Rust toolchain and run
`cargo test --locked --manifest-path tools/ble-hercules/Cargo.toml`.

## On the FM-1

1. Keep a copy of the app you want to restore. Install the image with
   M-Flasher. It replaces the current app.
2. Disconnect the controller from USB and other Bluetooth hosts. Start
   the FM-1, wait for `SCANNING`, then turn on the controller.
3. Wait for `READY`. Move a fader and press a pad. Check that `RX`
   increases, the `MIDI` bytes change, and `OVF` stays zero.
4. Power the controller off and back on. Check that the monitor returns
   to `READY` and receives new events. If pairing fails, tap PLAY on the
   FM-1 to retry. Hold PLAY for two seconds to return to M-Flasher.

The monitor filters advertisements by name. A name does not authenticate
the peer. The default build accepts open links and supports LE Legacy
Pairing on request. It keeps one bond in RAM until reset.

At `READY`, the first line shows whether the current link is `OPEN` or
`ENCRYPTED`. The second line reports mutual LE Encryption support from
the normal Bluetooth feature exchange.

* `ENC SUPPORT: YES` means both devices reported support. The link can
  still be open, and successful pairing is a separate test.
* `ENC SUPPORT: NO` means the feature exchange returned a clear bit 0.
* `ENC SUPPORT: UNKNOWN` means no valid feature mask is available for
  this connection, or the monitor was built without `pairing`.

A passkey prompt takes priority over the support line.

## Test proactive pairing

To test central-initiated pairing, build the same app with
`./tools/ble-hercules/build.sh --features proactive-pairing`.

With `proactive-pairing`, the FM-1 waits up to two seconds for the feature
exchange. On `YES`, it uses a matching bond or initiates LE Legacy Pairing
before MIDI discovery. It waits for encryption and key distribution to
finish. A peer security request can start the same exchange earlier.
On `NO` or after the feature wait expires, the monitor allows open MIDI.
This option tests interoperability and does not enforce encryption.

Look for `READY  /  ENCRYPTED` and check that moving a fader increments
`RX`. Power-cycle only the controller to test reconnection with the
FM-1's in-memory bond. The controller may retain pairing information
after the FM-1 resets.

If pairing fails, the monitor pauses until a tap on PLAY. Record the
full second line before retrying. `PAIR LINK LOST` includes the link
termination reason. `PAIRING FAILED` includes the peer or stack error
code. `PAIR TIMEOUT 0xFF` is the local 30-second pairing timeout.

## Integration

The monitor compiles the private `fm1-bluetooth` sources by path until
the BSP has a public Bluetooth API. The controller filter lives in
`src/main.rs`. The device adapter supplies the Rust platform hooks and
bridges the existing BSP and assembly entry points. The interrupt stubs
in `src/entry.S` are adapted from [Henri David's WL82 code][irq] under
MPL-2.0. See the [stack README][stack] for source and license details.

[irq]: https://github.com/hugelton/felucca-bsp/blob/135fe4ba3ae1c7988a0c95e41eda4cf22d556844/chip/fm1_ble.h
[stack]: ../../fm1-bluetooth/README.md

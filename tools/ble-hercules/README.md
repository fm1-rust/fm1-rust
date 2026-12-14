# FM-1 BLE MIDI monitor

This standalone app connects to a Hercules DJControl Mix Ultra as a BLE
MIDI central. It displays incoming MIDI and retries after a lost link.
It does not play audio, access USB storage, or drive controller LEDs.

## Build

Set `RUSTC` to the patched pi32v2 compiler and `PI32V2_BIN` to the
directory containing its LLVM tools. From the repository root, run
`./tools/ble-hercules/build.sh`. The app-only image is
`tools/ble-hercules/target/firmware/ble-hercules.fwsc`.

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

## Integration

The monitor compiles the private `fm1-bluetooth` sources by path until
the BSP has a public Bluetooth API. The controller filter lives in
`src/main.rs`. The device adapter supplies the Rust platform hooks and
bridges the existing BSP and assembly entry points. The interrupt stubs
in `src/entry.S` are adapted from [Henri David's WL82 code][irq] under
MPL-2.0. See the [stack README][stack] for source and license details.

[irq]: https://github.com/hugelton/felucca-bsp/blob/135fe4ba3ae1c7988a0c95e41eda4cf22d556844/chip/fm1_ble.h
[stack]: ../../fm1-bluetooth/README.md

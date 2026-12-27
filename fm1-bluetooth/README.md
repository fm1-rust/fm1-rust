# FM-1 Bluetooth

[![crates.io][crate-badge]][crate]
[![docs.rs][docs-badge]][docs]
[![Build status][ci-badge]][ci]
[![Project Chat][chat-image]][chat-link]

A Bluetooth Low Energy stack written entirely in safe, `no_std` Rust, with
a Rust implementation of the WL82 radio driver provided by the [FM-1 BSP][bsp].

`fm1-bluetooth` supports both BLE MIDI central and peripheral roles. Each
`Stack` owns the protocol state for one link. The crate enforces
`#![forbid(unsafe_code)]`.

## On the FM-1

For an FM-1 application, add both crates to `Cargo.toml`. The default
`fm1` feature of `fm1-bluetooth` enables the BSP's `bluetooth` driver.

```toml
[dependencies]
fm1 = "0.3.4"
fm1-bluetooth = "0.3.1"
```

Use the built-in host to connect to a MIDI controller as a central or
advertise the FM-1 as a peripheral. To use TrouBLE instead, see
[Using another host over HCI](#using-another-host-over-hci).

The `BluetoothExt` trait adds both startup methods to the BSP's
`BluetoothPort`. When upgrading from `fm1` 0.3.3, replace
`board.bluetooth` with `board.radio.bluetooth()`. Selecting Bluetooth
consumes the radio port. Choose a role and pairing policy on CPU0
before launching CPU1. For example, start a central with proactive pairing.

```rust
use fm1_bluetooth::{BluetoothExt, Pairing};

let port = board.radio.bluetooth();
let mut central = port
    .start_midi_central(Pairing::Proactive)
    .expect("WL82 startup failed");
```

Drain `central.try_scan()` in the foreground and select a report.
Call `central.connect(report.peer)` outside the audio callback because
stopping a scan can take up to 40 ms. A `true` result starts the
connection attempt. Wait for `central.link()` to reach `Link::Ready`
before sending MIDI through `central.midi()`. If the call returns
`false`, check for `Link::StopFailed` or an existing connection attempt.

To advertise as a peripheral, call
`port.start_midi(Pairing::OnRequest)` at startup and use
`try_send()` and `try_receive()` directly on the returned `BleMidi`.
Both roles consume the port. If startup fails or you drop the endpoint,
reset the board before starting the radio again.

Handle `Link::StopFailed` separately from an ordinary disconnect. The
WL82 stayed busy while stopping the previous link. The endpoint discards
queued MIDI and stays unavailable until you reset the board.

`Pairing::Disabled` allows only open links. `Pairing::OnRequest` allows
LE Legacy Pairing on request or when discovery requires it.
`Pairing::Proactive` also lets a central request encryption before
discovery when both peers support it. All three policies allow open
links. Check `encrypted()` on the MIDI endpoint for the current state.
An encrypted reconnect can use a new key. See
[Reconnecting with a saved key](#reconnecting-with-a-saved-key).

## Using the MIDI codec with another host

For an application that already has a BLE host, use the codec without
pulling in the FM-1 BSP.

```toml
[dependencies]
fm1-bluetooth = { version = "0.3.1", default-features = false }
```

`fm1_bluetooth::midi` reads and writes the I/O characteristic value,
without ATT headers. Use
`MIDI_SERVICE` and `MIDI_IO` for discovery. Both UUIDs use wire order.

Keep one `Encoder` and one `Decoder` per link. For each write or
notification, call `Encoder::begin` with a buffer sized to the ATT MTU
minus three bytes for the opcode and handle. Append cable-zero USB-MIDI
events with `Packet::add`. If an event returns `Encode::Deferred`, send
the current value from `Packet::as_bytes` and retry that event in a fresh
packet. Six bytes suffice to encode any one supported event.

Pass incoming values to `Decoder::decode`. Its callback receives each
event with its sender timestamp and the packet's final timestamp, both
in milliseconds modulo 8192. Running status ends at a packet boundary.
Only System Exclusive messages may span packets. The [module example]
shows a two-note packet that crosses the timestamp wrap.

## Using another host over HCI

The optional `hci` feature exposes an experimental
[`bt-hci` 0.10](https://docs.rs/bt-hci/0.10.1/bt_hci/controller/trait.Controller.html)
controller for legacy LE scanning, advertising, and one connection in
either role. It runs in process. Choose one owner for the radio at
startup. Connections are open by default.

With the default `fm1` feature, pass the selected Bluetooth port to
`hci::Controller::start(port)` on CPU0.
With [TrouBLE 0.8](https://docs.rs/trouble-host/0.8.0/trouble_host/),
pass the controller's `address()` to `Address::random` before moving
the controller into `trouble_host::new`. Call `set_random_address` on
the builder. Keep the host runner alive across connections. The executor
must accept wakeups from radio interrupts.

If the radio fails to stop, a pending HCI read wakes with
`hci::Error::StopFailed`. Radio commands, including HCI Reset, report
Hardware Failure. Reset the FM-1 before starting another connection.

For RTICX, call `hci::Controller::prepare(port)` during CPU0
initialization, before starting audio or CPU1. This completes RF calibration
before the first audio deadline. Move the resulting `PreparedController`
into a CPU0 task and consume it with `into_controller()` there. The host
and its borrows stay local to that task. The [RTICX monitor][rticx]
runs the encrypted MIDI client alongside panel scanning, audio output,
and SPI1 display transfers.

### Scanning and connecting as a central

Use a 37.5 ms window every 40 ms. The WL82 needs a 2.5 ms gap and
supports windows up to 37.5 ms with the current stop timeout. TrouBLE's
default continuous scan therefore needs explicit timing overrides.
Leave duplicate filtering disabled and the filter accept list empty.
Use active scanning to retrieve names sent in scan responses.

The queue holds 16 reports and drops new arrivals when full. RSSI is
reported as unavailable until the WL82 readings can be calibrated.

Stop the scan before calling `central.connect`. Pass one address in
TrouBLE's `ConnectConfig` filter list. With a single peer, TrouBLE sends
a direct LE Create Connection command without programming a controller
filter list. Supply the same scan timing as above and zero latency.
The controller chooses the shortest requested connection interval.
The [connection monitor][connect] uses 11.25 ms
and a two-second supervision timeout. It waits for the first successful
radio exchange before reporting connection success on an open link.

### Advertising as a peripheral

Use connectable, undirected legacy advertising on all three primary
channels with a random static address and no filtering. The controller
selects the shortest requested interval between 20 ms and 10.24 s.
Advertising data and scan response data can each occupy up to 31 bytes.
Stop scanning before advertising. After a disconnect, advertise again
to accept a new connection.

### Requiring encryption as a central

Enable `hci-pairing` and call `require_encryption()` on the idle controller
before passing it to the host. For the TrouBLE MIDI client, enable both
`trouble` and `hci-pairing` on `fm1-bluetooth`. Leave TrouBLE's own security
manager disabled. The controller rejects advertising while this policy
is active. Use the built-in host for peripheral pairing.

During setup the adapter handles the Security Manager Protocol (SMP)
on L2CAP channel 6.
It shares the built-in central's LE Legacy Pairing implementation and
uses WL82 AES with RustCrypto CCM. It reports a successful LE Connection
Complete only after encryption starts in both directions and key
distribution finishes. The host can then use ACL normally. Pairing
failure or timeout ends the connection without an open fallback.

Some peers start negotiating the ATT maximum transmission unit (MTU)
before pairing. The [monitor][central] opts into
`require_encryption_with_att_mtu(247)` so the controller can answer that
one request locally. The host then performs its own exchange over the
encrypted link. Both must advertise the same receive limit (Bluetooth
Core, Vol 3, Part F, section 3.4.2.2). The monitor's 251-byte packet pool
leaves 247 bytes after the four-byte L2CAP header.

Both policies reject connection parameter changes during setup using
the peer's signalling identifier. An MTU request received under the
session key during key distribution is held for delivery immediately
after Connection Complete. The controller never passes plaintext ATT
to the host or exposes attribute values before encryption.

This mode requires a 16-byte key and uses Just Works. It provides no
peer authentication or protection against an active intermediary. It
does not implement passkeys or LE Secure Connections. The controller
can retain one peer encryption key in RAM for reconnects with the same
addresses. HCI Reset clears that key and keeps the encryption requirement.
See [Reconnecting with a saved key](#reconnecting-with-a-saved-key) for
when the controller can replace it automatically.

### ACL flow control

The host owns L2CAP framing. Each of the four transmit credits covers
one HCI ACL packet of up to 251 octets, including any L2CAP header.
The controller returns a credit when the peer acknowledges the
final link fragment. On disconnection the host can reclaim all outstanding
credits. The receiver holds four fragments. If the runner falls behind
and a fifth arrives, the controller disconnects to prevent reassembly
across a gap. Controller-to-host flow control is unsupported.

Without the BSP, create a `hci::SimulatedRadio`, claim it with
`hci::Controller::simulated`, and supply the radio callbacks yourself.
The [host tests][host-tests] drive the published TrouBLE
runner through discovery, cancellation, ATT MTU exchange, and reconnect.
The [monitor][scan] exercises the same controller
on the board. Build it with `--features connect` for the ATT test.

## Receiving MIDI with TrouBLE

The optional `trouble` feature enables `hci` and a
[BLE-MIDI client][client] for TrouBLE 0.8. It also works
with `default-features = false`. The application selects the peer.

After connecting, create a `GattClient` and poll its `task()` alongside
`midi::trouble::subscribe(&client)`. The client looks up the MIDI service
by UUID. If the peer rejects that procedure as unsupported, discovery
enumerates primary services, so size the service cache accordingly.
Subscription returns after the server acknowledges the notification
configuration write.

Keep polling the GATT task and host runner while calling
`notifications.next(|event| ...).await` in a loop. Each call consumes
one notification and delivers zero or more timestamped `Received` events.
The return value indicates whether the BLE-MIDI header was valid. On
disconnect, drop the listener and client and rediscover on the next link.

The [MIDI input monitor][input] shows how to
handle a silent controller, a lost link, and ATT errors on open or
encrypted connections. Use the built-in MIDI host to send as a central.

## Playing a MIDI instrument over TrouBLE

Enable `trouble-peripheral` to expose the [MIDI GATT server][server].
It works with `default-features = false` and accepts one unencrypted link.
Advertise `midi::peripheral::ADV_DATA` and put the local name in the scan
response. Create a fresh table for each connection with
`midi::peripheral::server` and attach it with `with_attribute_server`.

Poll the GATT connection alongside the host runner. Decode MIDI I/O
writes with `midi::Decoder` and use `accept_unprocessed` to acknowledge
them without storing the last packet as a readable value. Let TrouBLE
handle discovery and subscription writes. When `io.should_notify(&conn)`
is true, send encoded packets with `io.notify_raw`. Limit each value to
the negotiated ATT MTU minus three bytes.

The [wireless keyboard][keyboard] shows both
directions. Each new client must enable notifications before receiving
keystrokes.

## Protocol stack

Set `default-features = false` on the `fm1-bluetooth` dependency to use the
protocols without the BSP. Create the link state with `Stack::new()`.
Call `stack.bind(&mut radio)` with a `Radio` implementation to obtain a
`Session` that borrows both the stack and the radio. Start the first
session with `session.start(&address, Role::Central)` to scan or
`Role::Peripheral` to advertise. Bind the same radio again to deliver
later packets and connection events. The stack retains its state between
sessions.

For a central, use `stack.report(&mut scratch)` to take a received PDU
and its raw signal strength. Pass the selected `Peer` to
`session.connect(peer)`. Implement `Radio::pairing` to choose the
pairing policy. The default is `Pairing::Disabled`. Read
`stack.encryption()` for an `Encryption` snapshot and `stack.failure()`
for an optional `(CentralFailure, reason)` pair. The failure discriminants
retain their diagnostic numbers.

Radio implementations receive a `Scan` configuration, complete advertising
and scan response slices, and one `LinkEvent` per link update. Deliver
`Received` values to the application and provide outgoing `EventPacket`
values with their local timestamps. For both `Session::transmit` and the
BSP's `Handler::transmit`, `Some(packet)` contains just the bytes to send,
including the header. `None` leaves the transmit slot empty. Retain each
packet for retransmission until the peer acknowledges it.

Internally, the controller manages scanning, initiating, link control,
and packet encryption. It passes plaintext fragments to the built-in
MIDI host during the radio callback. The host reassembles L2CAP frames,
runs ATT, GATT, and pairing, and decides whether to resume scanning or
advertising after a disconnect. This interface is private. The HCI
adapter translates the same link events for a separate host.

### Reconnecting with a saved key

Both central implementations try to reuse a saved key for the same
peer. If the peer reports a missing key during that attempt, the HCI
pairing adapter discards the key and starts Just Works pairing. The
built-in central can also start pairing on the same link after a
rejected resume. If the link closes during resume with a missing key
or a message integrity check (MIC) failure, the built-in central clears
the saved key on the next `connect` call.

Pairing can replace the key without asking the user. An encrypted
connection alone cannot establish that the device at a familiar address
is the one you paired with earlier. A local AES fault preserves the key.

The peripheral cannot refresh a key on an encrypted link. It replies
to `LL_PAUSE_ENC_REQ` with `LL_UNKNOWN_RSP`. Disconnect and establish
a new link before changing keys.

### WL82 AES

The built-in host and HCI controller use the CPU0 radio's AES engine for
LE Legacy Pairing, identity and session key derivation, and packet
protection. RustCrypto [`ccm`](https://crates.io/crates/ccm) handles CCM.
Each link stores a 16-byte session key and independent transmit and receive
counters. The radio prepares the key once per packet. Dropping the handle
does not erase the hardware key.

The first accelerator failure closes the link locally and disables AES
until reset. Neither direction advances the packet counter on failure.
The controller discards partial output and preserves the saved bond.
A bad MIC still follows the authentication failure path.
`BleMidi::aes_status` reports completed hardware operations (including
key derivations) and the first engine error.

With HCI pairing, `Controller::with_setup_report` distinguishes an AES
failure (`SetupError::Hardware`) from a deliberate local disconnect.
Both use HCI reason `0x16`. Check the error even after successful setup,
when the report's connection status remains zero.

Custom radios that support encryption must implement `Radio::with_aes`.
The default returns `None`. The software `aes` crate is a host unit-test
dependency only. Outside unit tests, `hci::SimulatedRadio` supports open
links only.

## Testing

Run the host tests with and without the BSP integration.

```sh
cargo test -p fm1-bluetooth --all-features --locked
cargo test -p fm1-bluetooth --no-default-features --locked
cargo test -p fm1-bluetooth --no-default-features --features hci --locked
cargo test -p fm1-bluetooth --no-default-features --features hci-pairing,trouble --locked
cargo test -p fm1-bluetooth --no-default-features --features trouble-peripheral --locked
```

Tests live beside the code they exercise in `src/stack/`, `src/midi/`,
and `src/hci/`. Each peer in
`simulation.rs` has its own simulated radio, clock, and queues. One test
pairs a central and a peripheral, subscribes to MIDI notifications, and
exchanges encrypted MIDI in both directions. It then corrupts a message
integrity check (MIC) and verifies that the central closes the link
without delivering the damaged message.

The [TrouBLE peripheral test][peripheral-test] drives
a simulated central through two connections. It checks the advertised
UUID, discovery, writes with and without a response, notifications, and
fresh subscription state on reconnect.

The [encrypted TrouBLE regression test][pairing-test]
starts with the peer's early MTU and connection parameter requests. It
checks the response bytes before allowing pairing to proceed. TrouBLE
must wait for the encrypted ATT response even after the radio acknowledges
its request. With the `trouble` feature enabled, the test also discovers
the MIDI service, subscribes, and receives a note. It repeats on a resumed
bond with a different signalling identifier and the requests reversed.

The host tests also exercise discovery and subscription with the ATT
codec from [TrouBLE](https://crates.io/crates/trouble-host). The MIDI
tests send packets in both directions between this stack and
[`zmidi-ble`](https://crates.io/crates/zmidi-ble). They compare messages
and sender timestamps because running status and packet boundaries can
differ. Only the tests depend on `zmidi-ble`. The optional `trouble` and
`trouble-peripheral` features also use TrouBLE on the device. Applications
using the HCI controller directly can select their own host.

The tests cover selected cases from the [upstream suite][tests], including
packet primitives, cryptography, and MIDI encoding. Use the
[Hercules monitor][monitor] to check pairing, reconnection, and MIDI
traffic on hardware. The simulation does not model WL82 radio timing.

## Source history

The immediate source for the BLE stack was [`fm1-base/bt/ble` at `a62027d`][ble].
The translation uses C2Rust 0.22.1 and includes no proprietary JieLi Bluetooth
library.

Henri David (hdavid) wrote the stack for **Optimist**. At Charles Vestal's
request, David [offered the Bluetooth sources and radio headers][offer]
under either GPL-3.0-only or MPL-2.0. Vestal imported those files from
Optimist `3274ce5` into [`fm1-base`][ble] (protocols) and
[`felucca-bsp`][notice] (radio support) under MPL-2.0.

## License

The crate's SPDX expression is `MPL-2.0 AND Apache-2.0`. See the
[`fm1-base` credits][credits] and [`felucca-bsp` notices][notice].

[MPL-2.0][mpl] covers the BLE stack, copyright (C) 2026 Henri David.
The dual-license offer applies to the specified files. Optimist as a
whole remains GPL-3.0-only. The WL82 driver, startup table, and calibration
code now live in `fm1`. See the [BSP's Bluetooth sources][radio] for
their attribution and license terms.

[crate-badge]: https://img.shields.io/crates/v/fm1-bluetooth?logo=rust
[crate]: https://crates.io/crates/fm1-bluetooth
[docs-badge]: https://docs.rs/fm1-bluetooth/badge.svg
[docs]: https://docs.rs/fm1-bluetooth/
[ci-badge]: https://github.com/fm1-rust/fm1-rust/actions/workflows/fm1-bluetooth.yml/badge.svg?branch=main&event=push
[ci]: https://github.com/fm1-rust/fm1-rust/actions/workflows/fm1-bluetooth.yml
[chat-image]: https://img.shields.io/badge/discord-join_chat-blue.svg
[chat-link]: https://discord.gg/2yUMXqcHpk
[bsp]: https://github.com/fm1-rust/fm1-rust/blob/fm1/v0.3.4/fm1/README.md#bluetooth-le-radio
[radio]: https://github.com/fm1-rust/fm1-rust/blob/fm1/v0.3.4/fm1/README.md#bluetooth-sources
[module example]: https://docs.rs/fm1-bluetooth/0.3.1/fm1_bluetooth/midi/
[client]: https://docs.rs/fm1-bluetooth/0.3.1/fm1_bluetooth/midi/trouble/
[server]: https://docs.rs/fm1-bluetooth/0.3.1/fm1_bluetooth/midi/peripheral/
[host-tests]: https://docs.rs/crate/fm1-bluetooth/0.3.1/source/src/hci/tests/trouble.rs
[peripheral-test]: https://docs.rs/crate/fm1-bluetooth/0.3.1/source/src/hci/tests/trouble/peripheral.rs
[pairing-test]: https://docs.rs/crate/fm1-bluetooth/0.3.1/source/src/hci/tests/trouble/pairing.rs
[monitor]: https://github.com/fm1-rust/fm1-rust/blob/fm1/v0.3.4/tools/ble-hercules/README.md
[scan]: https://github.com/fm1-rust/fm1-rust/blob/fm1/v0.3.4/tools/ble-scan/README.md
[rticx]: https://github.com/fm1-rust/fm1-rust/blob/fm1/v0.3.4/tools/ble-scan/README.md#rticx-audio-and-bluetooth
[connect]: https://github.com/fm1-rust/fm1-rust/blob/fm1/v0.3.4/tools/ble-scan/src/connect.rs
[central]: https://github.com/fm1-rust/fm1-rust/blob/fm1/v0.3.4/tools/ble-scan/src/central.rs
[input]: https://github.com/fm1-rust/fm1-rust/blob/fm1/v0.3.4/tools/ble-scan/src/midi.rs
[keyboard]: https://github.com/fm1-rust/fm1-rust/blob/fm1/v0.3.4/tools/ble-scan/src/peripheral.rs
[ble]: https://github.com/charlesvestal/fm1-base/tree/a62027dd80f663e1bec8e22662c8343872d76cb8/bt/ble
[tests]: https://github.com/charlesvestal/fm1-base/tree/a62027dd80f663e1bec8e22662c8343872d76cb8/tests/bt
[offer]: https://github.com/w0ts/optimist/commit/3274ce561fcf95c77fecdb1cbb6b838d1fbe7ee3
[credits]: https://github.com/charlesvestal/fm1-base/blob/a62027dd80f663e1bec8e22662c8343872d76cb8/LICENSING.md#L37-L39
[notice]: https://github.com/hugelton/felucca-bsp/blob/135fe4ba3ae1c7988a0c95e41eda4cf22d556844/NOTICE#L72-L84
[mpl]: https://www.mozilla.org/MPL/2.0/

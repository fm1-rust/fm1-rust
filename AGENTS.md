# Hardware ownership and reliability

Music hardware has to keep playing through a whole set. For each safe
operation, identify who owns the resource, what state the board must be
in, and when reuse is safe. Show where the BSP enforces each condition.

- Claim each peripheral once. Move its non-`Copy` handle into its owner.
  Consume it to change modes or split resources. Selecting Bluetooth
  consumes `board.radio`. A second selection or a second start with
  the same port must fail to compile.
- Keep CPU-local resources on their owning core. Serialize updates to
  shared registers across tasks and interrupts, even for distinct pins.
  Restore the prior interrupt state across nested calls. End conflicting
  borrows before a callback can reenter the driver.
- When a driver relies on the synchronization policy chosen at construction,
  make the handle invariant in that policy type. Safe coercions must preserve
  the policy through restart and drop. Add a compile-fail test that attempts
  to substitute a different policy, as in [UART1](wl82-hal/src/uart.rs)
  and [GPIO](wl82-hal/src/gpio.rs).
- Masking CPU0 interrupts leaves CPU1 and DMA running. Keep RTICX's global
  critical section on CPU0. Require a synchronized handoff before reusing
  a shared buffer. [Holding CPU1](fm1/src/cpu1.rs) does not return
  ownership. Keep persistent worker storage reserved even after shutdown
  or failed startup.
- Bound the full DMA footprint before arming a transfer. Include trailers
  and packets software will reject. A length check after reception is too
  late, as the [USB probes](docs/usb-dma/README.md) showed. If the bound
  is unknown, leave DMA disabled. Keep buffers valid and prevent
  conflicting access until hardware stops using them, even if a caller
  cancels or forgets a transfer. Test failed stops and late writes.
- An interrupt can wake a waiter. It cannot prove a DMA buffer is safe
  to reuse. Before returning a region to the CPU, identify the device
  status or ownership transition that proves hardware has finished with
  that region for this transfer. Rule out stale completions, check errors,
  and perform the required acknowledgement and memory ordering. The
  [SPI1 handler](fm1/src/display/asynchronous.rs) leaves DONE latched
  for the [display driver](fm1/src/display.rs) to check and acknowledge.
  A timeout, cancellation, interrupt mask, or memory fence alone cannot
  return ownership. If a stop fails, keep the region reserved until
  recovery or reset proves the device has stopped. Test late completion
  after timeout.
- When changing unsafe Rust or its safe wrappers, consult
  [Google's unsafe Rust review skill](https://github.com/google/rust-skills/blob/main/unsafe_rust_review/SKILL.md).
  Pay special attention to aliasing when creating references from raw
  pointers, thread safety when implementing `Send` or `Sync`, and buffer
  lifetimes across DMA transfers and FFI calls.
- Keep `unsafe` at the hardware boundary. Document caller obligations in
  `# Safety` and justify each operation locally. For fixed addresses,
  check alignment, width, and permissions. Avoid pointer operations that
  require an allocation when addressing hardware outside Rust allocations.
  See [`vector_slot`](fm1/src/bluetooth/registers.rs). Volatile
  access provides no mutual exclusion.
- For nonzero linker symbols that only name a boundary or encode a count
  or offset, use `[u8; 0]` and take the raw address. An immutable `u8`
  [requires an initialized, immutable byte](https://doc.rust-lang.org/reference/items/external-blocks.html#r-items.extern.static.read-only).
  The first byte past a CPU1 stack can belong to the writable fault record.
  If zero is valid, store the value in a real word as in
  [`fm1_cpu1_stack_record`](fm1/runtime/cpu1_entry.S).
- Check the linked image for overlap between stacks and statics. Budget
  user and supervisor stacks on each core for assembly, compiler helpers,
  and interrupt nesting. A measured high-water mark cannot bound every
  path. A [stack exception](docs/cpu1-stack-qualification.md) can arrive
  after a write below the stack floor.

For RTICX changes, bind locks to direct fields and check actual types
and `Send` bounds after `cfg` selection. Use compile-fail tests for
shadowing, missing fields, and illegal handoffs. Keep wake callbacks
limited to requesting dispatch. Exercise early and stale wakes under
Miri and check that each initialized future is dropped exactly once
before its slot is reused.

## Memory-mapped registers

Never use `vcell` for MMIO or form Rust references or slices to device
memory, even temporarily. This includes a `Deref` that returns a register
block at the device address. `UnsafeCell` permits interior mutation, but
the compiler may still introduce reads. An extra read can consume a FIFO
entry or clear an interrupt. See
[Unsafe Code Guidelines #411](https://github.com/rust-lang/unsafe-code-guidelines/issues/411).

Keep `raw_access` enabled in the [PAC generator](tools/wl82-pac-gen/src/main.rs).
Borrow address descriptors in ordinary Rust memory from the peripheral
handle. Compute device addresses with raw pointers and `wrapping_add`.
Use `read_volatile` and `write_volatile` for Rust register accesses.
Check alignment and bus width at the final address of every array
element and derived peripheral. Verify that the device permits the
operation in every state reachable through the safe API.

Review generated accessors as well as their callers. Check for implicit
reads in formatting and read-modify-write operations. Check both
`modify` and `from_modify`, including callbacks that exchange writers
between peripherals. Keep operations that can arm or redirect DMA unsafe
unless the API enforces buffer ownership and bounds. Test offsets with
aligned RAM fixtures and use compile-fail tests for invalid access modes
and escaping borrows.

Describe verified register layouts and access modes in the WL82 SVD.
Cite the source and distinguish observed behavior from inferred meanings.
Leave unknown reset values and fields unspecified. Regenerate the PAC
from the SVD and keep board wiring, sequencing, and synchronization in
the BSP.

## Verifying stateful drivers

When adding a driver or changing how it carries state across interrupts,
polls, or callbacks, add or extend host replays and focused Kani proofs
for the affected transitions. State who owns each resource, what makes
each transition legal, and what must happen if no more input arrives.

Check each effect at the event where it belongs. A host replay during
[#304](https://github.com/fm1-rust/fm1-rust/pull/304) exposed a BLE
retry credited one event late despite correct delivery and final
counters. The first observation of a valid descriptor must count for
supervision even if delivery waits. Seeing the same descriptor again
during a quiet event must leave the timer alone.

- **Replay regressions.** Reduce each failure to a short event sequence
  that fails before the fix. Keep it as a test. Run replays that exercise
  unsafe buffer access or callback reentry under Miri.
- **Model the producer independently.** Derive expected results from
  what the device or peer did, without consulting the driver's cursor
  or flags. Enumerate short legal histories in native tests. Where the
  device permits it, delay the flag after completion. Repeat interrupts,
  inject errors, wrap counters, and restart with old work pending.
  Check ownership, delivery, and accounting after each step. For each
  progress guarantee, state the prerequisite and bound the number of
  steps to completion.
- **Prove the transitions.** Exercise production code with symbolic
  inputs and event boundaries. Stub hardware access and document the
  assumptions and unwind bounds. Use `kani::cover!` to show the hard
  cases are reachable, as in the
  [USB disconnect proofs](fm1/src/usb_midi/unplug/proofs.rs).
  Check that the old bug or a deliberate local mutation breaks the
  relevant assertion.
- **Keep the checks in CI.** Enable the required features. Split slow
  proofs by starting state or event order. Keep the native sweep and
  focused proofs mandatory. Report any timed-out or skipped case as
  unproved. Validate assumptions about timing, DMA, and device behavior
  on hardware and record what remains unconfirmed.

# Board startup and hardware tests

When porting a driver, trace the reference firmware from reset to the
first peripheral access. Check what the bootloader, board startup, and
caller do outside the driver. Account for power supplies, clocks, pin
configuration, resets, memory layout, interrupt enables, and settling
delays. Establish shared prerequisites in board startup. For example,
[#222](https://github.com/fm1-rust/fm1-rust/pull/222) restored the
[supply setup](fm1/README.md#battery-and-charging) that the reference
application performs outside the Bluetooth driver.

Test the path that hands out the peripheral. Seed the register model
with bootloader settings and repeat with retained state. Bound retries
and make exhaustion observable. A timeout can leave earlier writes in
effect. As the [P33 tests](fm1/src/test_board.rs) show, `Board::init`
can return with only part of the supply setup applied.

## Bluetooth changes require an on-device test

Do not touch Bluetooth code without an on-device test on a physical
FM-1. Before editing, identify the affected roles, the test firmware,
and who will run it. For a regression, capture the failing behavior
first. If no hardware test is available, stop and ask.

Test the exact candidate, including refactors and changes to shared
radio, DMA, interrupt, or startup code. Cover every affected path.

- **Central:** Connect to the Hercules DJControl Mix Ultra. Verify
  live MIDI from the controls, power-cycle only the Hercules, and
  verify new events after reconnection. Scanning alone is insufficient.
  Use the [Hercules monitor](tools/ble-hercules/README.md) for the
  built-in host and the [RTICX waveform](tools/ble-scan/README.md)
  for TrouBLE. Check encryption when exercising pairing.
- **Peripheral:** Use the [wireless MIDI keyboard](tools/ble-scan/README.md#wireless-midi-keyboard).
  Connect from a host, receive notes, disconnect, reconnect, and
  receive fresh notes. Shared radio changes require both roles.

Record the revision, any local changes, firmware filename and hash,
build features, peer, and observed results. Repeat affected tests
after code changes. Host tests, Miri, CI, and earlier firmware passes
cannot establish hardware behavior. Until the tester confirms a pass,
mark the change **awaiting hardware validation** and do not recommend
merging or releasing it.

## Intermittent failures

1. Save the exact firmware, ELF, and build settings. Before retrying,
   capture the last completed step, reset flags, and any trap registers
   or panic location. A watchdog reset alone cannot establish a panic.
   A delayed exception can point past the faulting instruction.
2. If the fault moves, check power and clocks alongside stack use, DMA,
   and races. Compare idle and peak load. Measure supplies under load
   when possible. A revert can change timing and layout. Vary one
   factor at a time. If a fix adds a delay, try the delay alone.
3. Repeat the same image on hardware. Record the board, power source,
   and prior firmware. P33 settings can survive a software reset into
   USB download mode. Capture initial settings or mark them unknown.
4. Report successes and attempts separately for cold starts and software
   resets. Verify useful work such as [receiving advertisements][scan]
   or sustaining audio. State what the model omits. Matching register
   traces alone cannot establish timing or power stability on a board.

[scan]: tools/ble-scan/README.md#repeat-the-startup-check

## RTICX dispatch and forward progress

- Bound the work in each interrupt and each poll. An `.await` on a ready
  future can continue immediately. Test sustained input as well as silence.
  If work remains after a batch, arrange another poll and return control
  to the dispatcher. Repeatedly pending the same priority can still starve
  lower priorities. Check that both peers and lower priorities make progress.
- Copy shared state under the [ceiling lock](rticx-pi32v2/src/export.rs),
  then release it before drawing, formatting, or waiting for I/O. Restore
  [saved masks](rticx-pi32v2/src/mask.rs) in reverse lock order. Each lock
  restores only the sources it disabled. Enabling a source unconditionally
  can break an outer lock.
- For interrupt-driven tasks, the [waker](rticx-pi32v2/src/executor.rs)
  sets the task's pending flag before requesting the software interrupt.
  Acknowledge the interrupt at entry and consume the flag before polling.
  Clearing either on return can erase a wake. Test a wake during `poll`
  with unrelated wake sources quiet.
- Keep a diagnostic's heartbeat and download-mode controls independent of
  the dispatcher under test. Bound waits with a free-running counter such
  as TIMER4. A timeout scheduled on a stalled executor cannot rescue it.
  If the counter itself might stop, also limit the number of polls as in
  [cache selection](fm1/runtime/cache_ram.S).

In [`rticx-timing`](fm1-rticx/examples/rticx-timing.rs), TIMER5 can keep
scanning the panel while SOFT0 (screen) or SOFT1 (input, wake probe, and
USB) stalls. In separate emulator runs, dropping one SOFT0 request and
suppressing SPI1 DONE both left `IDLE LCD` on screen while the firmware
still answered USB log requests. Disabling SOFT1 alone stopped those
replies while the screen reached `DONE`. The on-device stalls remain
unexplained.

On one FM-1, an isolated SOFT1 test passed 1,000 rounds each of ordinary
delivery, a request under a ceiling lock, a second request from the active
handler after acknowledgement, and that second request under the lock.
The board counted 6,000 requests and 6,000 entries with SOFT1 enabled
at the end. This did not exercise the async executor or preemption by
other sources. Multiple requests can coalesce into one entry under load.

Before retrying, use a higher-priority interrupt to take two samples
about a second apart. Check which ceilings can mask the observer. Use
atomic counters and flags so sampling never needs the lock under test.
Record the source enable, handler activity and entry count, plus each
task's pending flag and counts of poll starts and returns. Resolve the
interrupted PC against the matching ELF.

- If the handler stays active with no new entries, check for preemption
  or a poll that never returns. Masking does not stop an active handler.
- If the source stays disabled, trace the last mask change and its matching
  restore. A single sample can catch a legitimate lock.
- If the dispatcher stays enabled but idle with a task flag set and no
  new entries, [pend the interrupt](rticx-pi32v2/src/export.rs) once.
  Preserve the source enables and avoid calling the task's waker, which
  sets the flag itself. Compare a third sample. Recovery alone cannot
  prove a lost interrupt. Periodic rescue interrupts can hide the stall.
- If entries advance, check whether the affected task gets polled. Trace
  its event source and waker registration if it does not. If polls keep
  returning, follow the work through completion. For USB, check that the
  device saw the request and queued a reply, then verify host receipt.

## Front-panel visibility

A player must be able to read every available button in the dark.
When using `fm1_controls::buttons::FunctionButtons`, register every
available action, including modifiers and chords. Call
`ButtonGroup::update` each sweep and index with `FunctionButtonId`
to read each `FunctionButton`. Registration lights the button.
A missing registration means no action and no light. Keep animations
independent of input and never give a live binding a steady off state.
OCT- and OCT+ use separate controls and follow the same visibility rule.

Keep `ButtonLights` across page changes. Update it once per completed
matrix sweep. Do not write a second set of button lamps over its output.
Piano keys have separate musical feedback. Raw panel diagnostics can
exercise individual lamps, including a fade to black without any action
registered. Test page changes, both transport channels, and visibility
through a full animation cycle.

# BSP and protocol crates

Put chip-specific operations that need only an owned PAC handle in
`wl82-hal`. For example, TIMER2 can stop, acknowledge, and rearm without
knowing which board or scheduler uses it. The FM-1 BSP claims
`wl82-pac` once, assigns peripherals, and owns board wiring, startup
order, DMA buffers, interrupt entry points, and synchronization. Gate
optional drivers behind Cargo features.

Put protocol state machines and application behavior in higher-level
crates. Dependencies point from those crates to `fm1`. Keep hardware
access behind safe interfaces so protocol crates can enforce
`#![forbid(unsafe_code)]`.

When a protocol can run independently of the board, make its `fm1`
dependency optional and enable it by default. Test both configurations.
For example, `fm1` supplies the WL82 radio and `fm1-bluetooth` implements
BLE MIDI. Its `--no-default-features` tests exchange packets between
simulated peers without linking the BSP.

# Crate READMEs

When adding a crate or preparing a release, check both READMEs.

- Update the workspace crate table and link new examples or diagnostics.
- Start the crate README with crates.io, docs.rs, build status, and
  Project Chat badges. Link the crate's own workflow and use the CLI
  guide for binary-only crates.
- Check dependency versions and feature names against Cargo.toml.
- End with a License section linking the crate's license files. Match
  the manifest's SPDX expression, preserve upstream notices, and use
  the standard Contribution footer only where its terms apply.

# CI

Give each workspace crate its own `.github/workflows/<package>.yml`. Set
both flags at workflow scope in crate, workspace, reusable, and publish
workflows.

```yaml
env:
  RUSTFLAGS: -Dwarnings
  RUSTDOCFLAGS: -Dwarnings
```

Reusable workflows do not inherit the caller's environment. Preserve these
flags when setting target options and when switching back to host tools.
Keep `-Dlinker-messages` on pi32v2 builds because the patched compiler
exempts linker diagnostics from `-Dwarnings`. Fix warnings on stable, the
MSRV, and the pinned firmware toolchain.

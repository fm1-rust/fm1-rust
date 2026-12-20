# Hardware ownership and reliability

Music hardware has to keep playing through a whole set. For each safe
operation, identify who owns the resource, what state the board must be
in, and when reuse is safe. Show where the BSP enforces each condition.

- Claim each peripheral once. Move its non-`Copy` handle into its owner.
  Consume it to change modes or split resources. Starting the radio
  consumes `board.bluetooth`. A second start with that port must fail
  to compile.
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
- Keep `unsafe` at the hardware boundary. Document caller obligations in
  `# Safety` and justify each operation locally. For fixed addresses,
  check alignment, width, and permissions. Avoid pointer operations that
  require an allocation when addressing hardware outside Rust allocations.
  See [`vector_slot`](fm1/src/bluetooth/hardware/registers.rs). Volatile
  access provides no mutual exclusion.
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

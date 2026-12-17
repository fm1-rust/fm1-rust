# Hardware ownership and reliability

Music hardware has to keep playing through a whole set. Use Rust's
ownership and borrowing rules to catch mistakes at compile time, before
they become intermittent glitches, hangs, or corrupted audio on a device.

- Acquire each peripheral once. Move its non-`Copy` handle into the driver
  or task that owns it. For example, starting the radio consumes
  `board.bluetooth`. A second start with that port must fail to compile.
- Consume a handle to change modes or split it into independently usable
  parts. Keep shared registers behind one synchronized implementation.
  Two pins can share a register even when different tasks own the pins.
- Lend access for the duration of an operation. Use an exclusive borrow
  for state changes. Keep CPU-local resources on their owning core and
  serialize foreground and interrupt access before lending the device.
- Keep DMA buffers valid and unavailable for conflicting access until
  the hardware has stopped using them. Account for cancellation, errors,
  and forgotten handles. A volatile write alone cannot establish this.
- Keep `unsafe` at the hardware boundary. Explain which invariant each
  operation relies on and where it is enforced. Use compile-fail tests
  for ownership rules and exercise real failure and recovery paths.

Describe verified register layouts and access modes in the WL82 SVD.
Cite the source and distinguish observed behavior from inferred meanings.
Leave unknown reset values and fields unspecified. Regenerate the PAC
from the SVD and keep board wiring, sequencing, and synchronization in
the BSP.

# BSP and protocol crates

Keep hardware drivers in `fm1`. The BSP claims the `wl82-pac` handles
and owns DMA buffers, interrupt entry points, and the synchronization
needed to lend a peripheral safely. Gate optional drivers behind Cargo
features.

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

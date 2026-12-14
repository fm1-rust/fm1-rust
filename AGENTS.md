# BSP and protocol crates

Keep low-level peripheral access in `fm1`. The BSP owns registers, DMA
buffers, interrupt entry points, and the synchronization needed to lend a
peripheral safely. Gate optional peripherals behind Cargo features.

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

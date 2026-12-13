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

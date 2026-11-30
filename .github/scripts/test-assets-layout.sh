#!/bin/sh
set -eu
# Run the host packager against the release assembler and linker.
unset RUSTC RUSTFLAGS CARGO_ENCODED_RUSTFLAGS CARGO_BUILD_TARGET
exec cargo test --locked -p fm1-cli --no-default-features --bin fm1 -- --ignored --exact package::flash_layout::flash_boundaries

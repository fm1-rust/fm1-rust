#!/bin/sh
# Firmware builds export a custom rustc and linker flags. Build these tools for the host.
set -eu
root=$(CDPATH='' cd -- "$(dirname -- "$0")/../.." && pwd)
unset RUSTC RUSTFLAGS CARGO_ENCODED_RUSTFLAGS RUSTC_BOOTSTRAP CARGO_BUILD_TARGET
case "$1" in
    fm1) shift; exec cargo run --quiet --locked --manifest-path "$root/Cargo.toml" -p fm1-cli --no-default-features -- "$@" ;;
    checks) shift; exec cargo run --quiet --release --locked --manifest-path "$root/tools/firmware-checks/Cargo.toml" -- "$@" ;;
    *) echo "usage: $0 fm1|checks ARGS..." >&2; exit 2 ;;
esac

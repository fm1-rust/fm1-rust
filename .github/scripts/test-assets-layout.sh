#!/bin/sh
set -eu
# The host CLI links the Linux MIDI backend.
if ! pkg-config --exists alsa; then
    sudo apt-get update
    sudo apt-get install -y libasound2-dev
fi
# The workflow sets RUSTC to the target compiler. Cargo builds this test for the host.
unset RUSTC
exec cargo test --locked -p fm1-cli --bin fm1 -- --ignored --exact package::flash_layout::flash_boundaries

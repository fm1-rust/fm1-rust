#!/bin/sh
# Refresh local package versions in the main workspace and standalone tools.
# --workspace keeps compatible registry versions and Git revisions pinned.
set -eu
cd "$(dirname "$0")/.."

for manifest in Cargo.toml tools/*/Cargo.toml; do
    echo "Checking $manifest"
    cargo update --workspace --manifest-path "$manifest" "$@"
done

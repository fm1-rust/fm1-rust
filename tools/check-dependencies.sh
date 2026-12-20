#!/bin/sh
# Each standalone tool has its own workspace and lockfile.
set -eu
cd "$(dirname "$0")/.."

for manifest in Cargo.toml tools/*/Cargo.toml; do
    echo "Checking $manifest"
    cargo deny --locked --workspace --manifest-path "$manifest" \
        --config "$PWD/deny.toml" check bans
done

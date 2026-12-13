#!/usr/bin/env bash
# pi32v2 rustc stores metadata as raw bytes in rlibs. LLD expects only
# relocatable objects or bitcode. Fat LTO still passes compiler_builtins
# intact, and without LTO other rlibs reach the linker intact too.
set -euo pipefail
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
args=("$@")
for i in "${!args[@]}"; do
    archive=${args[i]}
    [[ $archive == *.rlib ]] || continue
    # Keep Cargo's archives intact, including during simultaneous links.
    mkdir "$work/$i"
    args[i]="$work/$i/${archive##*/}"
    cp -- "$archive" "${args[i]}"
    "$PI32V2_BIN/llvm-ar" d "${args[i]}" lib.rmeta lib.rmeta-link
done
"$PI32V2_BIN/ld.lld" "${args[@]}"

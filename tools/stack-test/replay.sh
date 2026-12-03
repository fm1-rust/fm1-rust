#!/bin/sh
# Build the map from the final device ELF. Supply the matching combined .bin.
set -eu
emu=${1:?usage: replay.sh PATCHED_EMULATOR ELF BIN PART_COUNT}
elf=${2:?missing final ELF}
bin=${3:?missing matching BIN}
count=${4:?missing number of instrument assignments}
: "${PI32V2_BIN:?set PI32V2_BIN to pi32v2 LLVM bin}"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
# Use the packager's load-segment layout, including the optional Hub product
# ID and flash padding. A writable storage seed may follow the linked assets.
scripts=$(CDPATH='' cd -- "$(dirname -- "$0")/../../fm1/scripts" && pwd)
cp "$elf" "$tmp/reference.elf"
"$scripts/host-tool.sh" fm1 package "$tmp/reference.elf" > /dev/null
size=$(wc -c < "$tmp/reference.bin" | tr -d '[:space:]')
dd if="$bin" of="$tmp/image-prefix" bs="$size" count=1 2>/dev/null
cmp "$tmp/reference.bin" "$tmp/image-prefix"
"$PI32V2_BIN/llvm-nm" -n -C "$elf" > "$tmp/nm"
for name in __fm1_image_entry wavegraph_dsp_main '<wavegraph_fm1::instrument::Node>::assign' \
    __cpu1_ustack_bottom __cpu1_ustack_top __cpu1_mailbox __cpu1_mailbox_end; do
    awk -v name="$name" '$3 == name {print $1; found++} END {exit found!=1}' "$tmp/nm" >> "$tmp/map"
done
awk '$3 == "wavegraph_fm1::simd::native::mix" {addr=$1} END {print addr ? addr : "0"}' "$tmp/nm" >> "$tmp/map"
# The BSP places SRAM code in a mixed .data output section. Decode it as well
# as XIP. Match stack destinations only; legitimate GPR-based mailbox writes
# from the renderer happen throughout the run.
"$PI32V2_BIN/llvm-objdump" -D --section=.text --section=.data --no-show-raw-insn "$elf" > "$tmp/dis"
awk '/^[[:space:]]*[[:xdigit:]]+:/ && /\[(--)?sp([[:space:]+-][^]]*)?\][[:space:]]*=/ {
    addr=$1; sub(/:$/, "", addr); print addr
}' "$tmp/dis" >> "$tmp/map"
cargo run --quiet --release --manifest-path "$emu/Cargo.toml" -p fm1-soc --example stack-replay -- "$bin" "$tmp/map" "$count"

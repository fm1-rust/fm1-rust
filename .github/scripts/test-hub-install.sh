#!/bin/sh
# Use the same pinned loader sources and actual FWSC delivered by the BSP build.
set -eu
source_tree=$1
image=$2
root=$(pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
# The Rust driver binds private model symbols at the revision used by hub.rs.
git -C "$source_tree" archive 1469240242ff4bd7a5d8b0fe4ea910cb3c894daa chip loader tests | tar -x -C "$work"
(cd "$work" && git apply "$root/fm1-cli/src/package/hub/loader.patch")

# Add a file-only factory record to a copy of the linked bench firmware.
printf 'factory preset' > "$work/preset"
"$PI32V2_BIN/llvm-objcopy" --add-section ".preset=$work/preset" "$image.elf" "$work/seeded.elf"
./fm1/scripts/host-tool.sh fm1 package --app-only --firmware-hub "$source_tree" \
    --storage-seed TEST:.preset "$work/seeded.elf"

# Keep the model helpers out of line so the host driver can call them.
# Redirect only this object's power cut. Never jump across a Rust frame.
printf "%s\n" h_hdr h_fl h_fl_off h_fl_size nor before cut_at fails violations \
    begin dev_init run check_recovery same app_is_pkg rec_valid > "$work/exports"
for fw in "$image" "$work/seeded"; do
    size=$(wc -c < "$fw.bin")
    end=$(( (size + 0x4120 + 4095) / 4096 * 4096 ))
    cc -O0 -I"$work/chip" -DFL_APP_END="$end" -c "$work/tests/ldr_bounds_test.c" -o "$work/model.o"
    "$PI32V2_BIN/llvm-objcopy" --globalize-symbols="$work/exports" \
        --redefine-sym=main=felucca_bounds_tests --redefine-sym=longjmp=fm1_hub_cut "$work/model.o"
    "$PI32V2_BIN/llvm-nm" --undefined-only "$work/model.o" | grep -q ' U fm1_hub_cut$'
    FL_APP_END="$end" rustc --edition=2024 -Dwarnings fm1-cli/tests/hub/install.rs \
        -C link-arg="$work/model.o" -o "$work/install"
    "$work/install" "$fw.fwsc"
done

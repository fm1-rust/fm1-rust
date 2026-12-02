#!/bin/sh
# Use the same pinned loader sources and actual FWSC delivered by the BSP build.
set -eu
source_tree=$1
image=$2
root=$(pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
git -C "$source_tree" archive FETCH_HEAD chip loader tests | tar -x -C "$work"
(cd "$work" && git apply "$root/fm1-cli/src/package/hub/loader.patch")

# Add a file-only factory record to a copy of the linked bench firmware.
printf 'factory preset' > "$work/preset"
"$PI32V2_BIN/llvm-objcopy" --add-section ".preset=$work/preset" "$image.elf" "$work/seeded.elf"
./fm1/scripts/host-tool.sh fm1 package --app-only --firmware-hub "$source_tree" \
    --storage-seed TEST:.preset "$work/seeded.elf"

for fw in "$image" "$work/seeded"; do
    size=$(wc -c < "$fw.bin")
    end=$(( (size + 0x4120 + 4095) / 4096 * 4096 ))
    cc -O2 -I"$work" -I"$work/chip" -DFL_APP_END="$end" fm1-cli/tests/hub_install.c -o "$work/install"
    "$work/install" "$fw.fwsc"
done

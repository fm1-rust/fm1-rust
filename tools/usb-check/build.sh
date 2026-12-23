#!/bin/sh
# Build the whole USB menu as one app-only M-Flasher image.
set -eu
root=$(CDPATH='' cd -- "$(dirname -- "$0")/../.." && pwd)
bsp="$root/fm1"
target=${CARGO_TARGET_DIR:-"$root/tools/usb-check/target"}
out=${FM1_OUT:-"$target/firmware"}
: "${RUSTC:?set RUSTC to the patched pi32v2 rustc}"
: "${PI32V2_BIN:?set PI32V2_BIN to the pi32v2 LLVM bin directory}"
export RUSTC_BOOTSTRAP=1
export PATH="$PI32V2_BIN:$PATH"
export CARGO_TARGET_PI32V2_NONE_LINKER="$bsp/scripts/pi32v2-ld.sh"
export CARGO_BUILD_RUSTFLAGS="${CARGO_BUILD_RUSTFLAGS:--Dwarnings}"
export RUSTFLAGS="${PI32V2_RUSTFLAGS:-$CARGO_BUILD_RUSTFLAGS -Dlinker-messages -Cllvm-args=-verify-machineinstrs} -C link-arg=-Tfm1.ld"
# Keep both scripts in the same argument list. cargo rustc's trailing
# options can otherwise put the override *before* the BSP's defaults.
export RUSTFLAGS="$RUSTFLAGS -C link-arg=-T$root/tools/usb-check/stack.x"
cargo rustc --locked --manifest-path "$root/tools/usb-check/Cargo.toml" \
    --profile firmware --target-dir "$target" \
    --target "$bsp/targets/pi32v2-none.json" -Zjson-target-spec \
    -Zbuild-std=core,compiler_builtins -Zbuild-std-features=compiler-builtins-mem -- \
    -C llvm-args=-pi32v2-large-program=true
mkdir -p "$out"
cp "$target/pi32v2-none/firmware/usb-check" "$out/usb-check.elf"
# Check the final ELF as well as the linker script's intermediate values.
"$PI32V2_BIN/llvm-nm" "$out/usb-check.elf" | grep -E '^01c60000 [Aa] __sstack_top$'
"$bsp/scripts/host-tool.sh" fm1 package --app-only "$out/usb-check.elf"

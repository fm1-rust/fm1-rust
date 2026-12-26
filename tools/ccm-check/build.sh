#!/bin/sh
# Package only this diagnostic for M-Flasher.
set -eu
root=$(CDPATH='' cd -- "$(dirname -- "$0")/../.." && pwd)
bsp="$root/fm1"
target=${CARGO_TARGET_DIR:-"$root/tools/ccm-check/target"}
out=${FM1_OUT:-"$target/firmware"}
: "${RUSTC:?set RUSTC to the patched pi32v2 rustc}"
: "${PI32V2_BIN:?set PI32V2_BIN to the pi32v2 LLVM bin directory}"
export RUSTC_BOOTSTRAP=1
export PATH="$PI32V2_BIN:$PATH"
export CARGO_TARGET_PI32V2_NONE_LINKER="$bsp/scripts/pi32v2-ld.sh"
export CARGO_BUILD_RUSTFLAGS="${CARGO_BUILD_RUSTFLAGS:--Dwarnings}"
export RUSTFLAGS="${PI32V2_RUSTFLAGS:-$CARGO_BUILD_RUSTFLAGS -Dlinker-messages -Cllvm-args=-verify-machineinstrs} -C link-arg=-Tfm1.ld"
cargo build --locked --manifest-path "$root/tools/ccm-check/Cargo.toml" \
    --profile firmware --target-dir "$target" \
    --target "$bsp/targets/pi32v2-none.json" -Zjson-target-spec \
    -Zbuild-std=core,compiler_builtins -Zbuild-std-features=compiler-builtins-mem
mkdir -p "$out"
cp "$target/pi32v2-none/firmware/ccm-check" "$out/ccm-check.elf"
"$bsp/scripts/host-tool.sh" fm1 package --app-only "$out/ccm-check.elf"

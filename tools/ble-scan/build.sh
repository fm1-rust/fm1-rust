#!/bin/sh
# Build an app-only M-Flasher image with the local FM-1 BSP.
set -eu
cd "$(dirname "$0")"
app=ble-scan
if [ "${1:-}" = --peripheral ]; then
    shift
    app=ble-peripheral
    set -- --features peripheral "$@"
elif [ "${1:-}" = --rticx ]; then
    shift
    app=rticx-ble-waveform
    set -- --features rticx "$@"
fi
bsp=$(cd ../../fm1 && pwd)
: "${RUSTC:?set RUSTC to the patched pi32v2 rustc}"
: "${PI32V2_BIN:?set PI32V2_BIN to the pi32v2 LLVM bin directory}"
export RUSTC_BOOTSTRAP=1
export PATH="$PI32V2_BIN:$PATH"
export CARGO_TARGET_PI32V2_NONE_LINKER="$bsp/scripts/pi32v2-ld.sh"
export CARGO_BUILD_RUSTFLAGS="${CARGO_BUILD_RUSTFLAGS:-} -Dwarnings"
export RUSTFLAGS="${PI32V2_RUSTFLAGS:-$CARGO_BUILD_RUSTFLAGS -Dlinker-messages} -C link-arg=-Tfm1.ld -C link-arg=-Tfm1-xip-ram.x"
if [ "$app" = rticx-ble-waveform ]; then
    export RUSTFLAGS="$RUSTFLAGS -C link-arg=-T$PWD/rticx-stacks.x -C link-arg=-Tfm1-stack-watermark.x"
fi
cargo build --locked --bin "$app" --profile firmware --target-dir target \
    --target "$bsp/targets/pi32v2-none.json" -Zjson-target-spec \
    -Zbuild-std=core,compiler_builtins -Zbuild-std-features=compiler-builtins-mem "$@"
mkdir -p target/firmware
cp "target/pi32v2-none/firmware/$app" "target/firmware/$app.elf"
"$bsp/scripts/host-tool.sh" fm1 package --app-only "target/firmware/$app.elf"

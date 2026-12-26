#!/bin/sh
# Build the USB menu or the separate automatic role diagnostic.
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
image=usb-check
dir="$target/pi32v2-none/firmware"
case "${1:-}" in
    --role)
        image=usb-role
        dir="$dir/examples"
        export FM1_PRODUCT_ID=FM-1_00000003
        export RUSTFLAGS="$RUSTFLAGS -C link-arg=-Tfm1-storage.x"
        set -- --example "$image" --features role ;;
    '') set -- --bin "$image" ;;
    *) echo "usage: $0 [--role]" >&2; exit 2 ;;
esac
cargo rustc --locked --manifest-path "$root/tools/usb-check/Cargo.toml" \
    --profile firmware --target-dir "$target" "$@" \
    --target "$bsp/targets/pi32v2-none.json" -Zjson-target-spec \
    -Zbuild-std=core,compiler_builtins -Zbuild-std-features=compiler-builtins-mem -- \
    -C llvm-args=-pi32v2-large-program=true
mkdir -p "$out"
cp "$dir/$image" "$out/$image.elf"
# Check the final ELF as well as the linker script's intermediate values.
"$PI32V2_BIN/llvm-nm" "$out/$image.elf" | grep -E '^01c60000 [Aa] __sstack_top$'
set -- --app-only
if [ "$image" = usb-role ]; then
    # Only the identity service is linked, so supply the same ID to the packager.
    set -- "$@" --product-id "$FM1_PRODUCT_ID"
fi
"$bsp/scripts/host-tool.sh" fm1 package "$@" "$out/$image.elf"

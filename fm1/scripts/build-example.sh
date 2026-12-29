#!/bin/sh
# Build and package a BSP example without connecting to a device.
set -eu
example=${1:-blink}
package=fm1
image=$example
unset FM1_DMA_PROFILE
case "$example" in
    blink|display) set -- ;;
    fft-smoke) set -- --features fft-probe,embedded-graphics ;;
    button-lights|button-panel) package=fm1-controls; set -- ;;
    firmware-update)
        export FM1_PRODUCT_ID="${FM1_PRODUCT_ID:-FM-1_00000002}"
        : "${FM1_FELUCCA_BSP:?set FM1_FELUCCA_BSP to the local felucca-bsp checkout}"
        set -- --features firmware-update,usb-midi-copy,embedded-graphics ;;
    flash-store) set -- --features flash-storage,embedded-graphics ;;
    flash-store-cpu1) set -- --features flash-storage,embedded-graphics,cpu1-probe ;;
    watchdog) set -- --features embedded-graphics,cpu1-probe ;;
    stack-test) set -- --features cpu1-stack-test ;;
    cpu1-probe) set -- --features cpu1-probe ;;
    graphics) set -- --features embedded-graphics ;;
    tone) set -- --features audio ;;
    usb-queue-stress) package=fm1-fat32; example=usb66-stress; set -- --features usb66-bench,usb-queue ;;
    usb66-stress) package=fm1-fat32; set -- --features usb66-bench ;;
    usb-browser|usb-diagnostic) package=fm1-fat32; set -- ;;
    sd-card) package=fm1-fat32; set -- --no-default-features --features m-card ;;
    usb-audio) set -- --features audio,usb-audio-capture ;;
    usb-instrument) set -- --features audio,usb-audio-capture,usb-embassy,usb-log ;;
    usb-serial) set -- --features usb-embassy,usb-log ;;
    usb-export) set -- --features usb-embassy ;;
    mix-bench) package=fm1-audio; set -- ;;
    resample-bench) package=fm1-audio; set -- --features resample ;;
    resample-bench-ram)
        package=fm1-audio
        example=resample-bench
        set -- --features resample-dac-ram ;;
    copex-bench|dot-bench|dsp-bench) package=pi32v2; set -- ;;
    usb-window) set -- --features usb-window-probe,embedded-graphics ;;
    usb-log) package=fm1-rticx; set -- --features usb-log,rtt ;;
    rticx-battery|rticx-blink|rticx-lamp-cal|rticx-controls) package=fm1-rticx; set -- ;;
    rticx-trs-midi) package=fm1-rticx; set -- --features midly ;;
    rticx-cpu1-audio) package=fm1-rticx; set -- --features audio,cpu1-probe,async-usb,usb-log,fm1-audio/dsp ;;
    rticx-cpu1-audio-portable)
        package=fm1-rticx
        example=rticx-cpu1-audio
        set -- --features audio,cpu1-probe,async-usb,usb-log ;;
    rticx-piano) package=fm1-rticx; set -- --features audio,async-usb ;;
    rticx-tone|rticx-waveform) package=fm1-rticx; set -- --features audio ;;
    rticx-dma-stress)
        export FM1_DMA_PROFILE=stress
        example=rticx-timing
        package=fm1-rticx
        set -- --features audio,async-usb,usb-log,usb-dma-stress ;;
    rticx-dma-midi|rticx-dma-bulk|rticx-dma-iso)
        export FM1_DMA_PROFILE=${example#rticx-dma-}
        example=rticx-timing
        package=fm1-rticx
        set -- --features audio,async-usb,usb-log,usb-dma-probe ;;
    rticx-timing) package=fm1-rticx; set -- --features audio,async-usb,usb-log ;;
    *) echo "usage: $0 [blink|button-lights|button-panel|cpu1-probe|stack-test|display|graphics|firmware-update|flash-store[-cpu1]|tone|mix-bench|resample-bench[-ram]|copex-bench|dot-bench|dsp-bench|sd-card|usb-audio|usb-instrument|usb-serial|usb-export|usb-browser|usb-diagnostic|usb66-stress|usb-queue-stress|usb-window|usb-log|rticx-battery|rticx-blink|rticx-lamp-cal|rticx-controls|rticx-cpu1-audio[-portable]|rticx-piano|rticx-tone|rticx-trs-midi|rticx-waveform|rticx-timing|rticx-dma-{midi,bulk,iso,stress}]" >&2; exit 2 ;;
esac
: "${RUSTC:?set RUSTC to the patched pi32v2 rustc}"
: "${PI32V2_BIN:?set PI32V2_BIN to the pi32v2 LLVM bin directory}"
root=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)
target="$root/../target"
out=${FM1_OUT:-"$target/firmware"}
# Aliases build the same example with different features or DMA profiles.
# Keep their ELFs separate for concurrent builds.
if [ "$image" != "$example" ]; then target="$target/$image"; fi
mkdir -p "$out"
out=$(cd "$out" && pwd)
PI32V2_BIN=$(cd "$PI32V2_BIN" && pwd)
export PI32V2_BIN RUSTC_BOOTSTRAP=1
export CARGO_TARGET_PI32V2_NONE_LINKER="$root/scripts/pi32v2-ld.sh"
# Keep CI's target checks separate from the host packager's flags.
export RUSTFLAGS="${PI32V2_RUSTFLAGS:-${CARGO_BUILD_RUSTFLAGS:-} -Dlinker-messages} -C link-arg=-Tfm1.ld"
case "$example" in
    # The AC791N has the signed DSP instructions used by these examples.
    dot-bench|dsp-bench|resample-bench) RUSTFLAGS="$RUSTFLAGS --cfg pi32v2_dsp" ;;
    stack-test) RUSTFLAGS="$RUSTFLAGS -C link-arg=-Tstack-test.x -C llvm-args=-pi32v2-large-program=true" ;;
    sd-card|usb-browser|usb-diagnostic|usb-instrument|usb-serial|usb-export) RUSTFLAGS="$RUSTFLAGS -C link-arg=-T$root/../fm1-fat32/examples/usb-browser/stack.x" ;;
    firmware-update|flash-store*) RUSTFLAGS="$RUSTFLAGS -C link-arg=-Tfm1-storage.x -C link-arg=--emit-relocs" ;;
esac
case "$example" in
    usb66-stress) RUSTFLAGS="$RUSTFLAGS -C link-arg=-T$root/../fm1-fat32/examples/usb66-stress/stack.x" ;;
    flash-store-cpu1|watchdog) RUSTFLAGS="$RUSTFLAGS -C llvm-args=-pi32v2-large-program=true" ;;
esac
cargo build --locked -p "$package" --manifest-path "$root/../Cargo.toml" --profile firmware --example "$example" \
    --target "$root/targets/pi32v2-none.json" --target-dir "$target" \
    -Zbuild-std=core,compiler_builtins -Zbuild-std-features=compiler-builtins-mem -Zjson-target-spec "$@"
elf="$target/pi32v2-none/firmware/examples/$example"
case "$example" in firmware-update|flash-store*) "$root/scripts/host-tool.sh" checks storage "$elf" ;; esac
if [ "$example" = flash-store-cpu1 ]; then "$root/scripts/host-tool.sh" checks checkpoint "$elf"; fi
cp "$elf" "$out/$image.elf"
set -- --app-only
if [ "$example" = firmware-update ]; then
    set -- "$@" --firmware-hub "$FM1_FELUCCA_BSP"
fi
"$root/scripts/host-tool.sh" fm1 package "$@" "$out/$image.elf"
if [ "$example" = firmware-update ]; then
    checked=$(mktemp)
    "$root/scripts/host-tool.sh" fm1 unpack "$out/$image.fwsc" "$checked"
    cmp "$out/$image.bin" "$checked"
    rm -f "$checked"
fi

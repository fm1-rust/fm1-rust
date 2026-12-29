#!/usr/bin/env bash
# Verify the workspace crate archive and build the selected firmware.
set -euo pipefail
package=${1:?usage: build-firmware.sh PACKAGE [ARCHIVE]}
archive=${2:-}

# RTICX path dependencies can be unpublished during pull requests.
if [[ -n "$archive" || "$package" == fm1 ]]; then
    # Check the BSP archive against the same published drivers as the firmware.
    cargo package --locked --package "${archive:-$package}" --all-features \
        --target "$PI32V2_TARGET" -Zjson-target-spec -Zbuild-std=core,compiler_builtins \
        -Zbuild-std-features=compiler-builtins-mem
fi

if [[ $package == fm1-bluetooth ]]; then
    # The BLE applications are standalone workspaces outside examples/.
    ./tools/ble-hercules/build.sh --features proactive-pairing
    ./tools/ble-scan/build.sh --rticx
    ./tools/ble-scan/build.sh --peripheral
    mkdir -p target/firmware
    cp tools/ble-hercules/target/firmware/ble-hercules.fwsc \
       tools/ble-scan/target/firmware/{rticx-ble-waveform,ble-peripheral}.fwsc target/firmware/
    exit 0
fi

if [[ $package == fm1 ]]; then
    export FM1_FELUCCA_BSP
    FM1_FELUCCA_BSP=$(mktemp -d)
    git -C "$FM1_FELUCCA_BSP" init --quiet
    git -C "$FM1_FELUCCA_BSP" fetch --quiet --depth=1 https://github.com/hugelton/felucca-bsp.git 1469240242ff4bd7a5d8b0fe4ea910cb3c894daa
fi
for example in "$package"/examples/*.rs; do
    ./fm1/scripts/build-example.sh "$(basename "$example" .rs)"
done

if [[ $package == fm1-fat32 ]]; then
    # The example loop exercises the command-only mode. Build the queue too.
    ./fm1/scripts/build-example.sh usb-queue-stress
    FM1_OUT="${FM1_OUT:-$PWD/target/firmware}" ./tools/usb-check/build.sh
    FM1_OUT="${FM1_OUT:-$PWD/target/firmware}" ./tools/usb-check/build.sh --role
fi

if [[ $package == fm1 ]]; then
    ./fm1/scripts/host-tool.sh checks cpu1-hold "${FM1_OUT:-target/firmware}/cpu1-probe.elf"
    ./fm1/scripts/host-tool.sh checks cpu1-stack "${FM1_OUT:-target/firmware}/stack-test.elf"
    ./fm1/scripts/host-tool.sh checks board-claim "${FM1_OUT:-target/firmware}/blink.elf"
    ./fm1/scripts/host-tool.sh checks board-claim "${FM1_OUT:-target/firmware}/flash-store.elf"
    ./.github/scripts/test-hub-install.sh "$FM1_FELUCCA_BSP" "${FM1_OUT:-target/firmware}/firmware-update"
    # Cargo features unify. Enabling the probe dependency must leave an
    # ordinary image's reset path and SRAM layout intact.
    probe_check=$(mktemp -d)
    trap 'rm -rf "$probe_check"' EXIT
    cargo build --locked -p fm1 --example blink --example loader-identity \
        --example startup-no-panic --example cpu1-board --features cpu1-probe \
        --profile firmware --target "$PI32V2_TARGET" --target-dir target \
        -Zjson-target-spec -Zbuild-std=core,compiler_builtins -Zbuild-std-features=compiler-builtins-mem
    cp target/pi32v2-none/firmware/examples/blink "$probe_check/blink.elf"
    ./fm1/scripts/host-tool.sh fm1 package --app-only "$probe_check/blink.elf"
    cmp "${FM1_OUT:-target/firmware}/blink.bin" "$probe_check/blink.bin"
    ./fm1/scripts/host-tool.sh checks loader-identity target/pi32v2-none/firmware/examples/loader-identity
    ./fm1/scripts/host-tool.sh checks cpu1-board target/pi32v2-none/firmware/examples/cpu1-board
    ./fm1/scripts/host-tool.sh checks board-claim target/pi32v2-none/firmware/examples/startup-no-panic
    # Exercise ALNK0 separately so the audio feature cannot change the
    # blink image used for the probe comparison above.
    cargo build --locked -p fm1 --example startup-no-panic --features cpu1-probe,audio \
        --profile firmware --target "$PI32V2_TARGET" --target-dir target \
        -Zjson-target-spec -Zbuild-std=core,compiler_builtins -Zbuild-std-features=compiler-builtins-mem
    ./fm1/scripts/host-tool.sh checks board-claim target/pi32v2-none/firmware/examples/startup-no-panic
fi

if [[ $package == fm1-rticx ]]; then
    ./fm1/scripts/host-tool.sh checks critical-section "${FM1_OUT:-target/firmware}/rticx-cpu1-audio.elf"
    # The portable variant is an alias, so the example loop above skips it.
    ./fm1/scripts/build-example.sh rticx-cpu1-audio-portable
    for image in rticx-cpu1-audio rticx-cpu1-audio-portable; do
        ./fm1/scripts/host-tool.sh checks cpu1-audio "${FM1_OUT:-target/firmware}/$image.elf"
    done
    # Exercise the native mixer and FIR kernels in linked firmware.
    ./fm1/scripts/build-example.sh mix-bench
    ./fm1/scripts/host-tool.sh checks mixer "${FM1_OUT:-target/firmware}/mix-bench.elf"
    ./fm1/scripts/build-example.sh resample-bench
    ./fm1/scripts/host-tool.sh checks fir "${FM1_OUT:-target/firmware}/resample-bench.elf"
    ./fm1/scripts/build-example.sh resample-bench-ram
    ./fm1/scripts/host-tool.sh checks fir-ram "${FM1_OUT:-target/firmware}/resample-bench-ram.elf"
    for profile in midi bulk iso stress; do
        ./fm1/scripts/build-example.sh "rticx-dma-$profile"
    done
    # Use the same macro, controller and target ABI as the firmware examples.
    layout=(cargo rustc --color never --locked -p rticx-pi32v2 --example shared-layout --profile firmware
        --target "$PI32V2_TARGET" -Zjson-target-spec -Zbuild-std=core,compiler_builtins
        -Zbuild-std-features=compiler-builtins-mem -- --check-cfg 'cfg(packed_shared)' --check-cfg 'cfg(deref_shared)'
        --check-cfg 'cfg(capture_task)' --check-cfg 'cfg(coerced_field)')
    "${layout[@]}"
    log=$(mktemp)
    trap 'rm -f "$log"' EXIT
    if "${layout[@]}" --cfg packed_shared >"$log" 2>&1; then
        echo "packed shared fields compiled successfully" >&2
        exit 1
    fi
    cat "$log"
    grep -Fq 'error[E0793]' "$log"
    if "${layout[@]}" --cfg deref_shared >"$log" 2>&1; then
        echo "shared field reached through DerefMut compiled successfully" >&2
        exit 1
    fi
    grep -F 'error[E0026]' "$log" || { cat "$log" >&2; exit 1; }

    if "${layout[@]}" --cfg coerced_field >"$log" 2>&1; then
        echo "shared field coerced to the proxy type" >&2
        exit 1
    fi
    grep -F 'error[E0308]' "$log" || { cat "$log" >&2; exit 1; }

    if "${layout[@]}" --cfg capture_task >"$log" 2>&1; then
        echo "application trait captured a static interrupt task" >&2
        exit 1
    fi
    grep -F 'error[E0277]' "$log" || { cat "$log" >&2; exit 1; }
    grep -F 'rticx_traits::RticTask' "$log" || { cat "$log" >&2; exit 1; }

    handoffs=(cargo rustc --color never --locked -p rticx-pi32v2 --example interrupt-handoffs
        --profile firmware --target "$PI32V2_TARGET" -Zjson-target-spec -Zbuild-std=core,compiler_builtins
        -Zbuild-std-features=compiler-builtins-mem --)
    cases=(bad_shared bad_local bad_input forge_handoff)
    for flag in "${cases[@]}"; do handoffs+=(--check-cfg "cfg($flag)"); done
    "${handoffs[@]}"
    for flag in "${cases[@]}"; do
        if "${handoffs[@]}" --cfg "$flag" >"$log" 2>&1; then
            echo "unsafe RTICX call compiled: $flag" >&2
            exit 1
        fi
        expect=E0277
        if [[ $flag == forge_handoff ]]; then expect=E0133; fi
        grep -F "error[$expect]" "$log" || { cat "$log" >&2; exit 1; }
    done

    vectors=(cargo rustc --color never --locked -p rticx-pi32v2 --example interrupt-vectors
        --profile firmware --target "$PI32V2_TARGET" -Zjson-target-spec -Zbuild-std=core,compiler_builtins
        -Zbuild-std-features=compiler-builtins-mem -- --check-cfg 'cfg(forge_vector)' --check-cfg 'cfg(async_binding)')
    "${vectors[@]}"
    if "${vectors[@]}" --cfg forge_vector >"$log" 2>&1; then
        echo "application trait constant accepted as an interrupt vector" >&2
        exit 1
    fi
    grep -F 'no `TIMER2` in `Interrupt`' "$log" || { cat "$log" >&2; exit 1; }

    if "${vectors[@]}" --cfg async_binding >"$log" 2>&1; then
        echo "async task accepted an interrupt binding" >&2
        exit 1
    fi
    grep -F 'error: an async task cannot bind an interrupt' "$log" || { cat "$log" >&2; exit 1; }

    names=(cargo rustc --color never --locked -p rticx-pi32v2 --example generated-names
        --profile firmware --target "$PI32V2_TARGET" -Zjson-target-spec -Zbuild-std=core,compiler_builtins
        -Zbuild-std-features=compiler-builtins-mem --)
    cases=(duplicate_entry duplicate_wake duplicate_storage duplicate_installer)
    for flag in "${cases[@]}"; do names+=(--check-cfg "cfg($flag)"); done
    names+=(--check-cfg 'cfg(unsafe_init)' --check-cfg 'cfg(unsafe_post_init)')
    "${names[@]}"
    for flag in "${cases[@]}"; do
        if "${names[@]}" --cfg "$flag" >"$log" 2>&1; then
            echo "ambiguous RTICX item compiled: $flag" >&2
            exit 1
        fi
        grep -F 'error: ambiguous generated RTICX item' "$log" || { cat "$log" >&2; exit 1; }
    done

    for flag in unsafe_init unsafe_post_init; do
        if "${names[@]}" --cfg "$flag" >"$log" 2>&1; then
            echo "unsafe startup hook compiled: $flag" >&2
            exit 1
        fi
        grep -F 'error[E0133]' "$log" || { cat "$log" >&2; exit 1; }
    done

    dispatch=(cargo rustc --color never --locked -p rticx-pi32v2 --example dispatcher-access
        --profile firmware --target "$PI32V2_TARGET" -Zjson-target-spec -Zbuild-std=core,compiler_builtins
        -Zbuild-std-features=compiler-builtins-mem --)
    cases=(forge_irq forge_idle call_installer replace_slot call_poll wrong_task forge_facade forge_token)
    for flag in "${cases[@]}"; do dispatch+=(--check-cfg "cfg($flag)"); done
    "${dispatch[@]}"
    for flag in "${cases[@]}"; do
        case "$flag" in
            forge_irq|forge_idle) expect=E0423 ;;
            forge_facade) expect=E0308 ;;
            wrong_task) expect=E0277 ;;
            forge_token) expect=E0603 ;;
            *) expect=E0133 ;;
        esac
        if "${dispatch[@]}" --cfg "$flag" >"$log" 2>&1; then
            echo "unsafe RTICX call compiled: $flag" >&2
            exit 1
        fi
        grep -F "error[$expect]" "$log" || { cat "$log" >&2; exit 1; }
    done
fi

# FM-1 stack-limit qualification

Flash the app-only `stack-test.fwsc` on the target FM-1 and press REC once.
Leave power on through 52 automatic trials. Each trial starts from a whole-chip
boot. The final screen shows all four stack banks. Photograph that screen.
OCT+ and OCT− select individual trials, HOME returns to the summary, PLAY enters
download mode and REC starts a fresh survey. Results reside in reserved SRAM
across the survey's software resets. Record the screen before removing power.
The stock `fm1` CLI builds and packages the example via
`fm1/scripts/build-example.sh stack-test`. The survey uses the panel and needs
no USB host program.

Each group exercises 13 cases. The group order is CPU0 USP, CPU0 SSP, CPU1
USP, CPU1 SSP. CPU0 runs its supervisor cases through SOFT0. CPU1 runs its
supervisor cases directly in the ROM's supervisor context. The enabled CPU1
user cases use the actual monitored BSP entry before narrowing the limits to
the disposable test stack. CPU1 render code normally masks regular IRQs. The
probe uses that masking state during the instructions under test.

| Bit | Operation | Evidence to inspect |
| --- | --- | --- |
| 0 | Monitor disabled, split frame and nine-word save | Nine distinct forbidden addresses must receive the known value. This positive control checks the observer. |
| 1 | Enabled, single push landing at the lower bound | Exactly the first allocated word should change. This checks lower-bound inclusivity. |
| 2 | Move SP one word below the floor, no stack access | Vector, cause, saved PC and retired markers characterize an SP-only violation. |
| 3 | Single predecrement push from the floor | First forbidden word and terminal status. |
| 4 | Nine-register push across the floor | Four words are inside the stack, five outside. Partial stores count. |
| 5 | Subtract 4,096 and 2,316, then push nine registers | Replays the WaveGraph frame allocation and memcpy save instruction in an owned arena. |
| 6 | Same split, copy SP to a GPR, then store | Checks a frame accessed through a general register. |
| 7 | SP stays at the floor, store through a GPR one word lower | Characterizes address-based protection. Ordinary application stores may legitimately use a GPR outside the stack. |
| 8 | Set empty SP exactly at the high bound | A valid empty stack should run through the marker sequence. |
| 9 | Raise SP one word above the top | Upper-limit and SP-only behavior. |
| 10 | Store at empty SP without moving it | First address above the allocated bytes. |
| 11 | Subtract one word at the floor and store through SP | A scalar SP-relative spill. |
| 12 | Pop at empty SP | Check R4 against the address-dependent paint, the resulting SP, cause and markers. |

**Write** is a bitmask of cases with a changed word outside the nominal allocation.
Bit 0 is deliberately set by the disabled control. **Fault** requires a completed
terminal vector record and exactly EMU_MSG bit 3. **Missing** includes incorrect
control results, setup rejection, partial or lost evidence and missing CPU1
terminal-handler confirmation. An unrelated or mixed vector cause also sets
Missing, as does a pending cause sampled after ordinary completion. These
observations retain their raw registers and changed-word counts.
A zero Fault bit plus a changed word remains
evidence of a write. For an overflow case, an exception plus a changed forbidden
word also rejects pre-store suppression. A zero Missing mask does not imply
containment. The emulator is expected to complete the survey with numerous
Write bits set and no Fault bits.

All attempted addresses, including the nine-word save after a 6,412-byte stack
adjustment, lie inside the dedicated 8 KiB scratch arena. The logical stack
occupies `[0x01c7f200,0x01c7f300)`. The journal is disjoint. Address-dependent
paint, outer retention witnesses, a row checksum and an armed journal entry
distinguish data loss and incomplete capture. Each terminal path uses registers
and fixed addresses. CPU1 vectors chain to the actual BSP terminal vector with
the monitor still enabled. CPU0 confirms the hold and compares the two records
before reset. A hardware watchdog bounds a shot if no terminal path completes.
No trial returns into Rust on its disposable stack.

The detail screen gives the first and last changed addresses, inside and outside
word counts, RETI, active SP, USP, SSP, both pairs of bounds and EMU_CON. The test
PC labels the beginning of the selected instruction sequence. The count of
sixteen marker increments measures progress after the test sequence. A count
of zero alone cannot identify a precise architectural exception. Status 0 means
a complete observation, 1 means missing or rejected evidence and 2 means lost
retention. End 1 means execution reached the end, 2 means vector delivery and
3 means configuration or context rejection. A hardware exception can arrive
before the test site. Phase 1 means dispatch armed the selected instruction
sequence. Check the saved PCs and phase before assigning a cause. The C1 boot code is the one-shot BSP transport result. The bench uses
terminal status 4 on completion as well as on faults. Use the separate vector
and EMU fields to distinguish the two.

## FM-1 hardware result

One physical FM-1 completed all 52 trials. The three columns are hexadecimal
case masks. The disabled write control and the enabled floor control passed
for every bank. The firmware package SHA-256 was
`e0de6aab757ec9c321bd0bf216bd46326e31514b97dc58e1d8ee6367ecd2d52d`.
That version required an isolated stack cause for each Fault bit. A clear
Missing bit in its summary could also represent an unrelated or mixed vector.

| Stack bank | Write | Fault | Missing |
| --- | --- | --- | --- |
| CPU0 USP | `0CF9` | `1A7C` | `0000` |
| CPU0 SSP | `0CF9` | `1A7C` | `0000` |
| CPU1 USP | `0CF9` | `1A7C` | `0000` |
| CPU1 SSP | `0CF9` | `1A7C` | `0000` |

Cases 3, 4, 5, 6 and 11 recorded both a committed out-of-range write and a
stack exception. Case 3 is a single predecrement push starting at the floor.
It changed the first forbidden word. Case 5 is the 6,412-byte split frame
followed by the nine-register save seen in WaveGraph. At least one forbidden
word changed. Cases 7 and 10 changed a word below the floor through a general
register or at the empty top through SP, respectively, with no recorded stack
exception. Cases 2 and 9 recorded a stack exception from moving SP past a
limit without a stack store. The aggregate masks give neither exact delivery
latency nor the number of words committed in a monitored multiword save.

This run rules out the AC791N stack monitor as the sole memory-safety boundary
on this board. The monitor can report an overflow after adjacent memory has
changed. Holding CPU1 stops future work. Reusing a shared object after such a
fault requires independent evidence that its invariants survived. Use separate
stack budgets for each CPU0 startup phase and permitted IRQ nesting depth.

The SDK programs the supervisor bounds and leaves the user bounds wide open.
A separate hardware probe found delayed EMU exceptions for misaligned
accesses on the FM-1. Use these sources when interpreting delivery timing.

- [Pinned AC79 SDK initialization](https://github.com/msr002/fw-AC79_AIoT_SDK/blob/e30b1ee375d1f2993fc23bf92c8b99006a6e5f9d/cpu/wl82/debug.c#L1154-L1187)
- [Per-core register layout](https://github.com/msr002/fw-AC79_AIoT_SDK/blob/e30b1ee375d1f2993fc23bf92c8b99006a6e5f9d/include_lib/driver/cpu/wl82/asm/csfr.h#L267-L272)
- [Measured exception timing](https://github.com/jvitkauskas/pi32v2-isa/blob/058b89bb835d12b194a9f13f51ec153c1d6cc24b/hw/fm1-2026-11-15-excprobe/README.md)

## Final-binary replay

The case of interest is a retired CPU1 stack access reaching the mailbox.
Instrument assignment also writes the mailbox legitimately. The replay therefore
checks the active SP after each CPU1 instruction and intercepts byte, halfword
and word writes from the final ELF's disassembled pushes and SP-relative
stores. The helper repackages the ELF and compares the BIN through the last
linked asset, including any Firmware Hub product ID and load-segment padding.
The supplied BIN can also contain a writable storage seed after the assets.
The observer permits the empty top and fails on the first violation. A store
via a derived pointer that never moved SP out of range can escape this check.
The observer is a regression
test for this incident, separate from the silicon qualification.

Use the local emulator patch with joakimeriksson/fm1-emu commit
`364138f70a030d95d2003dbf16f5d191ffaffe01`. The helper takes the patched
emulator checkout, final ELF, combined application-and-assets BIN, and expected
instrument count. Run with a host cargo and set `PI32V2_BIN` to the target LLVM
tools directory. Run each build separately. For the device build, also request
the paired path to distinguish runtime fallback from executing the actual kernels.

```sh
git -C "$EMU" apply "$FM1_BSP/tools/stack-test/fm1-emu.patch"
"$FM1_BSP/tools/stack-test/replay.sh" "$EMU" "$ELF" "$BIN" 10
STACK_REPLAY_PAIRED=1 "$FM1_BSP/tools/stack-test/replay.sh" "$EMU" "$ELF" "$BIN" 10
cargo run --release --manifest-path "$EMU/Cargo.toml" -p fm1-soc \
    --example verify-survey -- "$FM1_BSP/target/firmware/stack-test.bin"
```

The checked-in WaveGraph revision has ten instruments. Supply eleven for the
experimental Polysynth build described in the handoff. The runner uses the
part discriminants and argument ABI of this application revision, drives the
front panel and verifies the actual assignment calls, including a direct
Wavetable-to-Super-Saw switch. Unsupported instructions, unexpected resets,
a worker that never starts and incomplete assignment coverage fail the run.
An emulator result never qualifies AC791N store suppression.

## Reference run

WaveGraph `6a13880` with the CPU1 linker migration still reserves 12 KiB.
The portable, ten-instrument sweep reached a minimum of 272 bytes free.
The default-feature ELF on the stock model selected portable dispatch and
reached 196 bytes free. The direct Wavetable-to-Super-Saw change ran on both.
The experimental eleven-instrument build in the incident report uses different
code and has different margins. These numbers apply to the specific executable
and workload. None is a worst-case stack bound.

A deliberately relinked 11 KiB portable build failed during Super Saw
construction. At PC `0x02042d1c`, `sp += -1428` moved SP to `0x01c6d9a4`,
604 bytes below the linked floor of `0x01c6dc00`. The replay stopped on that
instruction before the next memory access. A mismatched ELF/BIN pair was
also rejected before emulation.

On the full default-feature image, providing the actual chip ID also selects
the board-specific USB copy path. The model stopped in
`usb_midi::save_copy_fault` at `0x020344b0` waiting for copy completion,
before any instrument assignment. A partial replay provides no stack margin
for the physical device path.

A second optimized build kept the native DSP kernels and disabled
`qualified-usb` to isolate this dependency. Build it with
`wavegraph-fm1/build.sh --no-default-features --features lofi-samples,packed-cymbals,packed-samples,pi32v2-simd`.
With `STACK_REPLAY_PAIRED=1`, CPU1 entered the native mixer and then the
emulator rejected the two-lane saturating add `+|+ (ssat)` at `0x020001b0`
in `wavegraph_mix_q23_pairs`. The native sweep is incomplete.

The standalone survey completed all 52 cases under the emulator's existing
limit-register model. Each case matched its expected changed-word count and
first address. This verifies that the instrument detects committed writes
when the model allows them. The FM-1 hardware results above also recorded stack
exceptions on the overflowing frame.

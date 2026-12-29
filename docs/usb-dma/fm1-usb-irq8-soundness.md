# FM-1 USB0 bulk IN with a shared DMA arena

**28 December 2026** — Both interrupt configurations matched polling byte
for byte. In each, USB0 retired packets during **127 of 128** deliberate
pauses in task polling. This supports a DJFM trial. Safe reuse still
depends on when the controller stops accessing memory.

## What ran

The read-only `usb-irq-stress` image used raw sectors on one FM-1 with one
drive. It ran without playback, BLE or a mounted filesystem. Polling selected
eight different 4 KiB groups, each with 64 distinct packets, and cross-checked
each group against eight single-sector reads. Every measured READ(10) began
with an inverted destination and had an eight-byte EP0 device descriptor
check on either side. The test compared every byte, including the 2 KiB
boundary, and checked destination sentinels and trailing DMA guards.

Each of eight passes re-enumerated for each mode and read 128 groups per
mode. Polling ran first. The IRQ order alternated. SPLIT and SHARE used
the same pump and staging area. Only the EP0 address changed. A final
polling attachment rechecked the eight references.

| Mode | EP0 / EP1 RX | Verified reads | Max µs | IRQ packets | Timer assists | 8 ms progress |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| POLL | CONTROL / INPUT | 1,032 | 18,958 | 0 | 0 | — |
| SPLIT | PROBE_EP0 / INPUT | 1,024 | 18,592 | 65,536 | 0 | 127/128 |
| SHARE | INPUT / INPUT | 1,024 | 19,067 | 65,536 | 0 | 127/128 |

The board reported **PASS 8/8**, 6,169 checked EP0 replies and no detected
corruption or bulk-only reset recovery. The displayed retry count of zero
covers only the final attachment. Each IRQ mode checked 4 MiB of repeated
reads. Maxima include command and status, excluding intentional holds.

During each hold the priority-1 task stayed busy with interrupts enabled.
One retired USB0 packet sufficed for a positive interval. The remaining
interval in each mode could reflect device latency. All three modes used
bounded wake coalescing for measured reads, so its benefit remains unmeasured.

## Conditional soundness claim

Given the premises below, `UsbPort::into_interrupt_storage_host` keeps
CPU and DMA accesses disjoint in space or time, even if safe code cancels
or forgets a read. SHARE avoids SPLIT's extra 2 KiB allocation. Both
copy bulk data twice.

Let R (`INPUT`, 2,048 bytes), S (`CONTROL`, 4,096 bytes) and T (`OUTPUT`,
68 bytes) be disjoint, permanent, 32-byte-aligned allocations. D is the
caller's separate destination. In SHARE, EP0 TX, EP0 RX and EP1 RX use
only R. EP1 TX reads only T. **DMA never targets S or D.**

**Hardware premises of the unsafe constructor.** The controller honors the
map installed under reset. The full RX footprint, including rejected packets
and trailers, fits R. An idle endpoint stays silent. For consecutive uses
of an arena A, including endpoint changes and terminal errors, require

`retire(p, A) ≺ first conflicting CPU or DMA access(q, A)`.

Here `≺` means completed before. Retirement includes the last TX read or
RX write. CPU preparation is exclusive until publication. Fresh, clean ready
status followed by SSYNC gives CPU0 exclusive RX access until release.
Release and reissue invalidate stale ready state. Reset drains prior commands,
DMA and completions before reuse, including when polling's EP0 becomes S.
Interrupt masking, timeout and fences alone cannot establish retirement.

**Software invariants.** One CPU0 owner lends one controller. A bulk read
excludes EP0 even while a completed batch awaits collection. The task, IRQ 9
and TIMER5 serialize pump access with the CPU0 critical section. No other
core or handler may touch the indexed USB registers.

1. The pump moves `Idle → Armed → Done(result) → Idle`. At most one packet
   is outstanding. A batch starts with `used = 0` and `0 < limit ≤ 4096`.
   A fresh completion with `0 ≤ n ≤ 64` and checked `used + n ≤ limit`
   permits a volatile copy from
   `R[..n]` to `S[used..used+n]`. Only successful release advances `used`.
   Only a full packet with space remaining can start the next packet.
2. Thus `0 ≤ used ≤ limit` and `S[..used]` contains only released packets.
   In `Done`, only the task drains that prefix to D, one packet per critical
   section. A full eight-sector data phase is one batch. Neither interrupt
   receives D.
3. Cancellation revokes service and detaches. Indeterminate errors require
   reset before reuse. Discard a failed read even if a prefix reached D.
   The host tracks `Idle → Lent → Reading → Lent → Idle` outside the future.
   Forgetting an active IN request or port scope leaves a loan outstanding.
   The next host borrow, role change or drop detaches and panics. Forgetting
   the whole owner retains the claim. Memory safety does not depend on
   running a future's destructor or catching abandonment immediately.

**Progress is separate.** Keep TIMER4 running and service the independent
watchdog at least every 10 ms. Coalesce audio command and status polls for
up to 256 local polls or a soft 250 µs, then self-wake. On an armed batch,
repoll immediately with the real IRQ-safe waker. Checking completion and
registering that waker share one lock. A stale snapshot grants no ownership.

Polling can share a systematic error with IRQ. Guards can miss in-range
late DMA. Unplug in either batch, forced stalls, failed resets, drive
replacement and MIDI handoffs still need hardware qualification. Playback
under display load needs a matched eight-sector comparison.

The run below used a 2 KiB S and two batches per READ. The 4 KiB S has not
run on hardware.

*Run reference* — `fm1-rust` base `cc31357`, stress source tree
`b03ae69f4108a5dd1bc73a87224a8a098d69f739`, photographed USB8 result.

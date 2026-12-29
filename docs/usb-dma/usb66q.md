# One queued USB0 read on the FM-1

**Experimental.** USB66Q joins two [C66 reads](usb66.md) on one controller
loan. Each READ(10) still has its own 31-byte command block wrapper (CBW),
64 full data packets and a 13-byte command status wrapper (CSW). At most
one command is outstanding on the wire. The successor has a known physical
address before submission of the first command. USB0 or the watchdog can
start it immediately after accepting the first CSW. No task poll, decode
step or full-page copy is required at that boundary.

[substatica's FLUTTER](https://github.com/substatica/flutter-fm1/blob/27bcdef17658a3ef5937696aa4f95e86138a74bf/docs/DESIGN.md#L481-L511)
is prior art for whole-command interrupts and measurement of the remaining
gap on this board. The Rust driver retains its private DMA arenas. The
experiment measures the additional benefit of moving the next submission.

## Why finish an unwanted read

On the test stick, hard teardown near the first retired CBW was followed
by a control IN timeout at CSR 0x20 on the next enumeration. USB66R
captured address zero, GET_DESCRIPTOR(Device), eight bytes. This identifies
where recovery stopped. It cannot distinguish a controller, bus or device
cause, or establish that a DMA overrun occurred.

The subsequent **USB66F** hardware photo reported 512 discards, 512 good
following reads, 67/67 retirement positions and 248 exact observations at
prefix one. WD and RET were zero, EP0 was 530, and both the guards and
final polling reread passed. The displayed finish times were 3,173 µs
mean and 4,481 µs maximum. That supports finishing already issued reads on
this attachment. USB66F tested one command per loan. USB66Q changes both
ownership and submission timing and needs its own hardware run.

## State and invariants

Let R be the permanent 2 KiB INPUT region, T the permanent 68-byte
EP1 TX payload, S the existing 4 KiB CONTROL region, V the evicted 4 KiB
cache page, and K an optional exact LBA owned by the current port.
Let A and B denote commands with tags t and t+1. Check both inclusive
ends and reserve two tag values without wrap. The Drive wrapper also
checks both extents against capacity. Use this on a read-only mount.

1. **Exclusive hardware ownership.** One CPU0 controller is removed from
   the port until completion. No concurrent BOT, EP0 or role switch can
   acquire it. In IRQ mode R serves EP0 and EP1 RX in turn. EP1 TX uses
   T. Neither V nor S is published to DMA on this attachment. Polling
   can use S's first 2 KiB for EP0 on a different attachment after reset.
2. **Exclusive CPU ownership.** Invalidate V's old tag first. Move the
   unique `&'static mut [[u8; 512]; 8]` out of `CachePage` into the
   serialized pump. Either the slot or the pump owns the page, never both.
   The driver holds no pointer into a caller future. The other cache run
   remains independent. No extra payload array is needed.
3. **Write footprint.** For leg A with k retired data packets, 0 ≤ k < 64,
   a fresh, clean 64-byte RX completion permits a volatile copy after SSYNC
   from R to V[64k..64(k+1)]. On B the destination is S at the same
   offset. Only successful release advances k. CSW bytes go to a distinct
   field. Raw storage is scratch, including partial bytes on failure.
4. **Chain gate.** The CSW must retire cleanly with the receive source
   masked. Valid(t) requires the Received state, exactly 4,096 data bytes,
   the USBS signature, the matching tag, zero residue and passed status.
   Within one CPU0 critical section, only Valid(t) on A with V present
   and interest still live permits the one B submission attempt. No
   observer sees an idle controller between legs. A failed or ambiguous
   submission poisons the attachment. Never retry it on that loan.
5. **Publication.** Taking V from the pump under the lock ends IRQ access
   before any task callback. The callback runs once at most, outside the
   lock. It can run during B or after B has finished. A later failure
   cannot undo that first delivery. If B fails before the first poll
   observes A's success, the callback is suppressed too. K is created
   only when the task reaps two validated reads, A was delivered and
   interest is still live. An exact hit consumes K before draining S in
   64-byte critical sections. A mismatch leaves both key and output alone.
   Another controller loan, explicit discard or loss of the port revokes K.
6. **Notification.** Each poll either sees the transition or registers
   a waiter under the same lock. The transition extracts that waiter.
   Wakes may coalesce. If the task reaps A early it registers again for
   B. If it wakes late it can reap both in one poll. Wakers and the
   callback are invoked outside the pump borrow.

| Interest withdrawn | Required result on a healthy transport |
| --- | --- |
| While A owns the pipe | Finish and check A, suppress B, no callback or key |
| B launched, A still unclaimed | Finish and check B, discard both results |
| After A delivery, before B is reaped | Preserve A delivery, finish and check B, no key |
| After B is cached | Drop K, no I/O |

Keep polling the owning future after `Port::discard_queued()`. In particular,
withdrawal does **not** immediately return V. Only a successful callback
authorizes publication. Use a bounded outer deadline. Transport failure,
unplug, timeout or dropping an active owner requires hard teardown and
discarding the connection. On drop the return guard revokes any remaining
IRQ access before returning scratch storage. Forgetting the owner can
strand V and leaves the host's loan marker set. Reuse detaches and panics.
Memory safety does not require running the destructor or detecting the
leak promptly. The external peripheral has no address for V.

## What the proofs cover

The Kani harnesses in `fm1/src/usb_host/controller/irq/queue/proofs.rs`
exercise production transitions. They compose separate obligations rather
than unrolling a complete machine with a USB device and an executor.

| Harness group | Quantified cases or construction |
| --- | --- |
| Ranges, reservation | 32-bit LBA and tag endpoints, two concrete exclusive pages, invalidated reservations |
| Packet routing | Symbolic packet and byte witness with a marked copy, plus real volatile copies at offsets 0 and 4032 with poison and a neighboring byte |
| Boundary | Arbitrary 13 status bytes, byte count, leg, interest, tag and wrapping timer. Check the emitted CBW and submission count |
| Service | USB0 or timer first, waiter present or absent, failure at release, mask or next submission including an ambiguous TX write, invalid status and late service |
| Task | Real paired future polled before or after B, withdrawal on either side of the commits, real drop or forget at a symbolic retired prefix 0 through 132 |
| Port | In the instrumented build, exercise stale and wrong LBAs, intervening I/O and single-use promotion. Native replays check the public future through key creation and consumption |

The task harnesses construct legal packet prefixes and summarize successful
retirement. The packet and status harnesses check those transitions
separately. The two USB66F checks retain the pending control IN model and
the discard status requirement. The CI commands in `.github/workflows/fm1.yml`
pin Kani 0.68.0. To reproduce, run from the BSP root with Kani installed.

```sh
cargo kani -p fm1 --lib --features usb-host-queue -Z stubbing \
  --output-format terse -j 2 -Z unstable-options --harness-timeout 460 \
  --harness usb_host::controller::irq:: --cbmc-args --max-field-sensitivity-array-size 4
for group in irq_q_ irq_fd_; do
  cargo kani -p fm1 --lib --features usb-host-queue,usb-command-bench \
    -Z stubbing --output-format terse -j 2 -Z unstable-options --harness-timeout 460 \
    --harness "$group" --cbmc-args --max-field-sensitivity-array-size 4
done
cargo test --locked -p fm1 --lib --features usb-host-queue,usb-command-bench,usb-embassy irq_queued
```

The checks assume a single CPU0 owner, serialized non-overlapping critical
sections, initialized static storage and the [existing hardware contract](usb66.md).
MMIO, clocks, interrupts and some copy operations are stubbed per harness.
The checks do not establish DMA bounds or ordering, reset drainage, executor
fairness, stack safety, pi32v2 code generation, device timing or FAT semantics.
Actual progress requires working interrupts or watchdog, advancing clocks
and a task that eventually runs. No test here guarantees hot-unplug recovery.

## USB66Q bench

Build with `./fm1/scripts/build-example.sh usb-queue-stress` using the
project's pi32v2 tools. Use a qualified black FM-1 and the same powered,
expendable stick with varied data. Leave it connected. Tap SEL at READY.
The bench reads only. It obtains polling references, cross-checks them
against single sectors and performs a final polling reread.

* 128 pairs with the owner held after the initial poll until both CSWs
  retire. Each pair also has a preplanned C66 two-read control with no
  comparison, LCD update or control transfer between the reads.
* 64 withdrawals from inside the first delivery callback. B may already
  be complete. Its result must still be revocable.
* Four passes over all 133 withdrawal targets. Count a prefix as covered
  only if the samples bracketing the decision agree. Retire A alone when
  suppressed, otherwise retire through B. Verify the victim, unclaimed
  destination, next read, descriptor, guards and stale key rejection.

PASS requires 724 successful trials, 532 sweep withdrawals, 128 held
pairs, 64 late withdrawals, 133/133 observed coverage and zero WD and RET.
CHECK indicates incomplete clean coverage or assists/retries. STOP preserves
the failing stage. Photograph the result and tap SEL for the log. Hold
PLAY for two seconds to return to M-Flasher.

The log compares C66 and IRQ mean and maximum gaps in microseconds from
first CSW release to the second CBW submission timestamp. Both requests
are already wanted. The control includes the old task drain. The comparison
therefore measures the difference in scheduling **and** copying between
these paths. It excludes drive service after submission and cannot predict
two-deck playback gains. Test HOME, SELECT, FX and ordinary playback separately.

## Hardware results from the pre-release build

Two drives, including an older 32 GB unit, completed 724 trials each.
Both runs covered all 133 observed positions, withdrew interest 532
times, passed 724 follow-up reads and reported zero watchdog assists
and retries. Both passed the guard, data and final polling checks.

| Drive | Task gap, mean / max | IRQ gap, mean / max | Finish after withdrawal, mean / max |
| --- | ---: | ---: | ---: |
| First | 147 / 177 µs | 7 / 10 µs | 2,102 / 4,505 µs |
| Older 32 GB | 150 / 198 µs | 7 / 10 µs | 2,082 / 5,080 µs |

The gap is between two commands already requested by the test. This
does not predict a playback speedup or bound the worst-case latency.
Both runs reported zero races at the submission boundary. The hardware
and Kani checks cover different cases. Neither establishes the DMA
bounds or proves that an unplugged or faulty drive will recover.

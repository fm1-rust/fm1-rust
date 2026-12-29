# USB0 whole-command reads on the black FM-1

**Experimental, 28 December 2026.** C66 moves the two Bulk-Only Transport
(BOT) transitions into the same USB0 handler as the payload. D64 is the
4 KiB staging control, with Embassy still driving both wrappers. Both
permit one command at a time. This experiment measures whether removing
those two scheduling boundaries helps. The earlier
[shared-address run](fm1-usb-irq8-soundness.md) used two 2 KiB batches.
It does not qualify either of these new paths.

Substatica's FLUTTER is prior art on this board. See its
[measurements](https://github.com/substatica/flutter-fm1/blob/27bcdef17658a3ef5937696aa4f95e86138a74bf/docs/DESIGN.md#L468-L511)
and [USB0 state machine](https://github.com/substatica/flutter-fm1/blob/27bcdef17658a3ef5937696aa4f95e86138a74bf/patches/bsp/0001-usb-host-msc.patch#L450-L508).
Their foreground-to-IRQ comparison moved the whole transfer. It cannot
predict the incremental benefit over D64. Wrapper layout follows the
[USB Mass Storage BOT specification](https://www.usb.org/sites/default/files/usbmassbulk_10.pdf),
sections 5.1 and 5.2. The implementation here is deliberately narrower.

## What may run without Service

Enable `fm1-fat32/usb-command` and call `Drive::read_eight_irq` with a
full eight-sector array. The task checks the LUN 0 extent and obtains
the configured controller. It fills the 31-byte READ(10) command block
wrapper (CBW), submits it and waits. USB0 can retire the CBW, request
and release all 64 payload packets, then request and release the 13-byte
command status wrapper (CSW). An independent TIMER5 tick may service a
missed completion. The task checks status, drains staging and starts any
next command. This removes the two in-command task handoffs. It leaves
a gap between commands. Enumeration, shorter reads and drive setup
continue through Embassy.

## Invariants and transitions

Let R be the 2,048-byte INPUT arena, T the 68-byte OUTPUT allocation,
S the 4,096-byte CONTROL allocation, C the 13-byte private status array,
and D the task's borrowed 4,096-byte destination. R, T, S and C have
static storage duration. The DMA map is fixed under reset. In IRQ mode
only R is published for EP0 and bulk RX, and T for bulk TX. A polling
attachment can instead publish the first 2 KiB of S for EP0. No IRQ
attachment publishes S or C. Neither DMA nor the interrupt state holds
an address into D. The payload is copied twice.

The exclusive USB0 claim outlives the connection. One controller is
removed from the port for the entire operation. The two bulk pipes must
match the same nonzero device address. INDEX remains 1. No control,
second bulk transfer or role change can use that controller concurrently.
A CPU0 critical section serializes task, USB0 and TIMER5 access to the
pump. It does not stop DMA. Waker cloning, release and invocation occur
outside the pump borrow.

| State | Allowed effect on a clean completion |
| --- | --- |
| Idle | After checking idle CSRs, publish the read-only CBW in T and arm TX. No caller address reaches a bus register. |
| CBW | Require TxPktRdy and FIFONotEmpty both clear, with no terminal error. Disable TX notification, check RX idle, then arm the first IN. |
| Data(k), 0 ≤ k < 64 | Require fresh clean RX ready, request clear and count 64. After SSYNC copy R[0..64] to S[64k..64k+64]. Release the packet before advancing the prefix or crediting its counter. At k = 63 request status, otherwise request the next data packet. |
| CSW | Require exactly 4,096 retired bytes and one clean 13-byte reply. Copy the reply to C, release it and close the gate. No payload slot is reused for status. |
| Done | A late handler is inert. A registered waiter is extracted once. A poll racing completion sees Done or installs the waiter under the same lock. |
| Return | Only the task can check the terminal result and publish S to D. Require Received, 4,096 bytes, USBS, the submitted tag, zero residue and status zero. Copy in 64-byte critical sections without awaiting. Return the controller only on success. |

An IRQ cause alone grants no ownership. Only one packet can retire per
service call. A retry reuses the same packet with a declining budget
and its original deadline. Each new token has a 500 ms deadline. A tick
checks after 8 ms without progress. Given continuing ticks, a ticking
TIMER4, bounded register access and a still-pending packet, the first
check at or after expiry ends the wait. A clean completion can win the
race with expiry. These are per-packet properties. Task dispatch,
whole-command latency and progress with clocks stopped have no such
bound.

A protocol fault, failed release or failed setup prevents publication.
Discard the connection after a failed or cancelled command. Do not
continue from a partial transfer. An ordinary drop revokes the pump
and detaches before reuse. If a future is forgotten, hardware may
continue operating on permanent storage. Safe Rust may immediately
reuse D. The independent read marker remains outstanding even after
Done. Leaving a live scope revokes access. Reuse, release or role
change through an abandoned host detaches and panics. The firmware
panic path must be terminal. Forgetting the whole owner strands the
exclusive claim. Memory safety cannot rely on any destructor running.

## Verification boundary

Run from the fm1-rust root with Kani 0.68.0 and CBMC 6.11.0.

```sh
cargo kani -p fm1 --lib --features usb-host-command -Z stubbing \
  --output-format terse -j 1 -Z unstable-options --harness-timeout 180 \
  --harness irq_ --cbmc-args --max-field-sensitivity-array-size 4
cargo test --locked -p fm1 --lib --features usb-command-bench,usb-embassy -- usb_host::controller::irq
cargo test --locked -p fm1-fat32 --features usb66-bench --example usb66-stress
MIRIFLAGS="-Zmiri-strict-provenance" cargo +nightly miri test --locked -p fm1 --lib \
  --features usb-command-bench,usb-embassy -- usb_host::controller::irq::tests::whole
MIRIFLAGS="-Zmiri-strict-provenance -Zmiri-ignore-leaks" cargo +nightly miri test --locked -p fm1 --lib \
  --features usb-command-bench,usb-embassy -- --ignored forgotten_request_or_outer_scope
```

The [proofs](../../fm1/src/usb_host/controller/irq/command/proofs.rs)
compose single steps. They use real pump code, symbolic register
observations, explicit event orders and stubs for device effects. The
prefix induction checks every data position for one transition. The
lifecycle harness starts the controller future, substitutes any legal
retired prefix from 0 through 66 and exercises cancellation or forgetting
and subsequent revocation. It does not enumerate all histories. The
final 4 KiB drain is represented by an observed copy effect there.
Separate proofs check actual TX stores, RX destinations, oversized
counts and both accepted volatile copy lengths against poisoned
boundaries. The copy harnesses use an unwind limit of 68 to cover the
66-byte guard comparison. They assume initialized, stable input. Native
and Miri register replays exercise the real data path, including a
forgotten read completing after the destination was repurposed.

Kani treats atomics sequentially. The model assumes working exclusion
on CPU0 and a well-behaved interrupt-safe waker. It cannot prove the
silicon memory map, barriers, endpoint retirement, lack of late DMA,
interrupt delivery, timer rate, stack sufficiency or executor fairness.
The USB0 constructor remains unsafe. In particular a clean TX result
must retire all reads of T, RX ready plus SSYNC must grant stable bytes
until release, reissue must clear stale ready state and reset must
drain all transactions before remapping S. An inactive endpoint must
make no access. A successful bench run is evidence for the tested
board and drive only.

## USB66 on the bench

Build with `./fm1/scripts/build-example.sh usb66-stress`. Keep a known
working image for recovery. Installing the app-only
`target/firmware/usb66-stress.fwsc` through M-Flasher replaces the
installed application. Use a qualified black FM-1, externally powered
OTG and one expendable drive with varied data, for example several
large audio files. Use no hub. Leave the same drive connected throughout.
The bench reads raw sectors without mounting a filesystem or requesting
a write. Press SEL once at READY. Photograph the result. After PASS
or CHECK, tap SEL again to see the timings, then photograph that page.
SEL toggles between both pages. Hold PLAY for two seconds to return
to M-Flasher.

1. Polling finds eight different 4 KiB groups with 64 distinct packets
   apiece and checks each against eight individual sectors. If this fails
   with “Need varied data on drive”, use a fuller stick. A common-mode
   error in all reference reads is still possible.
2. Eight passes alternate the order of D64 and C66. Each mode runs
   1,024 measured reads as 512 pairs, comparing every byte after each
   pair. EP0 descriptor checks bracket each pair. Separate attachment
   cycles exercise reset and the shared RX address.
3. In 128 additional C66 trials the task polls the read once, then
   withholds every subsequent poll until the pump stops or a 250 ms
   limit or spin bound is reached. The trial requires packet accounting
   and a complete CSW. TIMER5 remains live. In four other trials the
   bench suppresses USB0 delivery at CBW, data packets 32 and 64, then
   CSW, one at a time. Only real ready status can earn watchdog credit.
4. Drop attempts target 0, 1, 32, 33, 34, 64, 65 and 66 retired packets,
   including the CBW. Each checks the poisoned destination, reuses it
   with a different pattern, waits 20 ms, reattaches in polling mode and
   rereads the block. A last pass rechecks references and all retired
   destinations. A racing IRQ may overshoot a cut. Only exact hits count
   toward EXACT. The deliberate leak test runs on the host.
5. The bench checks destination guards and trailing guards on INPUT
   and CONTROL. In polling mode it also checks the 2 KiB boundary of
   CONTROL. Guard checks do not detect an out-of-range device read or
   every transient write.

**PASS** requires both rows at 1024, IRQ ONLY 128/128, MASK 4/4, DROP
and EXACT 8/8, zero unexpected WD, zero reported retries and no hard
failure. **CHECK** preserves incomplete coverage, watchdog help or a
retry. **STOP** records the first failed check or transport error.
Capture the whole screen, including mode, LBA, stage and retired count.
Do not interpret a protocol error as proof of memory corruption.

US/R is mean elapsed microseconds per read in the timed pairs. GAP and
MAX are mean and maximum microseconds from the first observed CSW release
to the second submission just before TxPktRdy. Both requests and buffers
are ready beforehand. No LCD update, decode or data comparison intervenes.
D64 observes CSW on the task after draining. C66 observes it in the handler
before task dispatch, validation and draining. A larger C66 GAP can coexist
with a smaller US/R. Neither measures bus idle on the wire. C66 MAX is the
longest submission-to-CSW interval in the no-repoll trials. WD includes
unexpected timer assists in measured and challenge commands. Deliberate
assists that match the requested mask are excluded.

The second page uses the [FLUTTER wait thresholds](https://github.com/substatica/flutter-fm1/blob/27bcdef17658a3ef5937696aa4f95e86138a74bf/patches/bsp/0001-usb-host-msc.patch#L408-L417).
Each column contains 65,536 timed **payload** packets. Wrappers, no-repoll
holds and deliberate fault trials are excluded. The exclusive upper limits
in microseconds are 60, 80, 100, 150, 300, 1000 and 3000. The last row
includes every packet at or above 3 ms. Each timer starts just after the
IN request register write. It stops at the sample before the successful
CSR read. A release must succeed for the packet to count. This includes
the stick, bus, retries and time until CPU0 services the completion. It
cannot isolate interrupt latency without an independent ready timestamp.
Recording the sample adds some work before rearm in both bench modes.

The three gold rows show means in microseconds per timed read. CBW-DATA
runs from CBW submission to issuing the first payload request. DATA-CSW
runs from last data release to issuing the status request, including the
D64 handoff and drain. DONE-TASK runs from terminal pump service to the
waiter's observation. Done occurs after the payload for D64 and after
status for C66. These windows overlap other measurements. Compare them
individually. Adding them would double-count time.

If C66 trims DATA-CSW while total US/R stays flat, check whether work moved
into GAP. A new CBW can only start after the previous CSW has been checked.
No second request queue or second destination is introduced here. A
queue would need its own ownership and invalidation design for cancellation,
disconnect, seek and media replacement. A large GAP on a saturated bench
is a reason to measure actual outstanding demand in DJFM before adding it.

Next, qualify actual playback separately with the same drive and musical
passage, both decks, HOME closed and open, SELECT and FX. Compare BUF and
XR deltas, minimum reserve, retries and throughput. Keep D64 as the control
until a repeatable benefit and clean fault behavior justify switching.

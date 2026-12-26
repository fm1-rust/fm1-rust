# FM-1 AES-CCM check

Compare software AES-128 with the WL82 block engine in the same
RustCrypto `ccm` implementation. This CPU0 diagnostic uses public test
data. It starts neither the radio nor CPU1 and needs no other device.

## Run on the FM-1

With the repository's pi32v2 `RUSTC` and `PI32V2_BIN` set, run
`./tools/ccm-check/build.sh` from the repository root. Load the app-only
`tools/ccm-check/target/firmware/ccm-check.fwsc` in M-Flasher. As with
other examples, `FM1_OUT` overrides the output directory.

1. Boot normally and tap PLAY once at **PLAY to run**.
2. Wait for **PASS** or **CHECK FAILED**. Record the whole screen. On
   failure, include the stage, payload size, reason, and control word.
   Zero is a placeholder for errors without a register snapshot.
3. Tap PLAY again to enter M-Flasher. Reset before another run.

## Reading the table

Each row gives payload bytes, then software and hardware times for TX
(seal) and RX (open and verify). Each cell is the largest of 16 elapsed
TIMER4 counts divided by 24 and rounded up to whole microseconds.
`OVFL` means more than 9,999 microseconds. The samples include interrupts
and exclude copying fixtures, checking outputs, and drawing the screen.
They describe this run and do not establish a worst-case bound.

SW reuses an expanded key. HW includes key preparation once per packet,
bounded polling, and one read per result word. Both paths authenticate
one header byte, use a 13-byte nonce, and produce a four-byte tag. For
a nonempty payload of n bytes, CCM uses one AES block for the initial
formatting block, one for the header, and one for the tag mask. Each
started 16-byte payload block adds one authentication block and one
counter block. That gives 3 + 2 x ceil(n / 16) calls, from 5 at one byte
to 35 at 251 bytes. Opening uses only forward AES as well.

## What PASS covers

- Both paths match the public START_ENC_RSP1 and LL_DATA2 examples in
  [Core 6.1, Vol 6, Part C, section 1.2][samples]. Both reject a changed
  tag and clear the scratch plaintext.
- Before timing, every length from 1 through 251 runs with each direction
  bit. Each timed trial also requires matching ciphertext and tags and
  exact recovery of the input through each path.
- A stale completion or a command that reaches 1 ms or the poll limit
  stops the run. RustCrypto's block interface cannot return an error.
  If a block fails, the private adapter uses software for the rest of
  that packet and records the fault. The diagnostic rejects the result
  and never reports a software recovery as a hardware measurement.

The tool's separate Cargo workspace selects the local HAL and PAC for
both the BSP and the application. The current BSP claims the peripherals
and drops the unused AES handle at boot. This specific image reclaims
only that handle once. Revisit this assumption if the BSP starts using
AES. The driver makes no promise about hardware key erasure on drop.

Run `cargo test --locked --manifest-path tools/ccm-check/Cargo.toml`
for the host register model. It uses software AES to model the ports.
Only a board run exercises the peripheral and measures its latency.

[samples]: https://www.bluetooth.com/wp-content/uploads/Files/Specification/HTML/Core-61/out/en/low-energy-controller/sample-data.html

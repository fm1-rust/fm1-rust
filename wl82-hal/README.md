# wl82-hal

[![crates.io][crate-badge]][crate]
[![docs.rs][docs-badge]][docs]
[![Build status][ci-badge]][ci]
[![Project Chat][chat-image]][chat-link]

Allocation-free `no_std` drivers for the JieLi WL82 (AC791N). A driver
takes an owned [PAC][pac] handle. The board support package
chooses the peripheral and configures clocks, pins, and interrupt routing.
On other architectures, use the `simulated` constructors with a register
model to test driver logic without accessing the device.

## AES-128

Give [`aes::Aes128`] the PAC's AES handle, a free-running counter, and
a timeout in counter ticks. The board must leave the engine idle and
clocked. Prepare one key for the whole operation. The returned handle
borrows the engine, so another caller cannot change its key between blocks.

```rust
use core::num::NonZeroU32;
use wl82_hal::aes::{Aes128, Error};

fn forward_blocks(
    port: wl82_pac::Aes, now: fn() -> u32, timeout: NonZeroU32,
    key: &[u8; 16], blocks: &mut [[u8; 16]],
) -> Result<(), Error> {
    let mut aes = Aes128::new(port, now, timeout);
    let mut prepared = aes.prepare(key)?;
    for block in blocks {
        *block = prepared.encrypt(block)?;
    }
    Ok(())
}
```

This primitive computes the forward AES permutation in conventional
byte order. Use an authenticated mode for messages. The standalone
[`ccm-check` diagnostic][ccm-check] exercises RustCrypto CCM in both
directions with public test data. The HAL has no cipher dependency.

Stale completion flags and timeouts leave the handle faulted until reset.
Discard the entire operation on failure, including earlier outputs.
Dropping the handle does not erase the hardware key.

[ccm-check]: https://github.com/fm1-rust/fm1-rust/tree/main/tools/ccm-check

## GPIO

Split a PAC bank once. Each line can move independently and stays on
the core that split the bank. PA through PH each have 16 logical indices.
Check the package and board wiring before assigning a line. Some indices
may be unconnected or share a pad.

For example, given PA4 already configured as an output and PA6 as an
input, pass the lines to separate `embedded-hal` drivers.

```rust
use wl82_hal::gpio::{Input, InterruptMask, Output, Pins};
use wl82_pac::Pa;

fn split<M: InterruptMask>(pa: Pa) -> (Output<Pa, 4, M>, Input<Pa, 6, M>) {
    let pins = Pins::<_, M>::new(pa);
    (pins.p4.into_existing_output(), pins.p6.into_existing_input())
}
```

Splitting, assigning a role, and dropping a pin leave the hardware
untouched. The board owns mux selection, pulls, digital input enables,
directions, and idle levels. An input samples IN. A stateful output
reads OUT, even if the voltage on the pad differs.

Implement [`gpio::InterruptMask`] on the board to exclude competing
writers during each read and write of OUT. A toggle also takes just
one masked update. Restore the previous mask after the update. The
[FM-1 implementation][gpio] masks local interrupts
because only CPU0 writes these banks. Other cores and DMA continue to run.

## SPI1 transfers

Configure the clock and pins and deselect the device before starting
SPI1. Keep both handles on the same core. Serialize control register
updates with the interrupt handler.

```rust
use wl82_hal::spi::{Divider, Interrupt, Spi1, Tx};

fn start(port: wl82_pac::Spi1) -> (Tx, Interrupt) {
    Spi1::new(port).start(Divider::Div5)
}
```

The transfer owner clears stale DONE with `prepare` before each byte or
DMA transfer. Pass `true` to request an interrupt. The interrupt handler
calls `Interrupt::mask_if_done` and wakes the waiter if it returns true.
The owner checks `Tx::is_done` and calls `Tx::acknowledge`, which restores
the transmit direction. `Tx::unmask_interrupt` resumes notifications
without losing a completion that arrived while masked.

For separate data lines, call `Tx::set_full_duplex(true)` with SPI1 idle
and the target deselected. Set the peripheral clock divisor with
`Tx::set_clock_divisor`. After a byte sent with `Tx::send_byte` completes,
`Tx::received_byte` reads the response. During receive DMA, SPI1 repeats
the last byte sent by the CPU. Send the device's idle byte first.

Only the board knows which memory is available to DMA and how to
publish it. Both `Tx::start_dma` and `Tx::start_receive_dma` are unsafe.
Keep a transmit source immutable and a receive destination exclusively
reserved for DMA until a fresh DONE establishes completion. Synchronize
device writes before reading a received buffer. The [FM-1 display][display]
keeps a dedicated SRAM strip reserved after a timeout, even if a late
interrupt arrives.

## UART1 receive DMA

On the FM-1 use `board.trs_midi.into_rx()`. The board owns PH8, the
48 MHz clock selection, and a permanent 256-byte SRAM ring.

For another board, consume the UART1 claim, call `Uart1::prepare`, and
configure the clock and input routing. Implement [`uart::RxSync`] for
the local interrupt mask and CSYNC. The unsafe [`uart::Uart1::into_rx`]
call takes the baud divider, timeout in clock cycles, exclusive ring
range, and watermark in bytes. The ring must remain reserved even if
the reader is forgotten. [`uart::Rx::restart`] reuses those same bounds.

The receiver polls threshold and timeout flags. Both the count latch
and acknowledgement commands enable DMA, so only an armed receiver
can call [`uart::Rx::capture`]. The resulting [`uart::Batch`] reports
a wrapping 16-bit byte count. DMA can continue while the CPU reads.
The [FM-1 driver][trs] stages a copy and checks the
backlog again before publishing it to the caller.

## ALNK0 stereo transmit

On the FM-1 use `board.audio.into_stream_with_frames::<128>()`. Each
half holds 128 stereo frames, or 256 aligned 32-bit words. The
[audio driver][audio] checks the PLL and RUN, fills both
halves with silence, and sequences the codec pins and settling delays.
It keeps the entire allocation reserved until reset.

For another board, pass an owned PAC handle to [`alnk::Alnk0::new`].
The unsafe [`alnk::Alnk0::into_tx`] operation programs channel 3 for
24-bit stereo output. Supply the address of two contiguous halves,
the word count for **one** half, a handler for the [`alnk::Setup`]
steps, and the CPU's CSYNC barrier. Call [`alnk::Tx::request_stop`]
on shutdown. A stop request alone cannot establish that the final
read has completed.

[`alnk::Tx::take_boundary`] acknowledges all observed channels and
reports only channel 3. It takes a timestamp immediately before
sampling the active half. Check [`alnk::Tx::advanced`] before and after
copying. A new pending flag can reveal a full turn even if the active
half looks unchanged. The snapshot grants no borrow of the other half.

## TIMER2

On the FM-1, let the BSP claim the peripherals. Move
`board.timer2.into_alarm()` into the [RTICX deadline clock][deadline].
TIMER4 keeps time while TIMER2 wakes the next pending task. Moving
`board.timers` to a different task leaves TIMER2 available.

Other boards can construct an alarm from their TIMER2 handle. With a
24 MHz crystal, 250 microseconds corresponds to 6,000 cycles. Arrange
for exclusive access from the interrupt handler before enabling IRQ 6.

```rust
use wl82_hal::timer::{Alarm, Timer2};

fn start(timer: wl82_pac::Timer2) -> Alarm {
    let mut alarm = Timer2::new(timer).into_alarm();
    alarm.arm_after(6_000);
    alarm
}

fn on_interrupt(alarm: &mut Alarm) {
    alarm.cancel();
}
```

Constructing or dropping an unused `Timer2` leaves its registers alone.
Conversion to an alarm stops the timer and clears a retained interrupt.
Each arm stops and acknowledges the previous count, clears CNT, writes
the requested PRD (at least one), and starts the crystal counter. TIMER2
repeats until cancelled. Dropping the alarm stops it and acknowledges
the interrupt. Neither drop returns the PAC claim.

The [timer register notes][timer-notes] give
the SDK sources for the register layout and interrupt acknowledgement.

## TIMER4 and TIMER5

TIMER4 counts crystal cycles up to `u32::MAX` and then wraps. At 24 MHz
that takes about 179 seconds. Use wrapping subtraction to measure an
interval shorter than one wrap. Dropping the handle leaves the clock
running for the board's other readers.

TIMER5 divides the crystal by four. With a 24 MHz crystal the counter runs
at 6 MHz. A 100 Hz tick takes 60,000 counts and a 10 kHz panel column
takes 600. Supply the number of counts to `prepare_periodic`. The driver
writes one less to PRD because the count includes zero.

```rust
use core::num::NonZeroU32;
use wl82_hal::timer::{Timer4, Timer5};

fn clocks(counter: wl82_pac::Timer4, periodic: wl82_pac::Timer5) -> (Timer4, Timer5) {
    let clock = Timer4::start(counter);
    let mut tick = Timer5::new(periodic);
    let counts = NonZeroU32::new(60_000).unwrap();
    tick.prepare_periodic(counts).start();
    (clock, tick)
}

fn on_interrupt(tick: &mut Timer5) {
    tick.acknowledge();
}
```

Mask IRQ 63 during setup. Preparation stops TIMER5, clears a pending
event, and loads the new count. Initialize any software divider before
calling `start`. Abandoning preparation leaves TIMER5 stopped. Once it
is running, dropping the driver leaves TIMER5 running. Call `stop` to
disable it and acknowledge the last event.

## Checks

```sh
cargo test --locked -p wl82-hal
cargo test --locked -p fm1 --lib timer
cargo test --locked -p fm1 --lib -- selector_ display_pins_leave
cargo test --locked -p fm1 --lib --all-features -- trs_midi::
cargo kani --manifest-path wl82-hal/Cargo.toml --lib --output-format terse
cargo kani -p fm1 --lib -Z stubbing --harness time::proofs::
cargo kani -p fm1 --lib -Z stubbing --harness spi1_ --harness dma_poll_order
cargo kani -p fm1 --lib -Z stubbing --harness uart_
cargo kani -p fm1 --lib --features audio -Z stubbing --harness alnk0_
```

Kani checks the TIMER2 arm and cancellation sequence for every 32-bit
delay, TIMER4 startup and sampling, and TIMER5 setup and acknowledgement
for every nonzero period. For GPIO, Kani varies the input and latch
words independently and checks that setting or toggling PA4 preserves
every other bit with one masked read and write. The SPI1 checks cover
interrupt masking, address and count order, and DMA lengths up to the
FM-1 strip size. The BSP proofs check the panel divider, clock rollover,
interrupt routing, display startup, and strip reuse. UART1 checks cover
the receive handshake, count wrap, and a preempted ring copy. ALNK0
checks cover pending flags, half selection, refill deadlines, and
coalesced events across TIMER4 rollover.
These checks use a host register model. Test interrupt delivery and
latency with the [timing example][timing].

## License

Licensed under the [MIT License][mit].

### Contribution

Unless you explicitly state otherwise, you license contributions you
intentionally submit to this crate under the [MIT License][mit].

[mit]: https://github.com/fm1-rust/fm1-rust/blob/main/wl82-hal/LICENSE
[crate-badge]: https://img.shields.io/crates/v/wl82-hal?logo=rust
[crate]: https://crates.io/crates/wl82-hal
[docs-badge]: https://docs.rs/wl82-hal/badge.svg
[docs]: https://docs.rs/wl82-hal/
[ci-badge]: https://github.com/fm1-rust/fm1-rust/actions/workflows/wl82-hal.yml/badge.svg?branch=main&event=push
[ci]: https://github.com/fm1-rust/fm1-rust/actions/workflows/wl82-hal.yml
[chat-image]: https://img.shields.io/badge/discord-join_chat-blue.svg
[chat-link]: https://discord.gg/2yUMXqcHpk
[pac]: https://docs.rs/wl82-pac/0.3.1/wl82_pac/
[gpio]: https://github.com/fm1-rust/fm1-rust/blob/main/fm1/src/gpio.rs
[display]: https://github.com/fm1-rust/fm1-rust/blob/main/fm1/src/display.rs
[trs]: https://github.com/fm1-rust/fm1-rust/blob/main/fm1/src/trs_midi.rs
[audio]: https://github.com/fm1-rust/fm1-rust/blob/main/fm1/src/audio.rs
[deadline]: https://github.com/fm1-rust/fm1-rust/blob/main/fm1-rticx/src/time/deadline.rs
[timer-notes]: https://github.com/fm1-rust/fm1-rust/blob/main/wl82-pac/README.md#timers-and-gpio
[timing]: https://github.com/fm1-rust/fm1-rust/blob/main/fm1-rticx/examples/rticx-timing.rs

# wl82-hal

Allocation-free `no_std` drivers for the JieLi WL82 (AC791N). A driver
takes an owned [PAC](../wl82-pac/) handle. The board support package
chooses the peripheral and configures clocks, pins, and interrupt routing.

## TIMER2

On the FM-1, let the BSP claim the peripherals. Move
`board.timer2.into_alarm()` into the [RTICX deadline clock](../fm1-rticx/).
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

The [timer register notes](../wl82-pac/README.md#timers-and-gpio) give
the SDK sources for the register layout and interrupt acknowledgement.

## Checks

```sh
cargo test --locked -p wl82-hal
cargo test --locked -p fm1 --lib timer2
cargo kani -p wl82-hal --lib --output-format terse
```

Kani varies the requested delay over all 32-bit values and checks the
ordered writes for conversion, one arm, cancellation, and drop. The BSP
fixture also models a retained pending bit and rearming a running count.
These checks use a host register model. Test interrupt delivery and
latency with the [timing example](../fm1-rticx/examples/rticx-timing.rs).

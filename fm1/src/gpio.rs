//! FM-1 wiring. Keep multiplexed lines under the scanner's control and
//! hand out fixed digital roles only after the board has set the idle levels.
#![forbid(unsafe_code)]

use crate::registers::*;
#[cfg(feature = "m-card")]
use embedded_hal::digital::OutputPin;
use wl82_hal::gpio::{self, InterruptMask};
use wl82_pac::{Pa, Pb, Pc};

/// Only CPU0 writes these banks. Panel, display, and audio tasks can
/// preempt one another even when their pins have different owners.
#[derive(Debug)]
pub(crate) struct Local;

impl InterruptMask for Local {
    #[inline]
    fn with(update: impl FnOnce()) {
        update_latch(update);
    }
}

// Keep the GPIO transaction separate from SPI1's interrupt mask so the
// controller proof can model just the SPI registers.
#[inline]
pub(crate) fn update_latch(update: impl FnOnce()) {
    with_interrupts_masked(update);
}

type Pins<B> = gpio::Pins<B, Local>;
type Pin<B, const N: u8> = gpio::Pin<B, N, Local>;
type Output<B, const N: u8> = gpio::Output<B, N, Local>;

fn split<B: gpio::Bank>(#[cfg(fm1)] port: B) -> Pins<B> {
    #[cfg(fm1)]
    return Pins::new(port);
    #[cfg(not(fm1))]
    Pins::simulated(read, write)
}

pub(crate) type Data = Output<Pa, 4>;
pub(crate) type Clock = Output<Pa, 3>;
pub(crate) type Latch = Output<Pa, 1>;

pub(crate) fn split_panel(#[cfg(fm1)] port: Pa) -> (Data, Clock, Latch) {
    let pa = split::<Pa>(
        #[cfg(fm1)]
        port,
    );
    // PA2 must stay low for key reads, even in LED-only firmware. Keep
    // the grouped DIE, OUT, DIR sequence before the first selector edge.
    outputs(
        PA,
        pa.p1.mask() | pa.p2.mask() | pa.p3.mask() | pa.p4.mask(),
    );
    (
        pa.p4.into_existing_output(),
        pa.p3.into_existing_output(),
        pa.p1.into_existing_output(),
    )
}

pub(crate) type Headphones = gpio::Input<Pb, 5, Local>;

pub(crate) fn headphones(#[cfg(fm1)] port: Pb) -> Headphones {
    // The bootloader configured PB5. Leave the panel inputs, MASTER pot,
    // and battery sense line on this bank untouched.
    split::<Pb>(
        #[cfg(fm1)]
        port,
    )
    .p5
    .into_existing_input()
}

// Split PC at board startup without changing levels or directions until
// the corresponding driver starts. Only the codec can claim PC0..2 and PC6.
pub(crate) struct PortC {
    pub display: DisplayPins,
    #[cfg(feature = "audio")]
    pub audio: AudioPins,
}

impl PortC {
    pub(crate) fn split(#[cfg(fm1)] port: Pc) -> Self {
        let pc = split::<Pc>(
            #[cfg(fm1)]
            port,
        );
        Self {
            display: DisplayPins {
                cs: pc.p7,
                dc: pc.p8,
                clock: pc.p9,
                data: pc.p10,
            },
            #[cfg(feature = "audio")]
            audio: AudioPins {
                mclk: pc.p0,
                bclk: pc.p1,
                lrck: pc.p2,
                data: pc.p6,
            },
        }
    }
}

#[cfg(feature = "audio")]
#[derive(Debug)]
pub(crate) struct AudioPins {
    pub mclk: Pin<Pc, 0>,
    pub bclk: Pin<Pc, 1>,
    pub lrck: Pin<Pc, 2>,
    pub data: Pin<Pc, 6>,
}

const DC_PIN: u8 = 8;
const CLOCK_PIN: u8 = 9;

#[derive(Debug)]
pub(crate) struct DisplayPins {
    cs: Pin<Pc, 7>,
    dc: Pin<Pc, DC_PIN>,
    clock: Pin<Pc, CLOCK_PIN>,
    data: Pin<Pc, 10>,
}

pub(crate) type ChipSelect = Output<Pc, 7>;
pub(crate) type DataCommand = Output<Pc, DC_PIN>;

impl DisplayPins {
    pub(crate) fn configure(self) -> (ChipSelect, DataCommand) {
        // PC9 and PC10 carry SPI1 clock and data. Deassert CS before
        // changing direction so the panel sees no partial command.
        let cs = self.cs.mask();
        let low = self.dc.mask() | self.data.mask() | self.clock.mask();
        let base = Pc::ptr().addr();
        set(base.wrapping_add(OUT), cs);
        clear(base.wrapping_add(OUT), low);
        clear(base.wrapping_add(DIR), cs | low);
        (
            self.cs.into_existing_output(),
            self.dc.into_existing_output(),
        )
    }
}

/// PC8 and PC9 while a microSD card uses the LCD's SPI1. PC8 is the panel's
/// D/C output and the card's data output. PC9 is the clock for both.
#[cfg(feature = "m-card")]
#[derive(Debug)]
pub(crate) struct CardPins {
    pull_ups: u32,
    pull_downs: u32,
    digital: u32,
    drive: u32,
}

#[cfg(feature = "m-card")]
impl CardPins {
    const CLOCK: u32 = 1 << CLOCK_PIN;
    const DO: u32 = 1 << DC_PIN;

    /// Turn PC8 into an input with its pull-up. Call with the card deselected.
    /// A stronger clock driver raises the highest clock the card reads at.
    pub(crate) fn lend(_dc: &mut DataCommand) -> Self {
        let base = Pc::ptr().addr();
        let saved = |offset: usize, mask| read(base.wrapping_add(offset)) & mask;
        let pins = Self {
            pull_ups: saved(PU, Self::DO),
            pull_downs: saved(PD, Self::DO),
            digital: saved(DIE, Self::DO),
            drive: saved(HD, Self::CLOCK),
        };
        pull_up_inputs(base, Self::DO);
        set(base.wrapping_add(HD), Self::CLOCK);
        pins
    }

    /// Give PC8 back to the panel as an output, idling high.
    pub(crate) fn restore(&self, dc: &mut DataCommand) {
        let base = Pc::ptr().addr();
        modify(base.wrapping_add(HD), Self::CLOCK, self.drive);
        let Ok(()) = dc.set_high();
        clear(base.wrapping_add(DIR), Self::DO);
        modify(base.wrapping_add(PU), Self::DO, self.pull_ups);
        modify(base.wrapping_add(PD), Self::DO, self.pull_downs);
        modify(base.wrapping_add(DIE), Self::DO, self.digital);
    }
}

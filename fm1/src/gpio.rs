//! Board-owned digital pins. Split a port once and only hand out pins
//! whose electrical role stays fixed for the lifetime of the driver.
#![forbid(unsafe_code)]

use crate::{Token, registers::*};
use core::{convert::Infallible, marker::PhantomData};
use embedded_hal::digital::{ErrorType, OutputPin, PinState};
use wl82_pac::{Pa, Pc, Periph, PeripheralSpec, pa::RegisterBlock};

// The bank and bit are part of the type. Only the board wiring below can
// construct a pin. The token keeps access on CPU0 after splitting the PAC.
#[derive(Debug)]
pub(crate) struct Output<Bank, const BIT: u8> {
    _core: Token,
    _bank: PhantomData<fn() -> Bank>,
}

impl<Bank, const BIT: u8> Output<Bank, BIT> {
    const MASK: u32 = 1 << BIT;

    fn new() -> Self {
        Self {
            _core: Token::new(),
            _bank: PhantomData,
        }
    }
}

impl<Bank, const BIT: u8> ErrorType for Output<Bank, BIT> {
    type Error = Infallible;
}

// All WL82 GPIO banks use PA's register layout. A pin owns one bit,
// but the whole OUT word must stay protected against interrupt updates.
impl<P: PeripheralSpec<RB = RegisterBlock>, const BIT: u8> OutputPin for Output<Periph<P>, BIT> {
    fn set_low(&mut self) -> Result<(), Infallible> {
        clear(P::ADDRESS.wrapping_add(OUT), Self::MASK);
        Ok(())
    }

    fn set_high(&mut self) -> Result<(), Infallible> {
        set(P::ADDRESS.wrapping_add(OUT), Self::MASK);
        Ok(())
    }

    fn set_state(&mut self, state: PinState) -> Result<(), Infallible> {
        level(P::ADDRESS.wrapping_add(OUT), Self::MASK, state.into());
        Ok(())
    }
}

pub(crate) type Data = Output<Pa, 4>;
pub(crate) type Clock = Output<Pa, 3>;
pub(crate) type Latch = Output<Pa, 1>;

pub(crate) fn split_panel(#[cfg(fm1)] _port: Pa) -> (Data, Clock, Latch) {
    // Set all three idle levels before enabling the drivers. PA2 must
    // stay low for key reads, including in LED-only firmware. The
    // scanner retains the other PA lines for its multiplexed rows.
    const BACKLIGHT: u32 = 1 << 2;
    outputs(
        Pa::ptr().addr(),
        Data::MASK | Clock::MASK | Latch::MASK | BACKLIGHT,
    );
    (Data::new(), Clock::new(), Latch::new())
}

// The LCD and codec share port C. Split their wiring at board startup,
// leaving the levels and directions untouched until each driver starts.
pub(crate) struct PortC {
    pub display: DisplayPins,
    #[cfg(feature = "audio")]
    pub audio: AudioPins,
}

impl PortC {
    pub(crate) fn split(#[cfg(fm1)] _port: Pc) -> Self {
        Self {
            display: DisplayPins(Token::new()),
            #[cfg(feature = "audio")]
            audio: AudioPins(Token::new()),
        }
    }
}

// PC0, PC1, PC2, and PC6 switch to ALNK0 together.
#[cfg(feature = "audio")]
#[derive(Debug)]
pub(crate) struct AudioPins(Token);

#[derive(Debug)]
pub(crate) struct DisplayPins(Token);

pub(crate) type ChipSelect = Output<Pc, 7>;
pub(crate) type DataCommand = Output<Pc, 8>;

impl DisplayPins {
    pub(crate) fn configure(self) -> (ChipSelect, DataCommand) {
        // PC9 and PC10 carry SPI1 data and clock. Deassert CS before
        // changing direction so the panel sees no partial command.
        const BUS: u32 = (1 << 9) | (1 << 10);
        let base = Pc::ptr().addr();
        set(base.wrapping_add(OUT), ChipSelect::MASK);
        clear(base.wrapping_add(OUT), DataCommand::MASK | BUS);
        clear(
            base.wrapping_add(DIR),
            ChipSelect::MASK | DataCommand::MASK | BUS,
        );
        (ChipSelect::new(), DataCommand::new())
    }
}

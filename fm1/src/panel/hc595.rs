//! Two cascaded 74HC595s driven by three digital outputs.
#![forbid(unsafe_code)]

use embedded_hal::digital::OutputPin;

#[derive(Debug)]
pub(super) struct Hc595<Data, Clock, Latch> {
    pub data: Data,
    pub clock: Clock,
    pub latch: Latch,
}

impl<Data, Clock, Latch> Hc595<Data, Clock, Latch>
where
    Data: OutputPin,
    Clock: OutputPin<Error = Data::Error>,
    Latch: OutputPin<Error = Data::Error>,
{
    // Start with both clocks low. Each rising clock edge samples DATA.
    // Shift the far chip's byte first and update both output registers
    // together after the sixteenth bit. The caller supplies pins with
    // sufficient pulse width (one interrupt-masked GPIO update per edge
    // on the FM-1). OutputPin itself gives no timing guarantee.
    #[inline]
    pub fn write(&mut self, word: u16) -> Result<(), Data::Error> {
        for bit in (0..16).rev() {
            self.data.set_state((word & (1 << bit) != 0).into())?;
            self.clock.set_high()?;
            self.clock.set_low()?;
        }
        self.latch.set_high()?;
        self.latch.set_low()
    }
}

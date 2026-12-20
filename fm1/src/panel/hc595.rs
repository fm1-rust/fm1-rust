//! Two cascaded 74HC595s driven by three digital outputs.
#![forbid(unsafe_code)]

use embedded_hal::digital::OutputPin;

#[derive(Debug)]
pub(super) struct Hc595<Data, Clock, Latch> {
    pub data: Data,
    pub clock: Clock,
    pub latch: Latch,
}

// The selector shifts bit 15 first. Establish DATA for that bit on every
// call, regardless of the previous word. For each following bit i, DATA
// still holds bit i+1. Shifting right aligns those previous bits with the
// next ones, so XOR marks exactly the levels that need to change.
const fn data_writes(word: u16) -> u16 {
    (1 << 15) | (word ^ (word >> 1))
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
        let writes = data_writes(word);
        for bit in (0..16).rev() {
            let mask = 1 << bit;
            if writes & mask != 0 {
                self.data.set_state((word & mask != 0).into())?;
            }
            self.clock.set_high()?;
            self.clock.set_low()?;
        }
        self.latch.set_high()?;
        self.latch.set_low()
    }
}

#[test]
fn every_word_starts_with_a_write_and_changes_data_only_when_needed() {
    for word in 0..=u16::MAX {
        let writes = data_writes(word);
        let mut previous = None;
        for bit in (0..16).rev() {
            let level = word & (1 << bit) != 0;
            assert_eq!(writes & (1 << bit) != 0, previous != Some(level));
            previous = Some(level);
        }
    }
}

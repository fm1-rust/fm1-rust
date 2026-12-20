//! Host fixture for the chip entry points and registers touched by board startup.
//! Tests drive interrupt deliveries and SPI completions explicitly.
extern crate std;
use self::std::{
    collections::{BTreeMap, VecDeque},
    vec::Vec,
};
use super::*;
use core::cell::RefCell;
use embedded_hal::digital::{InputPin, OutputPin, StatefulOutputPin};
use registers::*;

#[derive(Default)]
pub(crate) struct Chip {
    regs: BTreeMap<usize, u32>,
    timer2_writes: Vec<(usize, u32)>,
    ticks: u32,
    usb_reply: Option<u8>,
    p33_output: Vec<u8>,
    p33_input: VecDeque<u8>,
    p33_frame_start: usize,
    p33_busy_reads: usize,
    p33_stall_at: Option<usize>,
    p33_stall_from: Option<usize>,
    // TIMER4 count at the last supply step and its settling time in cycles.
    p33_settle: Option<(u32, u32)>,
    // When present, P33 commands act on these registers.
    p33_regs: Option<BTreeMap<u8, u8>>,
    spi_done: bool,
    dma_stuck: bool,
    preempt_until_after_spi_timeout: bool,
    #[cfg(feature = "async-display")]
    hold_irq_dma: bool,
    published: Option<(*const u8, usize)>,
    dma: Option<(*const u8, usize)>,
    transfers: Vec<(bool, Vec<u8>)>,
    shifted: u16,
    gpio_trace: Option<Vec<(usize, u32)>>,
    latched: Vec<u16>,
    last_key_sample: Option<(u16, u32)>,
    /// Writes to the cache-way registers that still take effect.
    pub(crate) cache_way_writes: Option<u32>,
    /// A data-cache word with bits that always read as zero.
    pub(crate) cache_stuck: Option<(usize, u32)>,
}
impl Chip {
    fn complete_spi_dma(&mut self) {
        if let Some((ptr, len)) = self.dma.take() {
            // SAFETY: the SPI stub records the driver's permanent SRAM strip and
            // transfer length. Display tests hold DISPLAY while the strip is live.
            let bytes = unsafe { core::slice::from_raw_parts(ptr, len) }.to_vec();
            self.transfers.push((true, bytes));

// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Progress words for observing a running or stalled WL82 startup.
//! Keep the original field order, step numbers, and volatile accesses.

use super::Stats;
use crate::time::{Timers, cycles};
use core::ptr::{read_volatile, write_volatile};

#[repr(u8)]
pub(in crate::bluetooth::hardware) enum Step {
    RfInit = 3,
    BasebandInit = 4,
    LinkStop = 7,
    LinkOpen = 8,
    AdvertisingSetup = 9,
    AdvertisingStarted = 10,
}

#[derive(Default)]
#[repr(C)]
pub(super) struct Trace {
    now: u32,
    irqs: u32,
    prev: u32,
    prev_irqs: u32,
    op: u32,
    group_op: u32,
    address: u32,
    prev_op: u32,
    prev_group_op: u32,
    prev_address: u32,
    stop: u32,
    prev_stop: u32,
    first_ms: [u32; 16],
}

// Keep diagnostic accesses visible to a debugger. The adapter serializes
// foreground and IRQ borrows of the radio, including these ordinary SRAM
// words. Volatility alone would not synchronize concurrent access.
#[inline(always)]
fn store<T: Copy>(word: &mut T, value: T) {
    // SAFETY: The exclusive reference covers one valid, aligned word.
    unsafe { write_volatile(word, value) }
}

#[inline(always)]
fn load(word: &u32) -> u32 {
    // SAFETY: The reference covers one initialized, aligned trace word.
    unsafe { read_volatile(word) }
}

impl Stats {
    pub(super) fn enter_section(&mut self, section: u8) {
        store(&mut self.section, section);
    }
}

impl Trace {
    pub(super) fn step(&mut self, step: Step) {
        let index = step as u8;
        let now = 0xb100_0000 | (u32::from(index) << 16) | (load(&self.now) & 0xffff);
        store(&mut self.now, now);
        let first = &mut self.first_ms[usize::from(index)];
        if *first == 0 {
            *first = 1 + cycles() / (Timers::CRYSTAL_HZ / 1000);
        }
    }

    pub(super) fn section(&mut self, section: u8, ops: u32) {
        let now = (load(&self.now) & 0xffff_0000) | (ops & 0xff00) | u32::from(section);
        store(&mut self.now, now);
    }

    pub(super) fn interrupt(&mut self) {
        let count = load(&self.irqs).wrapping_add(1);
        store(&mut self.irqs, count);
    }

    pub(super) fn stop(&mut self, value: u32) {
        store(&mut self.stop, value);
    }

    pub(super) fn operation(&mut self, op: u32) {
        store(&mut self.op, op);
    }

    // The section-five loop calls these two methods from SRAM.
    #[inline(always)]
    pub(super) fn group(&mut self, op: u32) {
        store(&mut self.group_op, op);
    }

    #[inline(always)]
    pub(super) fn address(&mut self, address: u32) {
        store(&mut self.address, address);
    }
}

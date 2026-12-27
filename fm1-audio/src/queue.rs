//! Queue two pre-rendered stereo blocks between a worker and ALNK0.
//!
//! Place a [`PcmQueue`] in shared SRAM (for example, in a static cell).
//! Split it before starting CPU1 and move the producer to the worker.
//! The consumer stays on CPU0. Keep the allocation reserved for the entire
//! worker lifetime, including when the worker is suspended.
//!
//! The worker should retain a rejected block and retry it before rendering
//! more. Each tag travels with its mix, so a sequencer can reject stale PCM.
//! The queue preserves FIFO order across missed refills. The application
//! decides how to resynchronize after a gap.
//!
//! ```
//! use fm1_audio::{MasterLevel, Output, RefillInterval, queue::{Consumer, PcmQueue}};
//! use fm1::time::cycles;
//!
//! let mut queue = PcmQueue::new();
//! let (mut worker, mut audio) = queue.split();
//! let mix = [[0; 2]; fm1_audio::OUTPUT_FRAMES];
//! assert!(worker.try_push(&mix, 1));
//!
//! // On CPU0, serialize the two functions' access to the consumer.
//! fn interrupt(audio: &mut Consumer<'_>, output: &mut Output, master: MasterLevel,
//!              expected: u32) {
//!     let irq = cycles();
//!     let mut interval = RefillInterval::First;
//!     let mut current = false;
//!     let result = output.render_with_interval(master, |out, elapsed| {
//!         interval = elapsed;
//!         current = audio.try_pop(out) == Some(expected);
//!         if !current {
//!             out.fill([0; 2]);
//!         }
//!     });
//!     audio.record_refill(irq, result, interval, current);
//! }
//!
//! // Prepare the transfer first. In a short critical section, sample the
//! // clock and recheck the latest refill and both slots at the last moment.
//! // Release the lock before performing the transfer. Never wait in the ISR.
//! fn admit(audio: &mut Consumer<'_>) -> bool {
//!     audio.take_window(cycles(), 16_800) // 700 us at 24 MHz
//! }
//! ```
//!
//! A new IRQ can still preempt the transfer. Budget independently for
//! that delay and the operation's worst-case duration. Queued mixes help
//! with worker delays. CPU0 still has to service every DMA half on time.
#![forbid(unsafe_code)]

use crate::{BLOCK_TICKS, OUTPUT_FRAMES, OutputBlock, Refill, RefillInterval};
use core::fmt;
use core::sync::atomic::{
    AtomicU32,
    Ordering::{Acquire, Relaxed, Release, SeqCst},
    fence,
};

#[repr(align(32))]
struct Cursor(AtomicU32);

impl Cursor {
    fn publish(&self, value: u32) {
        fence(SeqCst);
        self.0.store(value, Release);
        fence(SeqCst);
    }

    fn observe(&self) -> u32 {
        let value = self.0.load(Acquire);
        fence(SeqCst);
        value
    }
}

struct Slot {
    pcm: [[AtomicU32; 2]; OUTPUT_FRAMES],
    tag: AtomicU32,
}

/// Storage for two tagged [`OutputBlock`]s, shared by a single producer
/// and a single consumer. No allocation or waiting is required.
///
/// Both cursors count completed blocks modulo 2^32. The writer can be at
/// most two blocks ahead, so wrapping subtraction gives the number queued.
/// Two divides 2^32, preserving slot parity across wrap.
pub struct PcmQueue {
    put: Cursor,
    take: Cursor,
    slots: [Slot; 2],
}

impl fmt::Debug for PcmQueue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PcmQueue").finish_non_exhaustive()
    }
}

impl Default for PcmQueue {
    fn default() -> Self {
        Self::new()
    }
}

impl PcmQueue {
    /// Allocate an empty queue in the caller's storage.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            put: Cursor(AtomicU32::new(0)),
            take: Cursor(AtomicU32::new(0)),
            slots: [const {
                Slot {
                    pcm: [const { [const { AtomicU32::new(0) }; 2] }; OUTPUT_FRAMES],
                    tag: AtomicU32::new(0),
                }
            }; 2],
        }
    }

    /// Discard any old mixes and lend out both endpoints exclusively.
    ///
    /// ```compile_fail
    /// use fm1_audio::queue::PcmQueue;
    /// let mut q = PcmQueue::new();
    /// let (tx, _) = q.split();
    /// let (other, _) = q.split();
    /// assert_eq!(tx.is_full(), other.is_full());
    /// ```
    pub fn split(&mut self) -> (Producer<'_>, Consumer<'_>) {
        *self.take.0.get_mut() = *self.put.0.get_mut();
        (
            Producer(self),
            Consumer {
                queue: self,
                window: Window::Idle,
            },
        )
    }
}

fn write_slot(put: u32, take: u32) -> Option<usize> {
    (put.wrapping_sub(take) < 2).then_some(usize::from(put & 1 != 0))
}

fn read_slot(put: u32, take: u32) -> Option<usize> {
    (put != take).then_some(usize::from(take & 1 != 0))
}

/// Sole writer of a [`PcmQueue`]. Send this endpoint to the render worker.
#[allow(missing_copy_implementations, reason = "Only one writer may publish")]
#[derive(Debug)]
pub struct Producer<'a>(&'a PcmQueue);

impl Producer<'_> {
    /// True if the worker should defer rendering until a slot opens.
    #[must_use]
    pub fn is_full(&self) -> bool {
        write_slot(self.0.put.0.load(Relaxed), self.0.take.observe()).is_none()
    }

    /// Publish a pre-MASTER Q23 stereo mix and its application tag.
    /// Returns false without changing the queue when both slots are busy.
    #[must_use]
    pub fn try_push(&mut self, mix: &OutputBlock, tag: u32) -> bool {
        let put = self.0.put.0.load(Relaxed);
        let Some(index) = write_slot(put, self.0.take.observe()) else {
            return false;
        };
        // Only the producer may touch this free slot. The release store
        // publishes all 128 frames and the tag together.
        let slot = &self.0.slots[index];
        for ([l, r], [a, b]) in slot.pcm.iter().zip(mix) {
            l.store(a.cast_unsigned(), Relaxed);
            r.store(b.cast_unsigned(), Relaxed);
        }
        slot.tag.store(tag, Relaxed);
        self.0.put.publish(put.wrapping_add(1));
        true
    }
}

/// Sole reader of a [`PcmQueue`]. Serialize refill and background checks.
#[derive(Debug)]
pub struct Consumer<'a> {
    queue: &'a PcmQueue,
    window: Window,
}

impl Consumer<'_> {
    /// Copy the oldest complete mix and return its tag. On empty, leave
    /// `out` untouched. Either result cancels any previous refill window.
    pub fn try_pop(&mut self, out: &mut OutputBlock) -> Option<u32> {
        self.window = Window::Idle;
        let take = self.queue.take.0.load(Relaxed);
        let index = read_slot(self.queue.put.observe(), take)?;
        let slot = &self.queue.slots[index];
        for (to, [l, r]) in out.iter_mut().zip(&slot.pcm) {
            *to = [l.load(Relaxed).cast_signed(), r.load(Relaxed).cast_signed()];
        }
        // The writer may immediately reuse the slot after publication.
        let tag = slot.tag.load(Relaxed);
        self.queue.take.publish(take.wrapping_add(1));
        self.window = Window::Popped;
        Some(tag)
    }

    /// Call after every [`crate::Output::render_with_interval`] attempt
    /// when using [`Self::take_window`]. Supply the TIMER4 tick at IRQ
    /// entry and set `current` only for the intended mix. A missing block,
    /// failed write, uncertain interval, or repeated report closes the window.
    pub fn record_refill(
        &mut self,
        irq: u32,
        result: Refill,
        interval: RefillInterval,
        current: bool,
    ) {
        self.window.record(irq, result, interval, current);
    }

    /// Check immediately before one short background operation. Require a
    /// current, on-time, single-half refill and two queued mixes.
    /// A success consumes this opportunity. If the queue is still filling,
    /// retry until the exclusive age limit in TIMER4 ticks.
    ///
    /// Choose `max_age` in `1..=BLOCK_TICKS`. For example, 16,800 ticks
    /// is 700 us at 24 MHz. Elapsed time since IRQ entry must be less
    /// than one TIMER4 turn. Call [`Self::reset_window`] before a pause.
    /// This heuristic neither reserves the processor nor guarantees time
    /// until the next DMA event.
    #[must_use]
    pub fn take_window(&mut self, now: u32, max_age: u32) -> bool {
        let full = self
            .queue
            .put
            .observe()
            .wrapping_sub(self.queue.take.0.load(Relaxed))
            == 2;
        self.window.take(full, now, max_age)
    }

    /// Discard pending timing information while retaining queued audio.
    pub fn reset_window(&mut self) {
        self.window = Window::Idle;
    }
}

#[derive(Debug)]
enum Window {
    Idle,
    Popped,
    Ready(u32),
}

impl Window {
    fn record(&mut self, irq: u32, result: Refill, interval: RefillInterval, current: bool) {
        let exact = matches!(interval, RefillInterval::Elapsed(n) if n.get() == 1);
        *self = if matches!(self, Self::Popped) && result == Refill::Written && exact && current {
            Self::Ready(irq)
        } else {
            Self::Idle
        };
    }

    fn take(&mut self, full: bool, now: u32, max_age: u32) -> bool {
        let Self::Ready(irq) = *self else {
            return false;
        };
        if max_age > BLOCK_TICKS || now.wrapping_sub(irq) >= max_age {
            *self = Self::Idle;
            return false;
        }
        if full {
            *self = Self::Idle;
        }
        full
    }
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

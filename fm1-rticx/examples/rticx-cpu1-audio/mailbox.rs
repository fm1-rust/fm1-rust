//! CPU0 publishes one job at a time. CPU1 owns the samples until it
//! publishes completion. Only sequence numbers pass ownership between cores.
#![forbid(unsafe_code)]

use super::protocol::{Action, DELAYED, HALF, Pipeline, mix_and_check, sample};
use core::sync::atomic::{
    AtomicU32,
    Ordering::{Acquire, Relaxed, Release, SeqCst},
    fence,
};
use fm1_audio::{OUTPUT_FRAMES, OutputBlock};
use fm1_rticx::bsp::time::cycles;

#[cfg(kani)]
#[path = "mailbox/proofs.rs"]
mod proofs;

#[cfg(test)]
#[path = "mailbox/tests.rs"]
mod tests;

// Keep the two writers on separate 32-byte lines. The CRT zeros the entire
// mailbox in .bss while CPU1 is held, including on a software reset.
#[repr(C, align(32))]
struct Request {
    job: AtomicU32,
    gate: AtomicU32,
    check: AtomicU32,
    release: AtomicU32,
}

#[repr(C, align(32))]
struct Reply {
    done: AtomicU32,
    held: AtomicU32,
    checksum: AtomicU32,
    ticks: AtomicU32,
}

#[repr(C)]
pub(super) struct Mailbox {
    request: Request,
    reply: Reply,
    pcm: [AtomicU32; OUTPUT_FRAMES],
}

// Acquire and Release order the Rust accesses. The pi32v2 backend emits
// csync for the explicit fences. Drain preceding writes before announcing
// a handoff, then drain the announcement before polling the other core.
#[inline(always)]
fn publish(word: &AtomicU32, value: u32) {
    fence(SeqCst);
    word.store(value, Release);
    fence(SeqCst);
}

#[inline(always)]
fn observe(word: &AtomicU32) -> u32 {
    let value = word.load(Acquire);
    fence(SeqCst);
    value
}

impl Mailbox {
    pub(super) const fn new() -> Self {
        Self {
            request: Request {
                job: AtomicU32::new(0),
                gate: AtomicU32::new(0),
                check: AtomicU32::new(0),
                release: AtomicU32::new(0),
            },
            reply: Reply {
                done: AtomicU32::new(0),
                held: AtomicU32::new(0),
                checksum: AtomicU32::new(0),
                ticks: AtomicU32::new(0),
            },
            pcm: [const { AtomicU32::new(0) }; OUTPUT_FRAMES],
        }
    }

    pub(super) fn submit(&self, job: u32) {
        let gate = if job == DELAYED { job } else { 0 };
        self.request.gate.store(gate, Relaxed);
        self.request.check.store(!job ^ gate, Relaxed);
        publish(&self.request.job, job);
    }

    pub(super) fn release(&self, job: u32) {
        publish(&self.request.release, job);
    }

    // The audio interrupt never waits for CPU1. Leave the local stereo
    // buffer alone when the protocol calls for silence or a discard.
    pub(super) fn try_mix(
        &self,
        pipe: &Pipeline,
        block: &mut OutputBlock,
    ) -> Result<Action, &'static str> {
        let action = pipe.try_take(observe(&self.reply.done), observe(&self.reply.held))?;
        if action == Action::Play {
            for (pair, word) in block.iter_mut().zip(&self.pcm) {
                *pair = [word.load(Relaxed).cast_signed(); 2];
            }
            if !mix_and_check(pipe.job(), block, self.reply.checksum.load(Relaxed)) {
                return Err("DATA");
            }
        }
        Ok(action)
    }

    pub(super) fn ticks(&self) -> u32 {
        self.reply.ticks.load(Relaxed)
    }
}

// CPU1 alone retains the start tick and partial checksum while waiting
// for CPU0 to commit the silent refill. A stale release cannot resume it.
#[derive(Default)]
pub(super) struct Worker {
    last: u32,
    paused: Option<(u32, u32)>,
}

impl Worker {
    #[inline(always)]
    pub(super) fn poll(&mut self, mailbox: &Mailbox) -> Result<(), ()> {
        let Mailbox {
            request,
            reply,
            pcm,
        } = mailbox;
        let job = self.last.wrapping_add(1);
        let (first, second) = pcm.split_at(HALF as usize);
        let (start, digest) = if let Some(paused) = self.paused {
            if observe(&request.release) != job {
                return Ok(());
            }
            self.paused = None;
            paused
        } else {
            let posted = observe(&request.job);
            if posted == self.last {
                return Ok(());
            }
            let gate = request.gate.load(Relaxed);
            if posted != job || request.check.load(Relaxed) != (!job ^ gate) {
                return Err(());
            }
            let start = cycles();
            let digest = render_half(first, job, 0, job);
            if gate == job {
                self.paused = Some((start, digest));
                publish(&reply.held, job);
                return Ok(());
            }
            (start, digest)
        };

        let digest = render_half(second, job, HALF, digest);
        reply.checksum.store(digest, Relaxed);
        reply.ticks.store(cycles().wrapping_sub(start), Relaxed);
        publish(&reply.done, job);
        self.last = job;
        Ok(())
    }
}

// Render each half as a straight loop so the gate costs one branch per
// block. Continue the rolling checksum across the deliberate pause.
// Give the compiler both bounds (0..64 or 64..128). With an open range
// the pi32v2 worker spilled the PCM and TIMER4 addresses to its stack.
// A CPU1 SRAM misread could redirect stores before CPU0 checks the PCM.
#[inline(always)]
fn render_half(words: &[AtomicU32], job: u32, first: u32, mut digest: u32) -> u32 {
    for (frame, word) in (first..first.wrapping_add(HALF)).zip(words) {
        let value = sample(job, frame);
        word.store(value, Relaxed);
        digest = digest.rotate_left(5).wrapping_add(value);
    }
    digest
}

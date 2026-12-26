//! UAC1 capture on the FM-1 audio clock. USB service owns the read cursor.
#[cfg(test)]
mod tests;
use super::{
    Identity,
    control::{CAPTURE_CONFIG, Control, Interface, Reply},
};
use core::sync::atomic::{AtomicU32, Ordering};

// At +1200 ppm with two missed polls every two seconds, a single
// 400 us delay can leave 358 frames queued before a 128-frame write.
// Four blocks hold the observed 486-frame peak without raising PRIME.
const SLOTS: u32 = 512;
const ACTIVE: u32 = 1 << 16;
const CURSOR: u32 = 0xffff;
const PRIME: u32 = 192;
// Keep the EP4 reservation and copy length independent of packet timing.
pub(super) const MAX_BYTES: usize = 184;

/// CPU-owned stereo FIFO shared by the renderer and the USB service task.
/// USB DMA has a separate permanent packet buffer.
#[derive(Debug)]
pub struct CaptureBuffer {
    frames: [AtomicU32; SLOTS as usize],
    // Low 16 bits are the wrapping producer cursor. Upper bits identify the
    // session so an interrupted write cannot commit across a restart.
    head: AtomicU32,
    tail: AtomicU32,
}

impl Default for CaptureBuffer {
    fn default() -> Self {
        Self::new()
    }
}

impl CaptureBuffer {
    /// Create an empty FIFO. The synchronous device needs static storage.
    /// An Embassy source can borrow the FIFO for one session at a time.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            frames: [const { AtomicU32::new(0) }; SLOTS as usize],
            head: AtomicU32::new(0),
            tail: AtomicU32::new(0),
        }
    }

    pub(super) fn split(&mut self) -> (Writer<'_>, Stream<'_>) {
        // A previous USB task may have been forgotten while streaming.
        // Exclusive access rules out either old half still being usable.
        // Close the FIFO before lending it to the next device.
        self.start(false);
        (
            Writer(self),
            Stream {
                buffer: self,
                selected: false,
                primed: false,
                clock: PacketClock::default(),
                last: None,
            },
        )
    }

    fn start(&self, running: bool) {
        let epoch =
            (self.head.load(Ordering::Relaxed) & !(CURSOR | ACTIVE)).wrapping_add(2 * ACTIVE);
        self.head.store(epoch, Ordering::Release);
        self.tail.store(0, Ordering::Relaxed);
        if running {
            self.head.store(epoch | ACTIVE, Ordering::Release);
        }
    }

    fn frame(&self, cursor: u32) -> &AtomicU32 {
        let index = if cursor >= SLOTS {
            cursor.wrapping_sub(SLOTS)
        } else {
            cursor
        };
        &self.frames[index as usize]
    }
}

// Two cursor laps distinguish a full FIFO from an empty one without
// giving up a storage slot.
fn advance(cursor: u32) -> u32 {
    let next = cursor.wrapping_add(1);
    if next == 2 * SLOTS { 0 } else { next }
}

fn available(head: u32, tail: u32) -> u32 {
    let cursor = head & CURSOR;
    if cursor >= tail {
        cursor.wrapping_sub(tail)
    } else {
        (2 * SLOTS).wrapping_sub(tail).wrapping_add(cursor)
    }
}

/// Single producer of signed Q23 stereo frames. It never waits for the host.
#[derive(Debug)]
#[allow(
    missing_copy_implementations,
    reason = "One producer exclusively publishes the FIFO write cursor."
)]
pub struct Writer<'a>(&'a CaptureBuffer);

/// Static producer handed to the renderer by the synchronous USB device.
pub type CaptureWriter = Writer<'static>;

impl Writer<'_> {
    /// Copy the prefix that fits and return its frame count. Returns zero when
    /// the host has closed the stream. Each frame is `[left, right]`; 24-bit
    /// samples are clipped and reduced to signed 16-bit PCM.
    pub fn write_q23(&mut self, frames: &[[i32; 2]]) -> usize {
        let buf = self.0;
        let head = buf.head.load(Ordering::Acquire);
        if head & ACTIVE == 0 {
            return 0;
        }
        let tail = buf.tail.load(Ordering::Acquire);
        let fill = available(head, tail);
        let n = (SLOTS.saturating_sub(fill) as usize).min(frames.len());
        let mut cursor = head & CURSOR;
        for &[left, right] in &frames[..n] {
            let sample = |x: i32| {
                let bytes = x.clamp(-8_388_608, 8_388_607).to_le_bytes();
                [bytes[1], bytes[2]]
            };
            let [a, b] = sample(left);
            let [c, d] = sample(right);
            buf.frame(cursor)
                .store(u32::from_le_bytes([a, b, c, d]), Ordering::Relaxed);
            cursor = advance(cursor);
        }
        let next = (head & !CURSOR) | (cursor & CURSOR);
        if buf
            .head
            .compare_exchange(head, next, Ordering::Release, Ordering::Relaxed)
            .is_ok()
        {
            n
        } else {
            0
        }
    }
}

/// Keep fractional time across IN packets, including priming silence.
/// The USB consumer steers the rate using the mean FIFO fill.
#[derive(Debug, Default)]
struct PacketClock {
    level: i32,
    trim: i32,
    phase: i32,
}

impl PacketClock {
    #[allow(
        clippy::arithmetic_side_effects,
        reason = "Level stays in -6144..=10240 and phase stays below 21504."
    )]
    fn frames(&mut self, fill: u32) -> u8 {
        // 24,000 TIMER4 ticks per nominal USB ms / 544 ticks per stereo
        // frame = 44 + 2/17. Store phase and rate trim in units of
        // 1/(17 x 1024) frame so we can steer the rate before rounding.
        const UNIT: i32 = 1024;
        const FILTER: i32 = 32;

        // Smooth the 128-frame bursts over about 32 packets (11 blocks).
        // Replace 1/32 of the mean excess over PRIME each time. Store
        // 32 times that mean. At the FIFO limits the scaled excess
        // ranges from 32 x -192 to 32 x (512 - 192) = 10240.
        let excess = fill.cast_signed() - PRIME.cast_signed();
        self.level += excess - self.level / FILTER;

        // Allow a mean fill of PRIME through PRIME + 44 before reading.
        // At +1200 ppm with 1998 polls per 2000 ms, the required trim
        // in seventeenths per packet is 750 x (1.0012 / 0.999 - 1),
        // about 1.65. Allow two on the high side. Missed polls only
        // add to the backlog, so keep the lower limit at minus one.
        let error = self.level - self.level.clamp(0, 44 * FILTER);
        let target = error.clamp(-UNIT, 2 * UNIT);

        // USB Audio Data Formats 1.0, section 2.2.1. Change the step by
        // at most one unit per packet. For N = 256 packets split at k,
        // the two mean steps differ by at most N/2 units (the distance
        // between their midpoints). Multiply by k(N-k)/N to bound the
        // prefix error by N^2/(8 x 17 x UNIT) = 8/17 frame. Rounding
        // cumulative positions adds less than one frame, still below 1.5.
        self.trim = target.clamp(self.trim - 1, self.trim + 1);

        // The fractional step is 1/17 to 4/17, so it carries at most once.
        self.phase += 2 * UNIT + self.trim;
        if self.phase >= 17 * UNIT {
            self.phase -= 17 * UNIT;
            45
        } else {
            44
        }
    }
}

#[derive(Debug)]
pub(super) struct Stream<'a> {
    buffer: &'a CaptureBuffer,
    pub(super) selected: bool,
    primed: bool,
    clock: PacketClock,
    last: Option<u32>,
}

impl Stream<'_> {
    pub(super) fn select(&mut self, active: bool) {
        self.selected = active;
        self.restart(active);
    }

    pub(super) fn restart(&mut self, running: bool) {
        self.buffer.start(running);
        self.primed = false;
        self.clock = PacketClock::default();
        self.last = None;
    }

    pub(super) fn request(
        &self,
        control: &mut Control,
        id: &Identity,
        state: Interface,
        setup: [u8; 8],
    ) -> Option<Reply> {
        let configured = state.configured;
        Some(match setup {
            [0x80, 6, 0, 1, 0, 0, _, _] => control.device(id, 0x10),
            [0x80, 6, 0, 2, 0, 0, _, _] => control.data(&CAPTURE_CONFIG),
            [0x81, 0, 0, 0, 2, 0, 2, 0] if configured => control.data(&[0, 0]),
            [0x81, 10, 0, 0, 1, 0, 1, 0] if configured => control.data(&[u8::from(self.selected)]),
            [0x81, 10, 0, 0, 2, 0, 1, 0] if configured => control.data(&[0]),
            [1, 11, alt @ 0..=1, 0, 1, 0, 0, 0] if configured => Reply::CaptureAlternate(alt == 1),
            [1, 11, 0, 0, 2, 0, 0, 0] if configured => Reply::Ack,
            [0x82, 0, 0, 0, 0x84, 0, 2, 0] if configured && self.selected => control.data(&[0, 0]),
            _ => return None,
        })
    }

    pub(super) fn packet(&mut self, now: u32, out: &mut [u8; MAX_BYTES]) -> u8 {
        // A host can stop IN tokens without selecting alt zero. Start fresh
        // when it resumes rather than recording the old contents of the FIFO.
        if self
            .last
            .is_some_and(|last| now.wrapping_sub(last) > crate::time::Timers::CRYSTAL_HZ / 50)
        {
            self.restart(true);
        }
        self.last = Some(now);
        let buf = self.buffer;
        let head = buf.head.load(Ordering::Acquire);
        let mut tail = buf.tail.load(Ordering::Relaxed);
        let fill = available(head, tail);
        self.primed |= fill >= PRIME;
        // Keep time during priming without treating startup as clock drift.
        let n = self.clock.frames(if self.primed { fill } else { PRIME });
        let bytes = n.saturating_mul(4);
        let packet = &mut out[..usize::from(bytes)];
        if self.primed && fill >= u32::from(n) {
            for word in packet.as_chunks_mut::<4>().0 {
                word.copy_from_slice(&buf.frame(tail).load(Ordering::Relaxed).to_le_bytes());
                tail = advance(tail);
            }
            buf.tail.store(tail, Ordering::Release);
        } else {
            if self.primed {
                buf.tail.store(head & CURSOR, Ordering::Release);
                self.primed = false;
            }
            packet.fill(0);
        }
        bytes
    }
}

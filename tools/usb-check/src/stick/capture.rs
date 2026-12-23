//! Record the instrument renderer at the real DAC cadence. The foreground
//! loop services both futures and audio, so no interrupt touches the FIFO.
#![forbid(unsafe_code)]

use super::{
    FIFO_BLOCKS,
    media::{Result, SECTORS, Sector},
};
use crate::instrument::Tones;
use core::{
    cell::{Cell, RefCell},
    task::Poll,
};
use fm1::{
    audio::{AudioPort, Block, Refill, RefillInterval, Stream},
    time::{Timers, cycles},
};
use heapless::Deque;

// Each release supplies 128 stereo PCM16 frames, exactly one sector.
pub(super) type Queue = Deque<Sector, FIFO_BLOCKS>;

pub(super) struct Capture<'a> {
    queue: RefCell<&'a mut Queue>,
    needed: Cell<bool>,
    pub(super) failure: Cell<Option<&'static str>>,
    pub stop: Cell<bool>,
    pub peak: Cell<usize>,
}

impl<'a> Capture<'a> {
    pub fn new(queue: &'a mut Queue) -> Self {
        Self {
            queue: RefCell::new(queue),
            needed: Cell::new(false),
            failure: Cell::new(None),
            stop: Cell::new(false),
            peak: Cell::new(0),
        }
    }

    // The bench polls this explicitly at every turn. Start audio only
    // once the filesystem is ready for the first PCM sector.
    pub fn receive(&self) -> Poll<Result<Option<Sector>>> {
        self.needed.set(true);
        if let Some(problem) = self.failure.get() {
            return Poll::Ready(Err(problem));
        }
        if let Some(data) = self.queue.borrow_mut().pop_front() {
            Poll::Ready(Ok(Some(data)))
        } else if self.stop.get() {
            Poll::Ready(Ok(None))
        } else {
            Poll::Pending
        }
    }

    pub(super) fn push(&self, block: &Block<128>) -> Result<()> {
        let mut packet = [0; 512];
        // Match CaptureBuffer::write_q23 for the renderer's bounded
        // samples. Discard the low eight fractional bits and keep L, R.
        for (src, dst) in block
            .as_flattened()
            .iter()
            .zip(packet.as_chunks_mut::<2>().0)
        {
            dst.copy_from_slice(&src.to_le_bytes()[1..3]);
        }
        let mut queue = self.queue.borrow_mut();
        queue.push_back(packet).map_err(|_| "Audio FIFO full")?;
        self.peak.set(self.peak.get().max(queue.len()));
        Ok(())
    }
}

pub(super) struct Producer {
    port: Option<AudioPort>,
    stream: Option<Stream<128>>,
    tones: Tones,
    block: Block<128>,
    pub(super) count: u32,
    last: u32,
}

impl Producer {
    pub fn new(port: AudioPort) -> Self {
        Self {
            port: Some(port),
            stream: None,
            tones: Tones::default(),
            block: [[0; 2]; 128],
            count: 0,
            last: 0,
        }
    }

    pub fn service(&mut self, capture: &Capture<'_>) {
        if !capture.needed.get()
            || capture.failure.get().is_some()
            || capture.stop.get()
            || self.count == SECTORS
        {
            return;
        }
        if let Err(error) = self.refill(capture) {
            capture.failure.set(Some(error));
        }
    }

    fn refill(&mut self, capture: &Capture<'_>) -> Result<()> {
        if let Some(port) = self.port.take() {
            self.stream = port.into_stream_with_frames().ok();
            self.last = cycles();
        }
        let stream = self.stream.as_mut().ok_or("Audio start failed")?;
        let mut outcome = Ok(());
        let result = stream.try_write_with_interval(|interval| {
            if !matches!(interval, RefillInterval::First)
                && !matches!(interval, RefillInterval::Elapsed(n) if n.get() == 1)
            {
                outcome = Err("Audio clock gap");
            } else {
                // Tap the signal before applying the monitor gain. Keep the
                // local outputs muted for the entire storage test.
                self.tones.render(&mut self.block, None, |pcm| {
                    outcome = capture.push(pcm);
                    pcm.len()
                });
            }
            &self.block
        });
        outcome?;
        match result {
            Refill::Written => {
                self.last = cycles();
                self.count += 1;
            }
            Refill::Late => return Err("Late DAC refill"),
            Refill::WouldBlock if cycles().wrapping_sub(self.last) > Timers::CRYSTAL_HZ / 4 => {
                return Err("Audio clock stopped");
            }
            Refill::WouldBlock => {}
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stalled_storage_cannot_overwrite_a_queued_frame() {
        let mut queue = Queue::new();
        let capture = Capture::new(&mut queue);
        for i in 0..FIFO_BLOCKS as i32 {
            capture.push(&[[i << 8, -(i << 8)]; 128]).unwrap();
        }
        assert_eq!(capture.peak.get(), FIFO_BLOCKS);
        assert!(capture.push(&[[0; 2]; 128]).is_err());
        capture.stop.set(true);
        for i in 0..FIFO_BLOCKS {
            let i = i as u8;
            let Poll::Ready(Ok(Some(block))) = capture.receive() else {
                panic!()
            };
            assert_eq!(block[0], i);
            assert_eq!(block[2], i.wrapping_neg());
        }
        assert_eq!(capture.receive(), Poll::Ready(Ok(None)));
    }
}

//! Observe one pending receive without issuing another IN request or
//! releasing the existing DMA buffer. Nothing here runs on a timely packet.

#![forbid(unsafe_code)]

use super::{Error, RXCSR, Timers, cycles, rd, sie, yield_once};
use crate::usb_host::BulkInProbe;

const TICKS_PER_MS: u32 = Timers::CRYSTAL_HZ / 1_000;
const DEADLINE: u32 = 2 * Timers::CRYSTAL_HZ;

// The controller exposes its 11-bit frame number as two byte registers.
// Require matching consecutive samples to reject a torn read at rollover.
// A failed SIE transaction ends the session before more DMA can be issued.
fn frame() -> Result<Option<u16>, Error> {
    let sample = || sie::frame_number().map_err(|_| Error::FrameTimeout);
    let a = sample()?;
    let b = sample()?;
    if a == b {
        return Ok(Some(a));
    }
    Ok((b == sample()?).then_some(b))
}

fn advance(first: Option<u16>, last: Option<u16>, elapsed: u32) -> Option<u16> {
    // At full speed USB0 should increment once per millisecond. A counter
    // rollover is unambiguous only below 2^11 ms. Normally we sample for
    // at most 2,000 - 500 = 1,500 ms, but preemption can extend that.
    if elapsed >= 2_048 * TICKS_PER_MS {
        return None;
    }
    Some(last?.wrapping_sub(first?) & 0x7ff)
}

impl BulkInProbe {
    pub(super) async fn observe(&mut self, start: u32) -> Result<u8, Error> {
        self.frames = None;
        self.observation_ms = 0;
        let first = frame()?;
        let since = cycles();
        let status = loop {
            let expired = cycles().wrapping_sub(start) >= DEADLINE;
            let status = rd(RXCSR)?;
            // ReqPkt alone is the pending state from the hardware report.
            // Let the ordinary packet handler interpret any other status.
            if expired || status != 0x20 {
                break status;
            }
            yield_once().await;
        };
        let elapsed = cycles().wrapping_sub(since);
        self.observation_ms = elapsed / TICKS_PER_MS;
        self.frames = advance(first, frame()?, elapsed);
        Ok(status)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distinguish_stopped_frames_from_rollover_and_missing_samples() {
        let span = 1_500 * TICKS_PER_MS;
        assert_eq!(advance(Some(1_800), Some(1_252), span), Some(1_500));
        assert_eq!(advance(Some(52), Some(52), span), Some(0));
        assert_eq!(advance(None, Some(52), span), None);
        assert_eq!(advance(Some(52), None, span), None);
        assert_eq!(advance(Some(52), Some(52), 2_048 * TICKS_PER_MS), None);
    }
}

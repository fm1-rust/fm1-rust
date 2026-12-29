//! One optional successor on one CPU0 controller loan. No second DMA
//! address, no new payload array, no pointer into an async frame.
//! All state transitions below run with PUMP borrowed, except for the
//! task's checked publication and the separately serialized cache drain.
#![forbid(unsafe_code)]
use super::super::{Rx, receive};
use super::*;
type Group = [[u8; 512]; 8];

/// A cache victim, supplied once from permanent exclusively owned storage.
/// Move its unique reference into the IRQ owner during the first fill.
/// A forgotten future may leak the page but cannot return it to the cache.
pub struct CachePage(Option<&'static mut Group>);

impl core::fmt::Debug for CachePage {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("CachePage")
            .field("available", &self.0.is_some())
            .finish()
    }
}

impl CachePage {
    /// Use an existing eight-sector cache allocation. Never mapped to DMA.
    pub fn new(page: &'static mut [[u8; 512]; 8]) -> Self {
        Self(Some(page))
    }

    /// Access the raw cache storage between loans. Its contents are scratch
    /// until the matching success callback. An abandoned loan can leave it empty.
    pub fn storage(&mut self) -> Option<&mut [[u8; 512]; 8]> {
        self.0.as_deref_mut()
    }
}

/// Which results were committed before the task withdrew interest.
/// All submitted commands, including discarded ones, passed validation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PairResult {
    /// The first page was handed to the consumer callback.
    pub delivered: bool,
    /// The second command reached submission, including a later discard.
    pub issued: bool,
    /// Its validated page is available for a single exact-LBA hit.
    pub cached: bool,
    /// TIMER4 ticks from the first CSW release to the second CBW
    /// submission. None if withdrawn before launch.
    pub gap: Option<u32>,
    /// Count of CBW and CSW packets retired by the timer across both commands.
    pub assisted: u8,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Leg {
    Off,
    First,
    Second,
    Skipped,
}

pub(super) struct Queue {
    page: Option<&'static mut Group>,
    leg: Leg,
    tag: u32,
    next: u32,
    withdrawn: bool,
    gap: u32,
    assisted: u8,
}

impl Queue {
    pub(super) const EMPTY: Self = Self {
        page: None,
        leg: Leg::Off,
        tag: 0,
        next: 0,
        withdrawn: false,
        gap: 0,
        assisted: 0,
    };
    pub(super) fn active(&self) -> bool {
        matches!(self.leg, Leg::First | Leg::Second)
    }
    pub(super) fn invalidate(&mut self) {
        // The task guard alone can take the loan back. Dropping or
        // forgetting the owner never creates a second reference.
        self.leg = Leg::Off;
        self.withdrawn = true;
    }
    fn reserve(&mut self, page: &mut CachePage, tag: u32, next: u32) -> Result<(), Error> {
        if self.leg != Leg::Off || self.page.is_some() || page.0.is_none() {
            return Err(Error::NotReady);
        }
        self.page = page.0.take();
        self.leg = Leg::First;
        self.withdrawn = false;
        self.assisted = 0;
        self.tag = tag;
        self.next = next;
        Ok(())
    }
    pub(super) fn store(&mut self, start: usize, end: usize) -> Result<(), Error> {
        if self.leg == Leg::First {
            self.store_first(start, end)
        } else if self.leg == Leg::Skipped {
            Err(Error::Protocol)
        } else {
            store_packet(start, end)
        }
    }
    // Keep this call distinct in the linked image so stackgauge can
    // check both the cache-loan and CONTROL routes independently.
    #[inline(never)]
    fn store_first(&mut self, start: usize, end: usize) -> Result<(), Error> {
        let dst = self
            .page
            .as_deref_mut()
            .ok_or(Error::Protocol)?
            .as_flattened_mut()
            .get_mut(start..end)
            .ok_or(Error::Protocol)?;
        receive(Rx::Input, dst, dst.len())
    }
    fn withdraw(&mut self) -> bool {
        if !self.active() || self.withdrawn {
            return false;
        }
        self.withdrawn = true;
        true
    }
    fn outcome(&self, delivered: bool) -> Result<PairResult, Error> {
        let issued = self.leg == Leg::Second;
        if !(issued || self.leg == Leg::Skipped && self.withdrawn) || self.page.is_some() {
            return Err(Error::Protocol);
        }
        Ok(PairResult {
            issued,
            delivered,
            cached: issued && !self.withdrawn && delivered,
            gap: issued.then_some(self.gap),
            assisted: self.assisted,
        })
    }
}

pub(in crate::usb_host) fn discard() -> bool {
    locked(|p| p.queue.withdraw())
}

// Port owns the only key. A synchronous hit consumes it before copying.
// No callbacks, await, concurrent controller loan or armed IRQ while draining.
pub(in crate::usb_host) fn take_cached(dst: &mut Group) -> bool {
    if !locked(|p| p.phase == Phase::Idle && p.queue.leg == Leg::Off) {
        return false;
    }
    drain(dst.as_flattened_mut());
    true
}

impl Pump {
    // Called once after packet retirement, source masking and RX_ENABLE=0.
    // An error, including during submit, takes the terminal detach path.
    pub(super) fn queue_boundary(&mut self) -> Result<bool, Error> {
        if self.phase != Phase::Armed || self.limit != BATCH {
            return Err(Error::Protocol);
        }
        self.command.validate(self.queue.tag, self.used)?;
        self.queue.assisted = self
            .queue
            .assisted
            .saturating_add(self.command.assisted.count_ones().to_le_bytes()[0]);
        match self.queue.leg {
            Leg::First if self.queue.page.is_some() => {
                if self.queue.withdrawn {
                    self.queue.leg = Leg::Skipped;
                    return Ok(false);
                }
                let tag = self.queue.tag.checked_add(1).ok_or(Error::Protocol)?;
                let end = self.command.status_end;
                let retries = self.reissued;
                // Internal transition only. No other observer sees Idle.
                self.phase = Phase::Idle;
                self.submit(self.queue.next, tag)?;
                self.reissued = retries;
                self.queue.gap = self.command.submitted.wrapping_sub(end);
                self.queue.tag = tag;
                self.queue.leg = Leg::Second;
                Ok(true)
            }
            Leg::Second => Ok(false),
            _ => Err(Error::Protocol),
        }
    }

    fn first(
        &mut self,
        slot: &mut CachePage,
        swap: &mut Option<Waker>,
    ) -> Poll<Result<bool, Error>> {
        match self.phase {
            Phase::Done(Err(e)) => return Poll::Ready(Err(e)),
            Phase::Armed if self.queue.leg == Leg::First => {
                core::mem::swap(&mut self.waiter, swap);
                return Poll::Pending;
            }
            Phase::Idle => return Poll::Ready(Err(Error::Protocol)),
            _ => {}
        }
        if !matches!(self.queue.leg, Leg::Second | Leg::Skipped) || slot.0.is_some() {
            return Poll::Ready(Err(Error::Protocol));
        }
        slot.0 = Some(self.queue.page.take().ok_or(Error::Protocol)?);
        Poll::Ready(Ok(!self.queue.withdrawn))
    }
}

// On hard teardown the controller also revokes the pump. Either drop
// order is valid. A revoked page is scratch. No IRQ can write it again.
struct ReturnPage<'a>(&'a mut CachePage);
impl Drop for ReturnPage<'_> {
    fn drop(&mut self) {
        if self.0.0.is_none() {
            let _retired = locked(|p| {
                let retired = p.revoke();
                self.0.0 = p.queue.page.take();
                retired
            });
        }
    }
}

impl Controller {
    pub(in crate::usb_host) async fn pair8(
        &mut self,
        address: u8,
        lba: u32,
        tag: u32,
        next: u32,
        page: &mut CachePage,
        deliver: impl FnOnce(&Group),
    ) -> Result<PairResult, Error> {
        if self.ep0 != Rx::Input || self.bulk_in_probe.is_some() {
            return Err(Error::NotReady);
        }
        self.select(address, 1)?;
        self.busy = true;
        locked(|p| {
            if p.phase != Phase::Idle {
                return Err(Error::NotReady);
            }
            p.queue.reserve(page, tag, next)
        })?;
        let guard = ReturnPage(page);
        locked(|p| {
            let result = p.submit(lba, tag);
            if result.is_err() {
                p.queue.invalidate();
                detach();
                csync();
            }
            result
        })?;
        let delivered = poll_fn(|cx| {
            let mut swap = Some(cx.waker().clone());
            locked(|p| p.first(guard.0, &mut swap))
        })
        .await?;
        // The first page was removed from PUMP before this callback.
        // A wake can arrive here or the second CSW may already be in.
        if delivered {
            deliver(guard.0.0.as_deref().ok_or(Error::Protocol)?);
        }
        wait().await?;
        let (result, retries) = locked(|p| {
            if p.phase != Phase::Done(Ok(())) {
                return Err(Error::Protocol);
            }
            let report = p.queue.outcome(delivered)?;
            p.queue.invalidate();
            p.phase = Phase::Idle;
            Ok((report, p.reissued))
        })?;
        self.packet_retries = self.packet_retries.saturating_add(retries);
        self.busy = false;
        Ok(result)
    }
}

#[cfg(kani)]
mod proofs;

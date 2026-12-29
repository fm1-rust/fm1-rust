//! CPU0 owns INDEX=1 throughout a batch. The interrupt can advance one
//! packet, but never sees a caller address. Only `receive_bytes` reads the
//! DMA arena. The second copy, into the request, runs on the owning task.
//!
//! The critical section serializes CPU0 access to the indexed SIE and
//! staged bytes. It does not stop USB. No user code (including cloning,
//! dropping or waking a Waker) runs with the state borrowed.

use super::{
    CON0, COUNT, Controller, Error, MAX_PACKET, Packet, Progress, RX_ENABLE, RXCSR, clear, csync,
    cycles, detach, rd, read, receive_bytes, set, ssync, wr,
};
#[cfg(feature = "usb-host-command")]
mod command;
#[cfg(feature = "usb-host-command")]
pub use command::CommandSample;
#[cfg(feature = "usb-host-command")]
pub(in crate::usb_host) use command::sample;
#[cfg(feature = "usb-host-command")]
use command::{Command, Step};
#[cfg(feature = "usb-host-queue")]
mod queue;
#[cfg(feature = "usb-host-queue")]
pub use queue::{CachePage, PairResult};
#[cfg(feature = "usb-host-queue")]
pub(in crate::usb_host) use queue::{discard, take_cached};

use crate::time::Timers;
use core::{
    cell::{Cell, RefCell},
    future::poll_fn,
    task::{Poll, Waker},
};
use critical_section::Mutex;

const SIEIE: u32 = 1 << 11;
const INTR_RX: u8 = 4; // read to clear, low byte
const EP1: u8 = 1 << 1;
const BATCH: usize = super::STAGE_BYTES;
const _: () = assert!(BATCH.is_multiple_of(MAX_PACKET));

/// Saturating counts for interrupt-driven multi-packet IN on one port.
/// These count retired packets, including any prefix of a failed command.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BulkInStats {
    /// Packets copied and released by the USB0 handler.
    pub irq_packets: u32,
    /// Data packets found ready by the independent lost-interrupt watchdog.
    pub assisted_packets: u32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Idle,
    Armed,
    Done(Result<(), Error>),
}

/// Standalone USB66 bench. All times are TIMER4 ticks, accumulated
/// independently between snapshots. The driver never uses these for control.
#[cfg(feature = "usb-command-bench")]
#[derive(Clone, Copy, Debug, Default)]
pub struct BenchTiming {
    /// Payload packets by request-to-observation time. Exclusive upper
    /// bounds in us follow FLUTTER (60, 80, 100, 150, 300, 1000, 3000).
    pub bins: [u32; 8],
    /// CBW submission to the first data request.
    pub to_data: u32,
    /// Last payload release to the CSW request.
    pub to_status: u32,
    /// Pump Done to the task observing that result.
    pub resume: u32,
}
#[cfg(feature = "usb-command-bench")]
impl BenchTiming {
    fn record(&mut self, ticks: u32) {
        const US: u32 = Timers::CRYSTAL_HZ / 1_000_000;
        let slot = match ticks {
            n if n < 60 * US => 0,
            n if n < 80 * US => 1,
            n if n < 100 * US => 2,
            n if n < 150 * US => 3,
            n if n < 300 * US => 4,
            n if n < 1000 * US => 5,
            n if n < 3000 * US => 6,
            _ => 7,
        };
        self.bins[slot] = self.bins[slot].saturating_add(1);
    }
}

#[cfg(feature = "usb-command-bench")]
pub(in crate::usb_host) fn take_timing() -> BenchTiming {
    locked(|p| core::mem::take(&mut p.clock.timing))
}

// Bench only. Capture both ends inside the controller so the reader
// can launch its second preplanned read without sampling between them.
#[cfg(feature = "usb-command-bench")]
#[derive(Clone, Copy, Default)]
struct PairClock {
    timing: BenchTiming,
    done: u32,
    last_data: u32,
    force: Option<u8>,
    muted: bool,
    assists: u32,
    releases: u32,
    submitted: u32,
    last_end: u32,
    gap: u32,
}
#[cfg(feature = "usb-command-bench")]
impl PairClock {
    fn status_requested(&mut self) {
        self.timing.to_status = self
            .timing
            .to_status
            .saturating_add(cycles().wrapping_sub(self.last_data));
    }
    fn release(&mut self, start: u32, end: u32) {
        self.gap = start.wrapping_sub(self.last_end);
        self.last_end = end;
        self.releases = self.releases.saturating_add(1);
    }
}
#[cfg(feature = "usb-command-bench")]
pub(in crate::usb_host) fn gap() -> (u32, u32, u32) {
    locked(|p| (p.clock.releases, p.clock.gap, p.clock.assists))
}
#[cfg(feature = "usb-command-bench")]
pub(super) fn bench_tx() {
    locked(|p| p.clock.submitted = cycles());
}
#[cfg(feature = "usb-command-bench")]
pub(super) fn bench_status_request() {
    locked(|p| p.clock.status_requested());
}
#[cfg(feature = "usb-command-bench")]
pub(super) fn bench_csw() {
    let now = cycles();
    locked(|p| p.clock.release(p.clock.submitted, now));
}
// Standalone bench only. Suppress one notification at the controller.
// Do not change the FIFO, latch, deadline, payload or completion status.
#[cfg(feature = "usb-command-bench")]
pub(in crate::usb_host) fn force_tick(index: u8) -> Result<(), Error> {
    locked(|p| {
        if index > 65 || p.phase != Phase::Idle || p.clock.force.is_some() {
            return Err(Error::NotReady);
        }
        p.clock.force = Some(index);
        Ok(())
    })
}
#[cfg(feature = "usb-command-bench")]
impl Pump {
    fn gate_for_test(&mut self) {
        if self.clock.muted {
            // Invoked only when issuing a *new* token after retirement,
            // never during retry. The new token may already have completed.
            self.clock.muted = false;
            set(CON0, SIEIE);
            csync();
        }
        let Some(target) = self.clock.force else {
            return;
        };
        let index = match self.command.step {
            Step::Cbw => 0,
            Step::Data => 1usize.saturating_add(self.used / MAX_PACKET),
            Step::Csw => 65,
            _ => return,
        };
        if index == usize::from(target) {
            self.clock.force = None;
            self.clock.muted = true;
            clear(CON0, SIEIE);
            csync();
        }
    }
}

struct Pump {
    #[cfg(feature = "usb-host-queue")]
    queue: queue::Queue,
    #[cfg(feature = "usb-command-bench")]
    clock: PairClock,
    #[cfg(feature = "usb-host-command")]
    command: Command,
    phase: Phase,
    start: u32,
    ticks: u32,
    retries: u8,
    reissued: u32,
    used: usize,
    limit: usize,
    waiter: Option<Waker>,
    stats: BulkInStats,
}

static PUMP: Mutex<RefCell<Pump>> = Mutex::new(RefCell::new(Pump::EMPTY));

impl Pump {
    const EMPTY: Self = Self {
        #[cfg(feature = "usb-host-queue")]
        queue: queue::Queue::EMPTY,
        #[cfg(feature = "usb-command-bench")]
        clock: PairClock {
            done: 0,
            last_data: 0,
            timing: BenchTiming {
                bins: [0; 8],
                to_data: 0,
                to_status: 0,
                resume: 0,
            },
            force: None,
            muted: false,
            assists: 0,
            releases: 0,
            submitted: 0,
            last_end: 0,
            gap: 0,
        },
        #[cfg(feature = "usb-host-command")]
        command: Command::EMPTY,
        phase: Phase::Idle,
        start: 0,
        ticks: 0,
        retries: 0,
        reissued: 0,
        used: 0,
        limit: 0,
        waiter: None,
        stats: BulkInStats {
            irq_packets: 0,
            assisted_packets: 0,
        },
    };
}

fn locked<T>(f: impl FnOnce(&mut Pump) -> T) -> T {
    critical_section::with(|cs| f(&mut PUMP.borrow_ref_mut(cs)))
}

// The scope marker belongs to the host, outside all returned futures.
// The sole controller must already have been taken before starting a read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Loan {
    #[default]
    Idle,
    Lent,
    Reading,
    Reported,
}

#[derive(Debug, Default)]
pub(in crate::usb_host) struct Owner {
    loan: Cell<Loan>,
}

pub(in crate::usb_host) struct Read<'a>(&'a Owner);

impl Drop for Read<'_> {
    fn drop(&mut self) {
        self.0.loan.set(Loan::Lent);
    }
}

impl Owner {
    pub(in crate::usb_host) fn check_idle(&self) {
        if self.loan.get() != Loan::Idle {
            // Do not rely on unwinding or Drop to quiesce USB0. Remember
            // a caught panic so dropping the host cannot report it twice.
            self.loan.set(Loan::Reported);
            let _retired = stop();
            detach();
            csync();
            abandoned();
        }
    }

    pub(in crate::usb_host) fn enter(&mut self) {
        self.check_idle();
        self.loan.set(Loan::Lent);
        locked(|p| {
            p.stats = BulkInStats::default();
            #[cfg(feature = "usb-command-bench")]
            {
                p.clock = PairClock::default();
            }
            #[cfg(feature = "usb-host-command")]
            {
                p.command = Command::EMPTY;
            }
        });
    }

    pub(in crate::usb_host) fn read(&self) -> Read<'_> {
        self.loan.set(Loan::Reading);
        Read(self)
    }

    pub(in crate::usb_host) fn leave(&mut self) -> Option<Waker> {
        let (abandoned, waiter) = stop();
        // A cancelled request drops its guard and controller. A forgotten
        // request leaves a marker even for a polled status wrapper.
        if !abandoned && self.loan.get() == Loan::Lent {
            self.loan.set(Loan::Idle);
        }
        waiter
    }

    pub(in crate::usb_host) fn stats(&self) -> BulkInStats {
        locked(|p| p.stats)
    }
}

#[cold]
#[allow(
    clippy::panic,
    reason = "Reusing a leaked USB0 loan is a firmware bug."
)]
fn abandoned() -> ! {
    panic!("USB0 host loan abandoned");
}

impl Drop for Owner {
    fn drop(&mut self) {
        // Releasing the board claim is also a handoff. Report an orphan
        // here if no explicit operation noticed it first.
        if self.loan.get() != Loan::Reported {
            self.check_idle();
        }
    }
}

// Revoke software access first. The caller must still detach + CSYNC
// before allowing any further use of DMA storage. Never wait on a stuck
// SIE during cancellation. Dropping a Waker can reenter the handler.
pub(in crate::usb_host) fn stop() -> (bool, Option<Waker>) {
    locked(Pump::revoke)
}

// Software accounting is committed only after a successful release.
// Never cross a request boundary or issue a token after a short packet.
fn advance(used: usize, limit: usize, count: usize) -> Result<(usize, bool), Error> {
    let next = used.checked_add(count).ok_or(Error::Protocol)?;
    if count > MAX_PACKET || next > limit || limit > BATCH {
        return Err(Error::Protocol);
    }
    Ok((next, count == MAX_PACKET && next < limit))
}

// The IRQ attachment has never published CONTROL to USB0. Only borrow
// it inside an actual packet or when draining Done, never on a stray IRQ
// during a polling attachment. A port handoff revokes the pump and resets
// USB0 before the next attachment can publish a different address map.
fn store_packet(start: usize, end: usize) -> Result<(), Error> {
    critical_section::with(|cs| {
        let stage = super::CONTROL.borrow(cs).0.as_array_of_cells();
        let dst = &stage[start..end];
        receive_bytes(super::Rx::Input, dst, dst.len())
    })
}

impl Pump {
    fn revoke(&mut self) -> (bool, Option<Waker>) {
        #[cfg(feature = "usb-command-bench")]
        {
            self.clock.force = None;
            self.clock.muted = false;
        }
        #[cfg(feature = "usb-host-queue")]
        self.queue.invalidate();
        let abandoned = self.phase != Phase::Idle;
        if abandoned {
            self.phase = Phase::Idle;
            clear(CON0, SIEIE);
            csync();
        }
        (abandoned, self.waiter.take())
    }

    fn begin(&mut self, limit: usize, ticks: u32) -> Result<(), Error> {
        if self.phase != Phase::Idle || !(1..=BATCH).contains(&limit) {
            return Err(Error::Protocol);
        }
        #[cfg(feature = "usb-host-command")]
        {
            self.command = Command::EMPTY;
        }
        // The previous polled CSW or an old vector may have left a latch.
        // Require an empty bank as well as draining the old cause.
        rd(INTR_RX)?;
        if rd(RXCSR)? & 0x21 != 0 {
            return Err(Error::Protocol);
        }
        self.used = 0;
        self.limit = limit;
        self.reissued = 0;
        self.ticks = ticks;
        wr(RX_ENABLE, EP1)?;
        set(CON0, SIEIE);
        csync();
        if let Err(error) = self.request() {
            // A timed-out command may yet take effect. Never expose it
            // to an interrupt, even between this return and Controller drop.
            detach();
            csync();
            return Err(error);
        }
        self.phase = Phase::Armed;
        Ok(())
    }

    fn request(&mut self) -> Result<(), Error> {
        #[cfg(feature = "usb-command-bench")]
        if self.command.step == Step::Csw {
            self.clock.status_requested();
        } else if self.used == 0 {
            let start = if self.command.step == Step::Data {
                self.command.submitted
            } else {
                self.clock.submitted
            };
            self.clock.timing.to_data = self
                .clock
                .timing
                .to_data
                .saturating_add(cycles().wrapping_sub(start));
        }
        wr(RXCSR, 0x20)?;
        self.retries = 15;
        self.start = cycles();
        #[cfg(feature = "usb-command-bench")]
        self.gate_for_test();
        Ok(())
    }

    // A late or duplicate IRQ can only prompt a fresh status check. Even
    // with the EP1 bit set, only a clean RxPktRdy grants access to INPUT.
    fn packet(&mut self, irq: bool) -> Result<Progress, Error> {
        #[cfg(feature = "usb-host-command")]
        if self.command.step == Step::Cbw {
            return self.retire_cbw(irq);
        }
        ssync();
        if rd(INTR_RX)? & EP1 == 0 && irq {
            return Ok(Progress::Pending);
        }
        let age = cycles().wrapping_sub(self.start);
        let expired = age >= self.ticks;
        let status = rd(RXCSR)?;
        match Packet::BulkIn.progress(status, &mut self.retries)? {
            Progress::Done => {}
            _ if expired => {
                return Err(if read(CON0) & (3 << 16) == 0 {
                    Error::Disconnected
                } else {
                    Error::PacketTimeout {
                        packet: "BULK IN",
                        status,
                    }
                });
            }
            Progress::Retry => {
                wr(RXCSR, 0x20)?; // Same packet, keep its original deadline.
                self.reissued = self.reissued.saturating_add(1);
                return Ok(Progress::Pending);
            }
            Progress::Pending => return Ok(Progress::Pending),
        }
        let count = usize::from(u16::from_le_bytes([rd(COUNT)?, rd(COUNT + 1)?]));
        #[cfg(feature = "usb-host-command")]
        match self.command.step {
            Step::Csw => return self.retire_csw(irq, count, status),
            Step::Data if count != MAX_PACKET || status & 0x20 != 0 => return Err(Error::Protocol),
            Step::Data | Step::Plain => {}
            _ => return Err(Error::Protocol),
        }
        let (next, more) = advance(self.used, self.limit, count)?;
        // receive checks the destination, executes SSYNC and performs
        // volatile reads while the single packet is still CPU-owned.
        #[cfg(feature = "usb-host-queue")]
        self.queue.store(self.used, next)?;
        #[cfg(not(feature = "usb-host-queue"))]
        store_packet(self.used, next)?;
        wr(RXCSR, 0x10)?;
        #[cfg(feature = "usb-command-bench")]
        {
            if !more {
                self.clock.last_data = cycles();
            }
            self.clock.timing.record(age);
        }
        self.used = next;
        let counter = if irq {
            &mut self.stats.irq_packets
        } else {
            &mut self.stats.assisted_packets
        };
        *counter = counter.saturating_add(1);
        #[cfg(feature = "usb-host-command")]
        if !more && self.command.step == Step::Data {
            return self.request_csw();
        }
        if more {
            self.request()?;
            Ok(Progress::Pending)
        } else {
            Ok(Progress::Done)
        }
    }

    fn service(&mut self, irq: bool) -> Option<Waker> {
        if self.phase != Phase::Armed {
            return None;
        }
        #[cfg(feature = "usb-command-bench")]
        if irq && self.clock.muted {
            return None;
        }
        // The tick is independent of the suspended task. Avoid competing
        // with normally progressing USB0 packets on the timer vector.
        if !irq && cycles().wrapping_sub(self.start) < Timers::CRYSTAL_HZ / 125 {
            return None;
        }
        let result = match self.packet(irq) {
            Ok(Progress::Pending | Progress::Retry) => return None,
            Ok(Progress::Done) => Ok(()),
            Err(error) => Err(error),
        };
        // Complete teardown here even if the waiter never polls again.
        // Ambiguous failure permits only direct detach, no SIE operations.
        clear(CON0, SIEIE);
        csync();
        // A failed whole command never falls back into Embassy midway.
        // Even a definite endpoint error requires a fresh attachment.
        #[cfg(feature = "usb-host-command")]
        let recover = self.command.step == Step::Plain || result.is_ok();
        #[cfg(not(feature = "usb-host-command"))]
        let recover = true;
        let result = if recover && reusable(result) {
            wr(RX_ENABLE, 0).and(result)
        } else {
            result
        };
        #[cfg(feature = "usb-host-queue")]
        let result = if self.queue.active() {
            // Still serialized. Only a checked, released CSW and a clean
            // RX mask transition permit a second TxPktRdy. A failed arm
            // can be ambiguous, so never retry it in this attachment.
            match result.and_then(|()| self.queue_boundary()) {
                Ok(true) => return self.waiter.take(),
                Ok(false) => Ok(()),
                Err(error) => {
                    self.queue.invalidate();
                    detach();
                    csync();
                    Err(error)
                }
            }
        } else {
            result
        };
        if !recover || !reusable(result) {
            detach();
            csync();
        }
        #[cfg(feature = "usb-command-bench")]
        {
            self.clock.muted = false;
            self.clock.force = None;
            self.clock.done = cycles();
        }
        self.phase = Phase::Done(result);
        self.waiter.take()
    }
}

/// Bind to the CPU0 USB0 controller interrupt (IRQ 9) exclusively.
/// Service at most one EP1 packet and wake the task at a batch boundary
/// or error. Outside an armed batch this does not touch the controller.
pub fn on_usb0_interrupt() {
    if crate::cpu0::on_cpu0()
        && let Some(waker) = locked(|p| p.service(true))
    {
        waker.wake();
    }
}

/// Call on CPU0 every 1–10 ms from a timer independent of the reader.
/// A missing USB0 edge or a forgotten reader cannot strand an armed batch
/// while this timer and TIMER4 run. Like IRQ 9, services at most one packet.
pub fn on_usb0_tick() {
    if crate::cpu0::on_cpu0()
        && let Some(waker) = locked(|p| p.service(false))
    {
        waker.wake();
    }
}

pub(in crate::usb_host) fn armed() -> bool {
    locked(|p| p.phase == Phase::Armed)
}

fn reusable(result: Result<(), Error>) -> bool {
    matches!(result, Ok(()) | Err(Error::Stall | Error::Transfer))
}

async fn wait() -> Result<(), Error> {
    poll_fn(|cx| {
        // Registration and the readiness check are one operation, even
        // when the interrupt arrived during clone or before first poll.
        let mut swap = Some(cx.waker().clone());
        locked(|p| match p.phase {
            Phase::Armed => {
                core::mem::swap(&mut p.waiter, &mut swap);
                Poll::Pending
            }
            Phase::Done(result) => {
                #[cfg(feature = "usb-command-bench")]
                {
                    p.clock.timing.resume = p
                        .clock
                        .timing
                        .resume
                        .saturating_add(cycles().wrapping_sub(p.clock.done));
                }
                Poll::Ready(result)
            }
            Phase::Idle => Poll::Ready(Err(Error::Protocol)),
        })
    })
    .await
}

// A completed pump cannot write CONTROL until its owner returns it to
// Idle. Limit each CPU0 critical section to one packet.
fn drain(dst: &mut [u8]) {
    for (index, chunk) in dst.chunks_mut(MAX_PACKET).enumerate() {
        critical_section::with(|cs| {
            let stage = super::CONTROL.borrow(cs).0.as_array_of_cells();
            let start = index.saturating_mul(MAX_PACKET);
            for (byte, src) in chunk.iter_mut().zip(&stage[start..]) {
                *byte = src.get();
            }
        });
    }
}

impl Controller {
    pub(super) async fn interrupt_in(
        &mut self,
        data: &mut [u8],
        completed: &mut u32,
    ) -> Result<usize, Error> {
        let mut total = 0usize;
        for dst in data.chunks_mut(BATCH) {
            self.busy = true;
            locked(|p| p.begin(dst.len(), self.packet_ticks))?;
            let result = wait().await;
            // Done closes the handlers' access to the stage until this
            // task returns the pump to Idle. Mask one packet at a time.
            let (used, retries) = locked(|p| (p.used, p.reissued));
            drain(&mut dst[..used]);
            locked(|p| p.phase = Phase::Idle);
            self.packet_retries = self.packet_retries.saturating_add(retries);
            *completed =
                completed.saturating_add(u32::try_from(used).map_err(|_| Error::Protocol)?);
            self.busy = !reusable(result);
            result?;
            total = total.saturating_add(used);
            if used < dst.len() {
                break;
            }
        }
        Ok(total)
    }
}

#[cfg(all(test, feature = "usb-embassy"))]
mod tests;

#[cfg(kani)]
mod proofs;

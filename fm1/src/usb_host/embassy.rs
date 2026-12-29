//! Embassy host pipes for one directly attached full-speed MSC device.
//!
//! The WL82 has one indexed register bank and a single pair of bulk DMA
//! buffers. The owner of the port lends the controller to one operation at a
//! time. A suspended transfer owns the controller by value. Dropping it stops
//! the PHY and leaves the port unusable until the next attachment. Even a
//! forgotten transfer cannot lend the same buffers to another pipe.
//!
//! This adapter supports control EP0 and one 64-byte bulk endpoint in each
//! direction. Probing and reading LUN 0 need no special setup. With
//! `usb-host-write`, writes require explicit per-command permission.
//! The default bulk packet deadline is 500 ms. The optional diagnostic
//! probe can observe the same pending IN request for up to two seconds.

#![forbid(unsafe_code)]

use core::{
    cell::{Cell, RefCell},
    time::Duration,
};
use embassy_usb_driver::{
    EndpointInfo, EndpointType, Speed,
    host::{
        DeviceEvent, HostError, PipeError, SplitInfo, TimeoutConfig, UsbHostAllocator,
        UsbHostController, UsbPipe, pipe,
    },
};

use super::{Controller, Diagnostics, Error, StorageHost, Timers, delay_ms};

#[cfg(feature = "usb-host-queue")]
pub(super) fn reserve_tags(lba: u32, next: u32, tag: u32) -> Result<u32, Error> {
    lba.checked_add(7).ok_or(Error::OutOfBounds)?;
    next.checked_add(7).ok_or(Error::OutOfBounds)?;
    tag.checked_add(2).ok_or(Error::NotReady)
}

/// What happened after a bulk IN packet was still pending at 500 ms.
/// The frame counter is local to USB0 and cannot establish whether a
/// device actually received any tokens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BulkInProbe {
    /// Packets that completed during observation, since attachment.
    pub late_packets: u32,
    /// Duration of the most recent observation beyond the first 500 ms.
    pub observation_ms: u32,
    /// USB frame counter advance during that interval, when measurable.
    pub frames: Option<u16>,
}

/// Bus state for one borrowed USB0 connection. Use a fresh instance and
/// Embassy bus state after disconnect, cancellation, or a failed transfer.
#[derive(Debug)]
pub struct Port<'h> {
    _host: &'h mut StorageHost,
    #[cfg(feature = "usb-host-irq")]
    interrupt: Option<&'h mut super::irq::Owner>,
    io: RefCell<Option<Controller>>,
    started: Cell<bool>,
    generation: Cell<u32>,
    slots: Cell<u8>,
    // Nonzero only while the corresponding live pipe has programmed EP1.
    #[cfg(feature = "usb-host-command")]
    pair: [Cell<u8>; 2],
    #[cfg(feature = "usb-host-command")]
    next_tag: Cell<u32>,
    #[cfg(feature = "usb-host-queue")]
    cached: Cell<Option<u32>>,
    trace: Cell<Diagnostics>,
    // A timeout consumes the controller. Preserve only the by-value
    // request, even if the enumerator then retries on the dead pipe.
    #[cfg(feature = "usb-command-bench")]
    ep0_timeout: Cell<Option<(u8, [u8; 8])>>,
    error: Cell<Option<Error>>,
    opcode: Cell<Option<u8>>,
    #[cfg(feature = "usb-host-write")]
    outgoing: Cell<Outgoing>,
}

/// IRQ-driven host. The BSP owns the port guard and lends only a shared
/// reference to the callback. A forgotten scope or bulk IN request is a
/// programming error. Reborrowing, changing roles or dropping this host
/// after abandonment detaches USB0 and panics. Ordinary cancellation is
/// supported. On firmware the panic handler must be terminal.
///
/// ```compile_fail
/// fn escape(h: &mut fm1::usb_host::InterruptStorageHost) {
///     let leaked = h.with_port(|bus| bus);
///     let _ = leaked.diagnostics();
/// }
/// ```
#[cfg(feature = "usb-host-irq")]
#[derive(Debug)]
pub struct InterruptStorageHost {
    // Revoke the ISR before StorageHost detaches and gives up the claim.
    owner: super::irq::Owner,
    host: StorageHost,
}

#[cfg(feature = "usb-host-irq")]
impl InterruptStorageHost {
    pub(super) fn new(port: crate::usb::UsbPort) -> Self {
        Self {
            owner: super::irq::Owner::default(),
            host: StorageHost {
                _detach: crate::usb::Detach,
                port,
            },
        }
    }

    fn lend(&mut self) -> Port<'_> {
        self.owner.enter();
        let mut port = self.host.embassy_port();
        port.interrupt = Some(&mut self.owner);
        port
    }

    /// Run a synchronous scope, e.g. a blocking executor. The caller
    /// cannot return the bus or a future that borrows it.
    ///
    /// # Panics
    /// Detaches and panics on a previously abandoned loan or IRQ batch.
    pub fn with_port<R>(&mut self, run: impl FnOnce(&Port<'_>) -> R) -> R {
        run(&self.lend())
    }

    /// Run one asynchronous connection. Dropping this future cancels the
    /// loan. Forgetting it can skip cleanup. The watchdog still services
    /// the current IRQ batch and the owner checks the loan before reuse.
    ///
    /// # Panics
    /// Detaches and panics on a previously abandoned loan or IRQ batch.
    pub async fn with_port_async<R>(&mut self, run: impl AsyncFnOnce(&Port<'_>) -> R) -> R {
        run(&self.lend()).await
    }

    /// Return USB0 after detaching. The original DMA contract still applies.
    ///
    /// # Panics
    /// Detaches and panics on an abandoned loan or IRQ batch.
    #[must_use]
    pub fn into_port(self) -> crate::usb::UsbPort {
        self.owner.check_idle();
        drop(self.owner);
        self.host.into_port()
    }
}

impl StorageHost {
    /// Lend the port to an Embassy storage bus for one connection.
    pub fn embassy_port(&mut self) -> Port<'_> {
        Port {
            _host: self,
            #[cfg(feature = "usb-host-irq")]
            interrupt: None,
            io: RefCell::new(None),
            started: Cell::new(false),
            generation: Cell::new(0),
            slots: Cell::new(0),
            #[cfg(feature = "usb-host-command")]
            pair: [Cell::new(0), Cell::new(0)],
            #[cfg(feature = "usb-host-command")]
            next_tag: Cell::new(0x8000_0000),
            #[cfg(feature = "usb-host-queue")]
            cached: Cell::new(None),
            trace: Cell::default(),
            #[cfg(feature = "usb-command-bench")]
            ep0_timeout: Cell::new(None),
            error: Cell::new(None),
            opcode: Cell::new(None),
            #[cfg(feature = "usb-host-write")]
            outgoing: Cell::new(Outgoing::ReadOnly),
        }
    }
}

impl Drop for Port<'_> {
    fn drop(&mut self) {
        // A forgotten future can still own the controller itself. Stop DMA
        // before the borrow of StorageHost ends even in that case.
        #[cfg(feature = "usb-host-irq")]
        let _retired = self.interrupt.as_mut().and_then(|owner| owner.leave());
        if self.io.get_mut().is_none() {
            crate::usb::detach();
            crate::registers::csync();
        }
    }
}

impl Port<'_> {
    #[cfg(any(
        all(test, feature = "usb-host-irq", feature = "usb-embassy"),
        all(kani, feature = "usb-command-bench")
    ))]
    pub(super) fn test_attach(&self, controller: Controller) {
        self.started.set(true);
        self.io.replace(Some(controller));
    }

    /// Permit one WRITE(10) for this exact run of 512-byte LUN 0 sectors.
    /// Issue the command immediately. Discard the port on cancellation,
    /// failure, or a media change. Check the run against device capacity
    /// first. Writing the wrong sectors can destroy data.
    #[cfg(feature = "usb-host-write")]
    pub fn permit_write(&self, lba: u32, blocks: core::num::NonZeroU16) {
        self.outgoing.set(Outgoing::Write { lba, blocks });
    }

    /// Permit one whole-LUN SYNCHRONIZE CACHE(10), with IMMED clear.
    #[cfg(feature = "usb-host-write")]
    pub fn permit_cache_flush(&self) {
        self.outgoing.set(Outgoing::Flush);
    }

    /// Observe bulk IN packets that are still pending after 500 ms.
    /// Allow two seconds total for such packets without resubmitting them.
    /// Call before enumeration. Control and OUT deadlines are unchanged.
    #[must_use]
    pub fn with_bulk_in_probe(self) -> Self {
        let mut trace = self.trace.get();
        trace.bulk_in_probe = Some(BulkInProbe::default());
        self.trace.set(trace);
        self
    }

    /// Root controller for [`embassy_usb::host::bus`](https://docs.rs/embassy-usb/0.7.0/embassy_usb/host/fn.bus.html).
    pub fn controller(&self) -> impl UsbHostController<'_, Allocator = &Self> {
        Root(self)
    }

    /// Most recent packet and recovery counters. Count bulk-only resets
    /// from the first SCSI command onward.
    #[must_use]
    pub fn diagnostics(&self) -> Diagnostics {
        self.trace.get()
    }

    /// Address and SETUP bytes of the first Embassy control packet
    /// timeout on this connection. Excludes direct bench header probes.
    /// This records software intent. It cannot establish receipt on the wire.
    #[cfg(feature = "usb-command-bench")]
    pub fn probe_control_timeout(&self) -> Option<(u8, [u8; 8])> {
        self.ep0_timeout.get()
    }

    /// Multi-packet IN service counts since borrowing this port.
    /// Returns `None` for the default polled host.
    #[cfg(feature = "usb-host-irq")]
    #[must_use]
    pub fn bulk_in_stats(&self) -> Option<super::BulkInStats> {
        self.interrupt.as_ref().map(|owner| owner.stats())
    }

    /// Snapshot of whether USB0 owns a multi-packet IN batch. Always
    /// `false` for the polled host. This is a scheduling hint only.
    ///
    /// A local polling loop that sees `true` must poll the read again
    /// with the task's real waker before sleeping. That poll registers
    /// the waiter or observes completion, even if the batch finished
    /// between the check and the poll. On `false`, continue polling or
    /// arrange another poll. Neither value authorizes buffer reuse.
    #[cfg(feature = "usb-host-irq")]
    #[must_use]
    pub fn bulk_in_armed(&self) -> bool {
        self.interrupt.is_some() && super::irq::armed()
    }

    #[cfg(feature = "usb-host-command")]
    fn clear_pair(&self, slot: Slot) {
        if slot != Slot::Output {
            self.pair[0].set(0);
        }
        if slot != Slot::Input {
            self.pair[1].set(0);
        }
    }

    /// Snapshot the last explicit eight-sector command in this attachment.
    /// A snapshot never authorizes copying, issuing a token or reusing DMA.
    #[cfg(feature = "usb-host-command")]
    #[must_use]
    pub fn command_sample(&self) -> Option<super::CommandSample> {
        self.interrupt.as_ref()?;
        super::irq::sample()
    }

    // Invalidate even for an ordinary Embassy pipe. This is the only
    // way to obtain the controller from this attachment.
    fn take_io(&self) -> Option<Controller> {
        #[cfg(feature = "usb-host-queue")]
        self.cached.set(None);
        self.io.take()
    }

    #[cfg(feature = "usb-host-command")]
    fn command_port(&self) -> Result<(&super::irq::Owner, u8), Error> {
        let owner = self.interrupt.as_ref().ok_or(Error::NotReady)?;
        let address = self.pair[0].get();
        if address == 0 || self.pair[1].get() != address || self.trace.get().bulk_in_probe.is_some()
        {
            return Err(Error::NotReady);
        }
        #[cfg(feature = "usb-host-write")]
        if self.outgoing.get() != Outgoing::ReadOnly {
            return Err(Error::NotReady);
        }
        Ok((owner, address))
    }

    /// Issue two exact READ(10)s on one controller loan. The IRQ may
    /// start the second after validating the first, before any task poll.
    /// Invalidate the victim before calling. The callback runs on the task
    /// after the first success and outside the pump lock. It may run even
    /// if the second command later fails. Keep polling through withdrawal.
    ///
    /// # Errors
    /// Requires a configured, idle IRQ attachment and two representable
    /// ranges. Use the capacity-checked Drive wrapper. Discard the
    /// connection after an error or dropping the enclosing operation.
    #[cfg(feature = "usb-host-queue")]
    pub async fn read_queued_irq(
        &self,
        lba: u32,
        next: u32,
        page: &mut super::CachePage,
        deliver: impl FnOnce(&[[u8; 512]; 8]),
    ) -> Result<super::PairResult, Error> {
        let (owner, address) = self.command_port()?;
        let tag = self.next_tag.get();
        let after = reserve_tags(lba, next, tag)?;
        let mut io = self.take_io().ok_or(Error::NotReady)?;
        let _loan = owner.read();
        self.next_tag.set(after);
        self.opcode.set(Some(0x28));
        let mut trace = self.trace.get();
        trace.phase = "PAIR";
        trace.data_bytes = 0;
        self.trace.set(trace);
        let result = io.pair8(address, lba, tag, next, page, deliver).await;
        trace.packet_retries = io.packet_retries;
        if let Ok(report) = result {
            trace.phase = "CSW";
            trace.data_bytes = if report.issued { 8192 } else { 4096 };
            self.io.replace(Some(io));
            if report.cached {
                self.cached.set(Some(next));
            }
        }
        self.trace.set(trace);
        self.error.set(result.err());
        result
    }

    /// Withdraw uncommitted results of this port's live pair. An unissued
    /// successor is suppressed. Issued commands still run through status.
    /// A committed first callback cannot be undone. Never drop the reader
    /// future to signal withdrawal. Returns true once on a live change.
    #[cfg(feature = "usb-host-queue")]
    pub fn discard_queued(&self) -> bool {
        self.interrupt.is_some() && (self.cached.take().is_some() || super::irq::discard())
    }

    /// Consume the validated successor on an exact physical match.
    /// Any intervening controller loan or change of attachment cancels
    /// the key. A failed lookup leaves the destination untouched.
    #[cfg(feature = "usb-host-queue")]
    pub fn take_queued(&self, lba: u32, dst: &mut [[u8; 512]; 8]) -> bool {
        self.cached.get() == Some(lba)
            && self.io.borrow().is_some()
            && self.command_port().is_ok()
            && self.cached.take() == Some(lba)
            && super::irq::take_cached(dst)
    }

    /// Read exactly eight 512-byte sectors of LUN zero over a configured
    /// IRQ port. Prefer fm1-fat32's capacity-checked Drive wrapper. Issue
    /// only at a clean BOT boundary with the two live Embassy bulk pipes.
    /// Discard the attachment after cancellation or a transport error.
    ///
    /// # Errors
    /// Rejects unconfigured, mismatched or occupied pipes and LBA overflow.
    /// Requires a matching passed CSW, zero residue and 4096 data bytes.
    #[cfg(feature = "usb-host-command")]
    pub async fn read_eight_irq(&self, lba: u32, dst: &mut [[u8; 512]; 8]) -> Result<(), Error> {
        self.execute_eight(lba, dst).await
    }

    /// Bench only. Complete and validate one READ even if the caller
    /// reclaims the destination. Ok reports a valid command completion.
    /// The target is single-use. Keep polling even after withdrawal.
    ///
    /// # Errors
    /// Returns NotReady before submission for a missing or used target.
    /// All transport errors remain fatal, including after withdrawal.
    #[cfg(feature = "usb-command-bench")]
    pub async fn probe_finish_eight(
        &self,
        lba: u32,
        target: &super::ProbeTarget<'_>,
    ) -> Result<(), Error> {
        if !target.claim() {
            return Err(Error::NotReady);
        }
        self.execute_eight(lba, target).await
    }

    #[cfg(feature = "usb-host-command")]
    async fn execute_eight<'a>(
        &self,
        lba: u32,
        dst: impl super::ReadDestination<'a>,
    ) -> Result<(), Error> {
        let (owner, address) = self.command_port()?;
        lba.checked_add(7).ok_or(Error::OutOfBounds)?;
        let tag = self.next_tag.get();
        let next = tag.checked_add(1).ok_or(Error::NotReady)?;
        let mut io = self.take_io().ok_or(Error::NotReady)?;
        let _loan = owner.read();
        self.next_tag.set(next);
        self.opcode.set(Some(0x28));
        let mut trace = self.trace.get();
        trace.phase = "READ8";
        trace.data_bytes = 0;
        self.trace.set(trace);
        let result = io.command8(address, lba, tag, dst).await;
        trace.packet_retries = io.packet_retries;
        if result.is_ok() {
            trace.data_bytes = 4096;
            trace.phase = "CSW";
        }
        self.trace.set(trace);
        self.error.set(result.err());
        if result.is_ok() {
            self.io.replace(Some(io));
        }
        // On error the local Controller detaches. Never retry a prefix.
        result
    }

    /// Read-only bench. Returns a guard mismatch outside the DMA footprint.
    #[cfg(feature = "usb-command-bench")]
    #[must_use]
    pub fn probe_guard_failure(&self) -> Option<(&'static str, usize)> {
        super::controller::guard_failure(self.interrupt.is_none())
    }

    /// Read the first eight bytes of the root device descriptor after
    /// opening the disk. The bench issues this only between SCSI commands.
    /// This does not allocate a second control pipe or reset a data toggle.
    ///
    /// # Errors
    /// Returns an error if the controller is busy, no bulk pipe has been
    /// configured, or the request fails. Discard that connection on error.
    #[cfg(feature = "usb-command-bench")]
    pub async fn probe_device_header(&self) -> Result<[u8; 8], Error> {
        let mut io = self.take_io().ok_or(Error::NotReady)?;
        #[cfg(feature = "usb-host-write")]
        self.outgoing.set(Outgoing::ReadOnly);
        let mut trace = self.trace.get();
        trace.phase = "EP0";
        self.trace.set(trace);
        let result = io.probe_device_header().await;
        self.finish(io, result)
            .map_err(|_| self.last_error().unwrap_or(Error::Transfer))
    }

    /// Standalone bench only. Withhold one USB0 notification on the next
    /// eight-sector command. Index 0 selects the CBW, 1..=64 data and 65
    /// the CSW. TIMER5 must still observe real completion before retirement.
    ///
    /// # Errors
    /// Returns NotReady for an invalid index, polled host or active loan.
    #[cfg(feature = "usb-command-bench")]
    pub fn probe_force_tick(&self, index: u8) -> Result<(), Error> {
        if self.interrupt.is_none() || self.io.borrow().is_none() {
            return Err(Error::NotReady);
        }
        super::irq::force_tick(index)
    }

    /// Take and clear the standalone bench timing counts. Use between
    /// commands on the IRQ attachment. No effect on transfer state.
    #[cfg(feature = "usb-command-bench")]
    #[must_use]
    pub fn probe_take_timings(&self) -> super::BenchTiming {
        super::irq::take_timing()
    }

    /// Last two statuses and the CBW between them on the standalone bench.
    /// Returns (number of observed status releases, gap ticks, wrapper assists) for a pair
    /// submitted consecutively on this port. Ignore after any transfer error.
    #[cfg(feature = "usb-command-bench")]
    #[must_use]
    pub fn probe_gap(&self) -> (u32, u32, u32) {
        super::irq::gap()
    }

    /// Retain the specific cause behind Embassy's generic pipe error.
    #[must_use]
    pub fn last_error(&self) -> Option<Error> {
        self.error.get()
    }

    /// Check for removal between operations, including while a cached
    /// directory is on screen. Confirmation detaches USB0 and invalidates
    /// the session. A busy pipe retains ownership and checks its own I/O.
    pub async fn disconnected(&self) -> bool {
        // End-of-packet signalling can briefly pull both lines low.
        // Require three consecutive idle samples before detaching.
        for sample in 0..3 {
            if sample != 0 {
                delay_ms(10).await;
            }
            match self.io.borrow().as_ref() {
                None => return self.error.get().is_some(),
                Some(io) if io.connected() => return false,
                Some(_) => {}
            }
        }
        self.take_io();
        self.error.set(Some(Error::Disconnected));
        true
    }

    async fn reset(&self, mut io: Controller) -> Result<(), Error> {
        self.generation.set(
            self.generation
                .get()
                .checked_add(1)
                .ok_or(Error::NotReady)?,
        );
        self.slots.set(0);
        #[cfg(feature = "usb-host-command")]
        self.clear_pair(Slot::Control);
        self.opcode.set(None);
        #[cfg(feature = "usb-host-write")]
        self.outgoing.set(Outgoing::ReadOnly);
        io.bulk_in_probe = self.trace.get().bulk_in_probe;
        io.reset().await?;
        self.error.set(None);
        self.io.replace(Some(io));
        Ok(())
    }

    // Start with the assigned EP0 pipe and its controller on loan.
    #[cfg(all(kani, feature = "usb-command-bench"))]
    pub(super) fn model_expiry(
        &self,
        io: Controller,
        r: Result<(), Error>,
    ) -> Result<(), PipeError> {
        self.started.set(true);
        let pipe = Pipe {
            port: self,
            slot: Slot::Control,
            address: 0,
            endpoint: 0,
            size: 8,
            generation: self.generation.get(),
            timeout: TimeoutConfig::default(),
            initialize: false,
        };
        assert!(self.io.borrow().is_none());
        let answer = self.finish(io, r);
        assert!(self.io.borrow().is_none());
        assert!(matches!(pipe.take(Slot::Control), Err(PipeError::Canceled)));
        answer
    }

    fn finish<T>(&self, io: Controller, result: Result<T, Error>) -> Result<T, PipeError> {
        let mut trace = self.trace.get();
        trace.packet_retries = io.packet_retries;
        trace.bulk_in_probe = io.bulk_in_probe;
        self.trace.set(trace);
        self.error.set(result.as_ref().err().copied());
        // Only an explicit endpoint error or completed transfer hands DMA
        // back to the CPU. A timeout or malformed length ends this session.
        if matches!(result, Ok(_) | Err(Error::Stall | Error::Transfer)) {
            self.io.replace(Some(io));
        }
        result.map_err(|error| match error {
            Error::Stall => PipeError::Stall,
            Error::Disconnected => PipeError::Disconnected,
            Error::PacketTimeout { .. } | Error::RegisterTimeout { .. } => PipeError::Timeout,
            _ => PipeError::BadResponse,
        })
    }
}

struct Root<'d, 'h>(&'d Port<'h>);

impl<'d, 'h: 'd> UsbHostController<'d> for Root<'d, 'h> {
    type Allocator = &'d Port<'h>;

    fn allocator(&self) -> Self::Allocator {
        self.0
    }

    async fn wait_for_device_event(&mut self) -> DeviceEvent {
        let port = self.0;
        if port.started.replace(true) {
            loop {
                delay_ms(10).await;
                if port.disconnected().await {
                    return DeviceEvent::Disconnected;
                }
            }
        }
        let result = match Controller::attach(
            #[cfg(feature = "usb-host-irq")]
            port.interrupt.is_some(),
        )
        .await
        {
            Ok(io) => port.reset(io).await,
            Err(error) => Err(error),
        };
        match result {
            Ok(()) => DeviceEvent::Connected(Speed::Full),
            Err(error) => {
                port.error.set(Some(error));
                DeviceEvent::Disconnected
            }
        }
    }

    async fn bus_reset(&mut self) {
        if let Some(io) = self.0.take_io()
            && let Err(error) = self.0.reset(io).await
        {
            self.0.error.set(Some(error));
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Slot {
    Control = 1,
    Input = 2,
    Output = 4,
}

fn validate<T: pipe::Type, D: pipe::Direction>(
    address: u8,
    ep: &EndpointInfo,
    split: Option<SplitInfo>,
) -> Result<Slot, HostError> {
    let endpoint = u8::from(ep.addr);
    if address > 127 || split.is_some() || ep.ep_type != T::ep_type() || endpoint & 0x70 != 0 {
        return Err(HostError::InvalidDescriptor);
    }
    match ep.ep_type {
        EndpointType::Control
            if ep.addr.index() == 0
                && D::is_in()
                && D::is_out()
                && matches!(ep.max_packet_size, 8 | 16 | 32 | 64) =>
        {
            Ok(Slot::Control)
        }
        EndpointType::Bulk
            if address != 0
                && ep.addr.index() != 0
                && ep.max_packet_size == 64
                && D::is_in() != D::is_out()
                && ep.addr.is_in() == D::is_in() =>
        {
            Ok(if D::is_in() {
                Slot::Input
            } else {
                Slot::Output
            })
        }
        _ => Err(HostError::OutOfPipes),
    }
}

/// One direction of EP1 or the bidirectional control endpoint.
#[derive(Debug)]
pub struct Pipe<'d, 'h> {
    port: &'d Port<'h>,
    slot: Slot,
    generation: u32,
    address: u8,
    endpoint: u8,
    size: u8,
    timeout: TimeoutConfig,
    initialize: bool,
}

impl<'d, 'h: 'd> UsbHostAllocator<'d> for &'d Port<'h> {
    type Pipe<T: pipe::Type, D: pipe::Direction> = Pipe<'d, 'h>;

    fn alloc_pipe<T: pipe::Type, D: pipe::Direction>(
        &self,
        address: u8,
        ep: &EndpointInfo,
        split: Option<SplitInfo>,
    ) -> Result<Self::Pipe<T, D>, HostError> {
        let slot = validate::<T, D>(address, ep, split)?;
        if self.io.borrow().is_none() {
            return Err(HostError::NoSuchDevice);
        }
        let mask = self.slots.get();
        if mask & slot as u8 != 0 {
            return Err(HostError::OutOfPipes);
        }
        self.slots.set(mask | slot as u8);
        Ok(Pipe {
            port: self,
            slot,
            address,
            endpoint: ep.addr.into(),
            size: ep.max_packet_size.to_le_bytes()[0],
            generation: self.generation.get(),
            timeout: TimeoutConfig::default(),
            initialize: true,
        })
    }
}

impl Drop for Pipe<'_, '_> {
    fn drop(&mut self) {
        if self.generation == self.port.generation.get() {
            #[cfg(feature = "usb-host-command")]
            if self.slot != Slot::Control {
                self.port.clear_pair(self.slot);
            }
            self.port
                .slots
                .set(self.port.slots.get() & !(self.slot as u8));
        }
    }
}

// Round up to a crystal cycle. Clamp below one TIMER4 rollover so the
// wrapping deadline comparison remains valid for oversized requests.
fn ticks(duration: Duration) -> u32 {
    let ticks = duration
        .as_nanos()
        .saturating_mul(u128::from(Timers::CRYSTAL_HZ))
        .div_ceil(1_000_000_000);
    u32::try_from(ticks).unwrap_or(u32::MAX).min(u32::MAX / 2)
}

impl Pipe<'_, '_> {
    fn take(&self, slot: Slot) -> Result<Controller, PipeError> {
        if self.generation != self.port.generation.get() || self.slot != slot {
            return Err(PipeError::Canceled);
        }
        let io = self.port.take_io().ok_or(PipeError::Canceled)?;
        self.port.error.set(None);
        Ok(io)
    }

    async fn control(&self, setup: &[u8; 8], buf: &mut [u8]) -> Result<usize, PipeError> {
        let mut io = self.take(Slot::Control)?;
        #[cfg(feature = "usb-host-write")]
        self.port.outgoing.set(Outgoing::ReadOnly);
        let mut trace = self.port.trace.get();
        if setup[..2] == [0x21, 0xff] {
            if self.port.opcode.get().is_some() {
                trace.recoveries = trace.recoveries.saturating_add(1);
            }
            trace.phase = "RESET";
        } else if setup[..2] != [0x02, 1] {
            trace.phase = "EP0";
        }
        self.port.trace.set(trace);
        io.packet_ticks = ticks(if buf.is_empty() {
            self.timeout.no_data_timeout
        } else {
            self.timeout.data_timeout
        });
        let result = io
            .control(self.address, *setup, self.size, buf)
            .await
            .and_then(|n| {
                if n == buf.len() {
                    Ok(n)
                } else {
                    Err(Error::Protocol)
                }
            });
        #[cfg(feature = "usb-command-bench")]
        if matches!(result, Err(Error::PacketTimeout { .. }))
            && self.port.ep0_timeout.get().is_none()
        {
            self.port.ep0_timeout.set(Some((self.address, *setup)));
        }
        self.port.finish(io, result)
    }

    fn bulk(&mut self, slot: Slot, trace: Diagnostics) -> Result<Controller, PipeError> {
        let mut io = self.take(slot)?;
        self.port.trace.set(trace);
        io.packet_ticks = Timers::CRYSTAL_HZ / 2;
        // Program one half of EP1 only once per allocation or CLEAR_HALT.
        // Programming both halves would rewind the other pipe's data toggle.
        if self.initialize {
            let result = match slot {
                Slot::Input => io.configure_input(self.address, self.endpoint),
                Slot::Output => io.configure_output(self.address, self.endpoint),
                Slot::Control => unreachable!(),
            };
            if let Err(error) = result {
                return self.port.finish(io, Err(error));
            }
            #[cfg(feature = "usb-host-command")]
            self.port.pair[usize::from(slot == Slot::Output)].set(self.address);
            self.initialize = false;
        }
        Ok(io)
    }
}

const REQUEST_SENSE: u8 = 0x03;

// A data stage is valid only after its own wrapper completed.
// Check the entire command apart from the tag, which Embassy tracks.
#[cfg(feature = "usb-host-write")]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Outgoing {
    ReadOnly,
    Write {
        lba: u32,
        blocks: core::num::NonZeroU16,
    },
    Data(core::num::NonZeroU16),
    Flush,
}

#[cfg(feature = "usb-host-write")]
impl Outgoing {
    fn accepts(self, buf: &[u8]) -> bool {
        let (opcode, lba, blocks) = match self {
            Self::ReadOnly => return read_only(buf),
            Self::Data(n) => return buf.len() == usize::from(n.get()) * 512,
            Self::Write { lba, blocks } => {
                // The exclusive end fits the same u32 as the LUN capacity.
                if lba.checked_add(u32::from(blocks.get())).is_none() {
                    return false;
                }
                (0x2a, lba, blocks.get())
            }
            Self::Flush => (0x35, 0, 0),
        };
        // BOT 1.0 section 5.1. The transfer length is little endian.
        // The SCSI CDB uses big endian for the LBA and sector count.
        let mut expected = [0; 31];
        expected[..4].copy_from_slice(b"USBC");
        expected[8..12].copy_from_slice(&(u32::from(blocks) << 9).to_le_bytes());
        expected[14] = 10;
        expected[15] = opcode;
        expected[17..21].copy_from_slice(&lba.to_be_bytes());
        expected[22..24].copy_from_slice(&blocks.to_be_bytes());
        buf.len() == 31 && buf[..4] == expected[..4] && buf[8..] == expected[8..]
    }
}

// The only outbound payloads in this read-only profile are 31-byte
// Bulk-Only Transport command wrappers. Limit the command set even if a
// caller constructs an Embassy MSC class driver directly from this port.
fn read_only(buf: &[u8]) -> bool {
    if buf.len() != 31 || &buf[..4] != b"USBC" || buf[13] != 0 {
        return false;
    }
    // BOT 1.0 section 5.1 packs the flags, LUN and CDB length immediately
    // before the SCSI command. Only TEST UNIT READY lacks a data phase.
    match (buf[15], buf[14]) {
        (0x00, 6) => buf[8..12] == [0; 4],
        (REQUEST_SENSE, 6) | (0x25 | 0x28, 10) => buf[12] == 0x80,
        (0x9e, 16) => buf[12] == 0x80 && buf[16] == 0x10, // READ CAPACITY(16)
        _ => false,
    }
}

fn check_length(n: usize, expected: usize, sense: bool) -> Result<usize, Error> {
    // REQUEST SENSE may end after the additional sense code and qualifier
    // at bytes 12 and 13. Sector, capacity and status replies are fixed size.
    if n == expected || (sense && expected == 18 && (14..18).contains(&n)) {
        Ok(n)
    } else {
        Err(Error::Protocol)
    }
}

impl<T: pipe::Type, D: pipe::Direction> UsbPipe<T, D> for Pipe<'_, '_> {
    async fn control_in(&mut self, setup: &[u8; 8], buf: &mut [u8]) -> Result<usize, PipeError> {
        self.control(setup, buf).await
    }

    async fn control_out(&mut self, setup: &[u8; 8], buf: &[u8]) -> Result<(), PipeError> {
        if !buf.is_empty() {
            return Err(PipeError::BadResponse);
        }
        self.control(setup, &mut []).await.map(|_| ())
    }

    async fn request_out(&mut self, buf: &[u8], zlp: bool) -> Result<(), PipeError> {
        #[cfg(feature = "usb-host-write")]
        let outgoing = self.port.outgoing.replace(Outgoing::ReadOnly);
        #[cfg(feature = "usb-host-write")]
        if zlp || !outgoing.accepts(buf) {
            return Err(PipeError::BadResponse);
        }
        #[cfg(not(feature = "usb-host-write"))]
        if zlp || !read_only(buf) {
            return Err(PipeError::BadResponse);
        }
        let mut trace = self.port.trace.get();
        #[cfg(feature = "usb-host-write")]
        if let Outgoing::Data(_) = outgoing {
            trace.phase = "OUT";
            let mut io = self.bulk(Slot::Output, trace)?;
            // bulk_out retires each 64-byte packet before reusing the
            // permanent TX slot. Preserve the retired prefix on failure.
            trace.data_bytes = 0;
            let result = io.bulk_out(buf, &mut trace.data_bytes).await;
            self.port.trace.set(trace);
            return self.port.finish(io, result);
        }
        // Embassy automatically asks for sense data after a failed command.
        // Keep the byte count from the original command visible to the caller.
        if buf[15] == REQUEST_SENSE {
            trace.phase = "SENSE";
        } else {
            trace.phase = "CBW";
            trace.data_bytes = 0;
        }
        let mut io = self.bulk(Slot::Output, trace)?;
        self.port.opcode.set(Some(buf[15]));
        // The CBW is framing. Only the subsequent payload contributes
        // to Diagnostics::data_bytes.
        let result = io.bulk_out(buf, &mut 0).await;
        #[cfg(feature = "usb-host-write")]
        if result.is_ok()
            && let Outgoing::Write { blocks, .. } = outgoing
        {
            self.port.outgoing.set(Outgoing::Data(blocks));
        }
        self.port.finish(io, result)
    }

    async fn request_in(&mut self, buf: &mut [u8]) -> Result<usize, PipeError> {
        #[cfg(feature = "usb-host-write")]
        self.port.outgoing.set(Outgoing::ReadOnly);
        // In this profile only the status wrapper has a 13-byte payload.
        // Embassy 0.1 checks CSW residue but discards the DATA byte count.
        // Enforce the fixed response length before publishing any sector.
        let status = buf.len() == 13;
        let mut trace = self.port.trace.get();
        let sense = self.port.opcode.get() == Some(REQUEST_SENSE);
        trace.phase = match (sense, status) {
            (true, _) => "SENSE",
            (_, true) => "CSW",
            _ => "DATA",
        };
        let mut io = self.bulk(Slot::Input, trace)?;
        #[cfg(feature = "usb-host-irq")]
        let _read = self.port.interrupt.as_ref().map(|owner| owner.read());
        let mut completed = 0;
        let result = io.bulk_in(buf, &mut completed).await;
        if !status && !sense {
            trace.data_bytes = completed;
        }
        self.port.trace.set(trace);
        let exact = result.and_then(|n| check_length(n, buf.len(), sense));
        self.port.finish(io, exact)
    }

    fn set_timeout(&mut self, timeout: TimeoutConfig) {
        self.timeout = timeout;
    }

    fn reset_data_toggle(&mut self) {
        #[cfg(feature = "usb-host-command")]
        if self.generation == self.port.generation.get() && self.slot != Slot::Control {
            self.port.clear_pair(self.slot);
        }
        self.initialize = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Board,
        registers::read,
        usb::{self, tests::USB},
    };
    use core::{
        pin::pin,
        task::{Context, Waker},
    };
    use embassy_usb_driver::host::SplitSpeed;

    #[test]
    #[cfg(feature = "usb-host-write")]
    fn write_permits_bind_direction_lun_size_and_address() {
        let mut cbw = [0; 31];
        cbw[..4].copy_from_slice(b"USBC");
        cbw[4] = 42;
        cbw[14] = 10;
        cbw[15] = 0x35;
        assert!(Outgoing::Flush.accepts(&cbw));
        assert!(!Outgoing::ReadOnly.accepts(&cbw));
        cbw[9] = 2;
        cbw[15] = 0x2a;
        cbw[17..21].copy_from_slice(&[1, 2, 3, 4]);
        cbw[23] = 1;
        let one = core::num::NonZeroU16::MIN;
        let permit = Outgoing::Write {
            lba: 0x0102_0304,
            blocks: one,
        };
        assert!(permit.accepts(&cbw));
        assert!(!Outgoing::ReadOnly.accepts(&cbw));
        assert!(!Outgoing::Flush.accepts(&cbw));
        assert!(!Outgoing::Data(one).accepts(&cbw));
        for i in (0..4).chain(8..31) {
            let mut bad = cbw;
            bad[i] ^= 1;
            assert!(!permit.accepts(&bad));
        }
        assert!(Outgoing::Data(one).accepts(&[0; 512]));
        assert!(!Outgoing::ReadOnly.accepts(&[0; 512]));
        assert!(!Outgoing::Data(one).accepts(&[0; 511]));
        assert!(!Outgoing::Data(one).accepts(&[0; 513]));
    }

    #[test]
    #[cfg(feature = "usb-host-write")]
    fn sector_run_binds_both_lengths_and_cannot_wrap() {
        let mut cbw = [0; 31];
        cbw[..4].copy_from_slice(b"USBC");
        cbw[14] = 10;
        cbw[15] = 0x2a;
        for n in [2u16, 16, 257, u16::MAX] {
            let blocks = core::num::NonZeroU16::new(n).expect("positive count");
            let lba = u32::MAX - u32::from(n);
            let permit = Outgoing::Write { lba, blocks };
            cbw[8..12].copy_from_slice(&(u32::from(n) * 512).to_le_bytes());
            cbw[17..21].copy_from_slice(&lba.to_be_bytes());
            cbw[22..24].copy_from_slice(&n.to_be_bytes());
            assert!(permit.accepts(&cbw));
            for byte in (8..12).chain(17..21).chain(22..24) {
                let mut bad = cbw;
                bad[byte] ^= 1;
                assert!(!permit.accepts(&bad));
            }
            cbw[17..21].copy_from_slice(&u32::MAX.to_be_bytes());
            assert!(
                !Outgoing::Write {
                    lba: u32::MAX,
                    blocks
                }
                .accepts(&cbw)
            );
        }
        let data = Outgoing::Data(core::num::NonZeroU16::new(16).expect("positive count"));
        assert!(data.accepts(&[0; 8192]));
        assert!(!data.accepts(&[0; 512]));
        assert!(!data.accepts(&[0; 8193]));
    }

    #[test]
    fn direct_control_and_bulk_endpoints_only() {
        let mut ep = EndpointInfo::new(
            0.into(),
            EndpointType::Control,
            8,
            embassy_usb_driver::EndpointInterval::NONE,
        );
        assert_eq!(
            validate::<pipe::Control, pipe::InOut>(0, &ep, None),
            Ok(Slot::Control)
        );
        ep.ep_type = EndpointType::Bulk;
        ep.max_packet_size = 64;
        ep.addr = 0x82.into();
        assert_eq!(
            validate::<pipe::Bulk, pipe::In>(1, &ep, None),
            Ok(Slot::Input)
        );
        assert!(validate::<pipe::Bulk, pipe::Out>(1, &ep, None).is_err());
        let split = SplitInfo::new(1, 1, SplitSpeed::Full);
        assert!(validate::<pipe::Bulk, pipe::In>(2, &ep, Some(split)).is_err());
        ep.addr = 3.into();
        assert_eq!(
            validate::<pipe::Bulk, pipe::Out>(1, &ep, None),
            Ok(Slot::Output)
        );
        ep.max_packet_size = 32;
        assert!(validate::<pipe::Bulk, pipe::Out>(1, &ep, None).is_err());
    }

    #[test]
    fn only_probe_and_read_commands_reach_the_drive() {
        let mut command = [0; 31];
        command[..4].copy_from_slice(b"USBC");
        command[14] = 6;
        assert!(read_only(&command));
        command[9] = 2;
        command[14] = 10;
        command[15] = 0x28;
        assert!(!read_only(&command));
        command[12] = 0x80;
        assert!(read_only(&command));
        assert!(!read_only(&command[..30]));
        command[15] = 0x2a; // WRITE(10)
        assert!(!read_only(&command));
        command[14] = 16;
        command[15] = 0x9e;
        assert!(!read_only(&command));
        command[16] = 0x10;
        assert!(read_only(&command));
        command[13] = 1;
        assert!(!read_only(&command));
    }

    #[test]
    fn short_packets_must_not_publish_partial_sectors() {
        assert_eq!(check_length(512, 512, false), Ok(512));
        assert_eq!(check_length(511, 512, false), Err(Error::Protocol));
        assert_eq!(check_length(14, 18, true), Ok(14));
        assert_eq!(check_length(13, 18, true), Err(Error::Protocol));
        assert_eq!(check_length(12, 13, true), Err(Error::Protocol));
    }

    #[test]
    fn control_deadlines_round_up_and_fit_the_wrapping_clock() {
        assert_eq!(ticks(Duration::from_nanos(1)), 1);
        assert_eq!(ticks(Duration::from_millis(500)), Timers::CRYSTAL_HZ / 2);
        assert_eq!(ticks(Duration::MAX), u32::MAX / 2);
    }

    #[test]
    fn cancelling_root_attachment_disables_the_phy() {
        let _claim = USB.lock().expect("exclusive test port");
        let board = Board::init();
        let mut host = StorageHost {
            _detach: usb::Detach,
            port: board.take_usb().expect("idle port"),
        };
        let port = host.embassy_port();
        let mut root = port.controller();
        {
            let mut attach = pin!(root.wait_for_device_event());
            let mut cx = Context::from_waker(Waker::noop());
            for _ in 0..30 {
                assert!(attach.as_mut().poll(&mut cx).is_pending());
            }
            assert_ne!(read(usb::CON0), 0);
        }
        assert_eq!(read(usb::CON0), 0);
        assert!(board.take_usb().is_none());
        drop(root);
        drop(port);
        let idle = host.into_port();
        assert!(board.take_usb().is_none());
        assert_eq!(read(usb::IO), 0x0c);
        drop(idle);
        assert!(board.take_usb().is_some());
    }
}

#[cfg(all(kani, feature = "usb-host-queue", feature = "usb-command-bench"))]
impl Port<'_> {
    // Install an independently generated cache key on a configured model
    // port. Legal key creation is checked separately on the pair future.
    pub(super) fn model_cached(&self, io: Controller, key: u32, intervene: bool, configured: bool) {
        self.test_attach(io);
        self.pair[0].set(1);
        self.pair[1].set(if configured { 1 } else { 2 });
        self.cached.set(Some(key));
        if intervene {
            let io = self.take_io().expect("model controller");
            self.io.replace(Some(io));
        }
    }
}

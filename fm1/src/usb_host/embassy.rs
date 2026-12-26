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
    io: RefCell<Option<Controller>>,
    started: Cell<bool>,
    generation: Cell<u32>,
    slots: Cell<u8>,
    trace: Cell<Diagnostics>,
    error: Cell<Option<Error>>,
    opcode: Cell<Option<u8>>,
    #[cfg(feature = "usb-host-write")]
    outgoing: Cell<Outgoing>,
}

impl StorageHost {
    /// Lend the port to an Embassy storage bus for one connection.
    pub fn embassy_port(&mut self) -> Port<'_> {
        Port {
            _host: self,
            io: RefCell::new(None),
            started: Cell::new(false),
            generation: Cell::new(0),
            slots: Cell::new(0),
            trace: Cell::default(),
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
        if self.io.get_mut().is_none() {
            crate::usb::detach();
            crate::registers::csync();
        }
    }
}

impl Port<'_> {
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
        self.io.take();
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
        self.opcode.set(None);
        #[cfg(feature = "usb-host-write")]
        self.outgoing.set(Outgoing::ReadOnly);
        io.bulk_in_probe = self.trace.get().bulk_in_probe;
        io.reset().await?;
        self.error.set(None);
        self.io.replace(Some(io));
        Ok(())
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
        let result = match Controller::attach().await {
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
        if let Some(io) = self.0.io.take()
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
        let io = self.port.io.take().ok_or(PipeError::Canceled)?;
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

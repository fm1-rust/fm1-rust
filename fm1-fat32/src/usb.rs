//! Access to a directly attached full-speed stick via Embassy.
//!
//! Connect one externally powered stick to the FM-1 and start the
//! Embassy time driver before polling [`enumerate`]. Use a fresh [`Port`]
//! and [`BusState`] per attempt. The [`Device`] owns the USB pipes and
//! lends them to a single read-only [`Drive`] on logical unit zero.
//!
//! Pass the drive directly to [`crate::Volume::mount`]. Discard the
//! volume, its cursors, and the connection on removal or failed I/O.
//! With `usb-write`, explicitly consume the drive with `into_writable` to
//! enable writes. Flush the file, sync the volume, then
//! flush the device cache before removal. Never retry an ambiguous write.
//!
//! ```no_run
//! use fm1::usb_host::{Error as UsbError, Port};
//! use fm1_fat32::{Error, Volume, usb::{BusState, enumerate}};
//!
//! async fn has_files(port: &Port<'_>) -> Result<bool, Error<UsbError>> {
//!     let state = BusState::new();
//!     let device = enumerate(port, &state).await.map_err(Error::Device)?;
//!     let drive = device.open().await.map_err(Error::Device)?;
//!     let mut volume = Volume::mount(drive).await?;
//!     let mut root = volume.open_root();
//!     Ok(volume.next_entry(&mut root).await?.is_some())
//! }
//! ```

use core::{cell::Cell, fmt};

use embassy_time::Timer;
pub use embassy_usb::host::BusState;
use embassy_usb::{
    class::msc::host::{BlockCapacity, MscDevice, MscError, MscLun},
    host::{BusHandle, BusRoute, EnumerationError, bus},
};
use embassy_usb_driver::{
    Speed,
    host::{DeviceEvent, PipeError},
};
use fm1::usb_host::{Diagnostics, Error, Port};

use crate::{BLOCK_SIZE, BlockDevice};

type Allocator<'d, 'h> = BusHandle<'d, &'d Port<'h>>;

// Release the assigned address after the class pipes, including when
// setup is cancelled between SET_CONFIGURATION and opening the drive.
struct Address<'d, 'h> {
    bus: Allocator<'d, 'h>,
    number: u8,
}

impl Drop for Address<'_, '_> {
    fn drop(&mut self) {
        self.bus.free_address(self.number);
    }
}

/// An enumerated USB mass-storage interface on the FM-1 root port.
pub struct Device<'d, 'h> {
    msc: MscDevice<'d, Allocator<'d, 'h>>,
    address: Address<'d, 'h>,
    port: &'d Port<'h>,
    opened: Cell<bool>,
}

impl fmt::Debug for Device<'_, '_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Device")
            .field("address", &self.address.number)
            .field("interface", &self.msc.interface())
            .finish_non_exhaustive()
    }
}

/// Wait for one attachment and bind Embassy's SCSI bulk-only driver.
///
/// # Errors
/// Reports a root-port error, failed control transfer, or unsupported
/// configuration. Discard this port and bus state before reconnecting.
pub async fn enumerate<'d, 'h: 'd>(
    port: &'d Port<'h>,
    state: &'d BusState,
) -> Result<Device<'d, 'h>, Error> {
    let (mut root, bus) = bus(port.controller(), state);
    match root.wait_for_device_event().await {
        DeviceEvent::Connected(Speed::Full) => {}
        DeviceEvent::Disconnected => return Err(port.last_error().unwrap_or(Error::Disconnected)),
        _ => return Err(port.last_error().unwrap_or(Error::Unsupported)),
    }

    let mut config = [0; 320];
    let (info, len) = bus
        .enumerate(BusRoute::Direct(Speed::Full), &mut config)
        .await
        .map_err(|error| match error {
            EnumerationError::Transfer(pipe) => pipe_error(port, pipe),
            EnumerationError::InvalidDescriptor => Error::Protocol,
            EnumerationError::RequestFailed => port.last_error().unwrap_or(Error::Transfer),
            EnumerationError::ConfigBufferTooSmall(_) | EnumerationError::NoPipe => {
                Error::Unsupported
            }
        })?;
    let address = Address {
        bus,
        number: info.device_address,
    };

    // Keep the browser's 100 ms settling interval after SET_CONFIGURATION
    // before Embassy probes the interface with GET_MAX_LUN.
    Timer::after_millis(100).await;
    let msc = MscDevice::new(&address.bus, &info, &config[..len])
        .await
        .map_err(|error| msc_error(port, error))?;
    // A single-LUN device can stall GET_MAX_LUN. A hardware timeout or
    // disconnect still makes the current DMA session unusable.
    if let Some(error) = port.last_error().filter(|e| *e != Error::Stall) {
        return Err(error);
    }
    Ok(Device {
        msc,
        address,
        port,
        opened: Cell::new(false),
    })
}

impl<'d, 'h> Device<'d, 'h> {
    /// Open logical unit zero once, after checking readiness and capacity.
    ///
    /// # Errors
    /// Returns [`Error::NotReady`] on a second open or after five unsuccessful
    /// readiness checks. Propagates transport and unsupported geometry errors.
    pub async fn open(&self) -> Result<Drive<'_, 'd, 'h>, Error> {
        // A cancelled probe or read can leave a reply pending. Do not let
        // another handle on this interface bypass the reconnect requirement.
        if self.opened.replace(true) {
            return Err(Error::NotReady);
        }
        let mut lun = self
            .msc
            .lun(0)
            .map_err(|error| msc_error(self.port, error))?;
        for attempt in 1..=5 {
            // Embassy fetches REQUEST SENSE on failure. Only NOT READY
            // and UNIT ATTENTION produce Ok(false) and warrant waiting.
            if lun
                .test_unit_ready()
                .await
                .map_err(|error| msc_error(self.port, error))?
            {
                break;
            }
            if attempt == 5 {
                return Err(Error::NotReady);
            }
            Timer::after_millis(100).await;
        }
        let cap = lun
            .capacity()
            .await
            .map_err(|error| msc_error(self.port, error))?;
        let blocks = capacity(cap, self.port.diagnostics().data_bytes)?;
        Ok(Drive {
            lun,
            port: self.port,
            blocks,
            ready: true,
        })
    }
}

fn capacity(cap: BlockCapacity, received: u32) -> Result<u32, Error> {
    let blocks = u32::try_from(cap.block_count).map_err(|_| Error::Unsupported)?;
    // READ CAPACITY(10) supplies two four-byte words. A valid request for
    // READ CAPACITY(16) implies at least 2^32 blocks, already rejected above.
    if received != 8 {
        return Err(Error::Protocol);
    }
    if blocks == 0 || cap.block_size != 512 {
        return Err(Error::Unsupported);
    }
    Ok(blocks)
}

/// A read-only 512-byte sector device borrowing an Embassy MSC interface.
pub struct Drive<'a, 'd, 'h> {
    lun: MscLun<'a, 'd, Allocator<'d, 'h>>,
    port: &'d Port<'h>,
    blocks: u32,
    ready: bool,
}

impl fmt::Debug for Drive<'_, '_, '_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Drive")
            .field("blocks", &self.blocks)
            .field("ready", &self.ready)
            .finish_non_exhaustive()
    }
}

impl Drive<'_, '_, '_> {
    /// Number of addressable 512-byte sectors.
    #[must_use]
    pub fn blocks(&self) -> u32 {
        self.blocks
    }

    /// Last command phase, acknowledged data bytes, and transport counters.
    #[must_use]
    pub fn diagnostics(&self) -> Diagnostics {
        // The pipe can report that it received a status wrapper, but
        // only the class driver knows whether that wrapper was valid.
        let mut report = self.port.diagnostics();
        if self.ready {
            report.phase = "IDLE";
        }
        report
    }

    /// Submit one complete READ(10) through USB0. Enumeration and other
    /// sizes use Embassy. Keep this drive and its two configured pipes
    /// borrowed until status has been checked.
    ///
    /// # Errors
    /// Requires an interrupt attachment and eight in-range sectors. As
    /// with read, discard the drive on cancellation or transport failure.
    #[cfg(feature = "usb-command")]
    pub async fn read_eight_irq(
        &mut self,
        lba: u32,
        dst: &mut [[u8; BLOCK_SIZE]; 8],
    ) -> Result<(), Error> {
        if !self.ready {
            return Err(Error::NotReady);
        }
        check_range(self.blocks, lba, dst.len())?;
        self.ready = false;
        self.port.read_eight_irq(lba, dst).await?;
        self.ready = true;
        Ok(())
    }

    /// Read an eight-sector cache page and issue one successor from
    /// the completion handler. Only the first successful callback may
    /// publish the victim. Keep polling through logical cancellation.
    ///
    /// # Errors
    /// Both ranges must fit before either is submitted. On any transport
    /// error or abandoned operation, discard the drive and the connection.
    #[cfg(feature = "usb-queue")]
    pub async fn read_queued_irq(
        &mut self,
        lba: u32,
        next: u32,
        page: &mut fm1::usb_host::CachePage,
        deliver: impl FnOnce(&[[u8; BLOCK_SIZE]; 8]),
    ) -> Result<fm1::usb_host::PairResult, Error> {
        if !self.ready {
            return Err(Error::NotReady);
        }
        check_range(self.blocks, lba, 8)?;
        check_range(self.blocks, next, 8)?;
        self.ready = false;
        let report = self.port.read_queued_irq(lba, next, page, deliver).await?;
        self.ready = true;
        Ok(report)
    }

    /// Promote a checked, matching, single-use successor into a victim.
    #[cfg(feature = "usb-queue")]
    pub fn take_queued(&self, lba: u32, dst: &mut [[u8; BLOCK_SIZE]; 8]) -> bool {
        self.ready && check_range(self.blocks, lba, 8).is_ok() && self.port.take_queued(lba, dst)
    }

    /// Bench-only command with a revocable task destination. Withdrawal
    /// cancels publication. The driver must still complete the operation.
    ///
    /// # Errors
    /// Discard the connection on any error or an abandoned operation.
    #[cfg(feature = "usb66-bench")]
    pub async fn probe_finish_eight(
        &mut self,
        lba: u32,
        target: &fm1::usb_host::ProbeTarget<'_>,
    ) -> Result<(), Error> {
        if !self.ready {
            return Err(Error::NotReady);
        }
        check_range(self.blocks, lba, 8)?;
        self.ready = false;
        self.port.probe_finish_eight(lba, target).await?;
        self.ready = true;
        Ok(())
    }

    /// Read consecutive sectors starting at the zero-based logical block `lba`.
    ///
    /// # Errors
    /// Out-of-bounds reads are rejected locally. After an I/O failure or
    /// cancellation, discard the destination, drop the drive and reconnect.
    pub async fn read(&mut self, lba: u32, dst: &mut [[u8; BLOCK_SIZE]]) -> Result<(), Error> {
        if !self.ready {
            return Err(Error::NotReady);
        }
        check_range(self.blocks, lba, dst.len())?;

        // Each chunk fits one READ(10), so the transport snapshot covers
        // exactly the data phase we need to check. A cancelled future leaves
        // ready clear, even if the command had already reached the device.
        self.ready = false;
        let mut start = lba;
        for chunk in dst.chunks_mut(usize::from(u16::MAX)) {
            let data = chunk.as_flattened_mut();
            // Embassy marks the transport dirty on a bad command status
            // wrapper. Its next command first completes BOT reset recovery.
            // Retry once, and only after a clean low-level transfer.
            let mut retried = false;
            loop {
                match self.lun.read_blocks(u64::from(start), data).await {
                    Ok(()) => break,
                    Err(MscError::Protocol | MscError::PhaseError)
                        if !retried && self.port.last_error().is_none() =>
                    {
                        retried = true;
                    }
                    Err(error) => return Err(msc_error(self.port, error)),
                }
            }

            // Embassy checks the residue reported by the device. Independently
            // require every byte on the wire before trusting the caller's data.
            if usize::try_from(self.diagnostics().data_bytes).ok() != Some(data.len()) {
                return Err(Error::Protocol);
            }
            let n = u32::try_from(chunk.len()).map_err(|_| Error::OutOfBounds)?;
            start = start.wrapping_add(n);
        }
        self.ready = true;
        Ok(())
    }
}

#[cfg(feature = "usb-write")]
impl<'a, 'd, 'h> Drive<'a, 'd, 'h> {
    /// Take exclusive write access to this drive. Only use this with media
    /// intended for modification. Writes can change the filesystem metadata.
    #[must_use]
    pub fn into_writable(self) -> WritableDrive<'a, 'd, 'h> {
        WritableDrive(self)
    }
}

/// An explicitly writable LUN. A failed or cancelled transfer leaves the
/// handle unusable. Reconnect and inspect the medium before further writes.
#[cfg(feature = "usb-write")]
#[derive(Debug)]
pub struct WritableDrive<'a, 'd, 'h>(Drive<'a, 'd, 'h>);

#[cfg(feature = "usb-write")]
impl BlockDevice for WritableDrive<'_, '_, '_> {
    type Error = Error;

    async fn read_block(&mut self, lba: u32, dst: &mut [u8; BLOCK_SIZE]) -> Result<(), Error> {
        self.0.read_block(lba, dst).await
    }

    async fn num_blocks(&mut self) -> Result<u32, Error> {
        self.0.num_blocks().await
    }
}

#[cfg(feature = "usb-write")]
impl crate::BlockWrite for WritableDrive<'_, '_, '_> {
    async fn write_block(&mut self, lba: u32, src: &[u8; BLOCK_SIZE]) -> Result<(), Error> {
        self.write(lba, core::slice::from_ref(src)).await
    }
}

#[cfg(feature = "usb-write")]
impl WritableDrive<'_, '_, '_> {
    /// Write a contiguous run with one WRITE(10). The controller still
    /// copies and retires one 64-byte packet at a time.
    ///
    /// # Errors
    /// Reject empty, out-of-range, or longer than 65,535-sector runs
    /// before issuing a command. Discard the mount on transfer failure
    /// or cancellation. The drive may have written some or all sectors.
    pub async fn write(&mut self, lba: u32, src: &[[u8; BLOCK_SIZE]]) -> Result<(), Error> {
        let drive = &mut self.0;
        if !drive.ready {
            return Err(Error::NotReady);
        }
        let blocks = write_count(drive.blocks, lba, src.len())?;
        // Leave the handle poisoned across every suspension point. The
        // drive might have committed a write whose reply never arrived.
        drive.ready = false;
        drive.port.permit_write(lba, blocks);
        drive
            .lun
            .write_blocks(u64::from(lba), src.as_flattened())
            .await
            .map_err(|error| msc_error(drive.port, error))?;
        // Embassy checks CSW status, tag, and residue. Independently reject
        // a short or stalled OUT even if the device claims success.
        if drive.port.diagnostics().data_bytes != u32::from(blocks.get()) * 512 {
            return Err(Error::Protocol);
        }
        drive.ready = true;
        Ok(())
    }

    /// Wait for SYNCHRONIZE CACHE(10) to complete on LUN 0.
    ///
    /// # Errors
    /// Propagates an unsupported command, transfer failure, or disconnect.
    /// Treat a missing acknowledgement as an uncertain write.
    pub async fn flush(&mut self) -> Result<(), Error> {
        let drive = &mut self.0;
        if !drive.ready {
            return Err(Error::NotReady);
        }
        drive.ready = false;
        drive.port.permit_cache_flush();
        drive
            .lun
            .flush()
            .await
            .map_err(|error| msc_error(drive.port, error))?;
        drive.ready = true;
        Ok(())
    }
}

impl BlockDevice for Drive<'_, '_, '_> {
    type Error = Error;

    async fn read_block(&mut self, lba: u32, buffer: &mut [u8; BLOCK_SIZE]) -> Result<(), Error> {
        // The volume keeps its previous sector key until this future
        // succeeds. Stage the data so an invalid status, short read, or
        // cancellation cannot publish a partial sector under that key.
        let mut sector = [0; BLOCK_SIZE];
        self.read(lba, core::slice::from_mut(&mut sector)).await?;
        *buffer = sector;
        Ok(())
    }

    async fn num_blocks(&mut self) -> Result<u32, Error> {
        Ok(self.blocks())
    }
}

#[cfg(feature = "usb-write")]
fn write_count(blocks: u32, lba: u32, len: usize) -> Result<core::num::NonZeroU16, Error> {
    check_range(blocks, lba, len)?;
    let n = u16::try_from(len).map_err(|_| Error::OutOfBounds)?;
    core::num::NonZeroU16::new(n).ok_or(Error::OutOfBounds)
}

fn check_range(blocks: u32, lba: u32, len: usize) -> Result<(), Error> {
    // Validate the entire run before issuing the first command. The
    // exclusive end may equal capacity, including an empty read at EOF.
    let count = u32::try_from(len).map_err(|_| Error::OutOfBounds)?;
    match lba.checked_add(count) {
        Some(end) if end <= blocks => Ok(()),
        _ => Err(Error::OutOfBounds),
    }
}

fn pipe_error(port: &Port<'_>, error: PipeError) -> Error {
    // Preserve the hardware register or packet details hidden by PipeError.
    port.last_error().unwrap_or(match error {
        PipeError::Stall => Error::Stall,
        PipeError::Disconnected => Error::Disconnected,
        PipeError::Canceled => Error::NotReady,
        PipeError::BufferOverflow | PipeError::Babble => Error::Protocol,
        _ => Error::Transfer,
    })
}

fn msc_error(port: &Port<'_>, error: MscError) -> Error {
    match error {
        MscError::Transfer(pipe) => pipe_error(port, pipe),
        MscError::NoInterface | MscError::NoPipe | MscError::NoSuchLun => Error::Unsupported,
        MscError::OutOfRange => Error::OutOfBounds,
        MscError::Scsi(_) => Error::CommandFailed,
        MscError::Protocol | MscError::PhaseError => port.last_error().unwrap_or(Error::Protocol),
        _ => Error::Protocol,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(feature = "usb-write")]
    fn one_write_must_fit_both_the_capacity_and_one_command() {
        assert_eq!(
            write_count(20, 4, 16).map(core::num::NonZeroU16::get),
            Ok(16)
        );
        assert_eq!(write_count(20, 5, 16), Err(Error::OutOfBounds));
        assert_eq!(write_count(20, 0, 0), Err(Error::OutOfBounds));
        assert_eq!(
            write_count(65536, 0, 65535).map(core::num::NonZeroU16::get),
            Ok(65535)
        );
        assert_eq!(write_count(65536, 0, 65536), Err(Error::OutOfBounds));
        assert_eq!(
            write_count(u32::MAX, u32::MAX - 1, 2),
            Err(Error::OutOfBounds)
        );
    }

    #[test]
    fn reject_out_of_range_requests_before_reading_any_chunks() {
        assert_eq!(check_range(8, 0, 8), Ok(()));
        assert_eq!(check_range(8, 8, 0), Ok(()));
        assert_eq!(check_range(8, 9, 0), Err(Error::OutOfBounds));
        assert_eq!(check_range(65_536, 1, 65_536), Err(Error::OutOfBounds));
        assert_eq!(check_range(u32::MAX, u32::MAX, 1), Err(Error::OutOfBounds));
    }

    #[test]
    fn require_a_complete_capacity_reply_and_supported_geometry() {
        let cap = BlockCapacity {
            block_size: 512,
            block_count: u64::from(u32::MAX),
        };
        assert_eq!(capacity(cap, 8), Ok(u32::MAX));
        assert_eq!(capacity(cap, 4), Err(Error::Protocol));
        assert_eq!(capacity(cap, 32), Err(Error::Protocol));
        assert_eq!(
            capacity(
                BlockCapacity {
                    block_count: 1 << 32,
                    ..cap
                },
                32
            ),
            Err(Error::Unsupported)
        );
        assert_eq!(
            capacity(
                BlockCapacity {
                    block_size: 4096,
                    ..cap
                },
                8
            ),
            Err(Error::Unsupported)
        );
    }
}

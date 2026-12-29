//! USB mass storage on the FM-1's USB0 port. The default profile is read-only.
//!
//! A [`StorageHost`] claims the same [`UsbPort`] used for USB MIDI. Attach
//! one full-speed stick through a powered OTG adapter. The FM-1 cannot
//! supply VBUS. Hubs are unsupported. Borrow a fresh [`Port`] from
//! [`StorageHost::embassy_port`] for each connection. The `fm1-fat32` crate
//! uses Embassy to enumerate the device and open logical unit zero.
//!
//! By default these futures poll the controller and wake themselves while
//! waiting. Run them in a low-priority task with TIMER4 running. The optional
//! `usb-host-irq` feature adds a separate unsafe constructor for interrupt-driven
//! multi-packet bulk IN. Neither path uses caller buffers for DMA.

mod controller;
mod embassy;
#[cfg(feature = "usb-host-irq")]
use controller::irq;
#[cfg(feature = "usb-host-irq")]
pub use embassy::InterruptStorageHost;
#[cfg(feature = "usb-host-irq")]
pub use irq::{BulkInStats, on_usb0_interrupt, on_usb0_tick};

pub use embassy::{BulkInProbe, Pipe, Port};
#[cfg(feature = "usb-command-bench")]
pub use irq::BenchTiming;
#[cfg(feature = "usb-host-command")]
pub use irq::CommandSample;
#[cfg(feature = "usb-host-queue")]
pub use irq::{CachePage, PairResult};

use crate::{
    time::{Timers, cycles},
    usb::{self, UsbPort},
};
use controller::Controller;
use core::{future::poll_fn, task::Poll};

// Only these BSP implementations can select a destination. The owner
// invokes this once, synchronously, after validating the complete CSW.
// Neither this object nor the returned borrow is passed to the pump.
#[cfg(feature = "usb-host-command")]
trait ReadDestination<'a> {
    fn for_copy(self) -> Option<&'a mut [[u8; 512]; 8]>;
}

#[cfg(feature = "usb-host-command")]
impl<'a> ReadDestination<'a> for &'a mut [[u8; 512]; 8] {
    fn for_copy(self) -> Option<&'a mut [[u8; 512]; 8]> {
        Some(self)
    }
}

/// One bench read's destination, owned exclusively by the CPU0 task.
/// Withdrawing takes the sole reference back. The task that submitted
/// the read must keep polling it to completion even after withdrawal.
/// Dropping the operation itself still aborts the connection.
#[cfg(feature = "usb-command-bench")]
pub struct ProbeTarget<'a> {
    dst: core::cell::Cell<Option<&'a mut [[u8; 512]; 8]>>,
    claimed: core::cell::Cell<bool>,
}

#[cfg(feature = "usb-command-bench")]
impl core::fmt::Debug for ProbeTarget<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("ProbeTarget")
            .field("claimed", &self.claimed.get())
            .finish_non_exhaustive()
    }
}

#[cfg(feature = "usb-command-bench")]
impl<'a> ProbeTarget<'a> {
    /// Offer a one-shot destination. There is no operation to refill this slot.
    pub fn new(dst: &'a mut [[u8; 512]; 8]) -> Self {
        Self {
            dst: core::cell::Cell::new(Some(dst)),
            claimed: core::cell::Cell::new(false),
        }
    }

    /// Reclaim the destination for immediate reuse. Returns None if
    /// already withdrawn or consumed for publication.
    #[must_use]
    pub fn withdraw(&self) -> Option<&'a mut [[u8; 512]; 8]> {
        self.dst.take()
    }

    fn claim(&self) -> bool {
        if self.claimed.replace(true) {
            return false;
        }
        let Some(dst) = self.dst.take() else {
            return false;
        };
        self.dst.set(Some(dst));
        true
    }
}

#[cfg(feature = "usb-command-bench")]
impl<'a> ReadDestination<'a> for &ProbeTarget<'a> {
    fn for_copy(self) -> Option<&'a mut [[u8; 512]; 8]> {
        self.dst.take()
    }
}

/// Failure during USB enumeration or block access.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// No attached drive, or the device disappeared.
    Disconnected,
    /// The local serial interface engine missed its register deadline.
    RegisterTimeout {
        /// Indexed USB register number.
        register: u8,
        /// True for a write, false for a read.
        write: bool,
    },
    /// The port still indicated attachment after the packet deadline.
    PacketTimeout {
        /// Control or bulk transaction and direction.
        packet: &'static str,
        /// Last observed endpoint control and status byte.
        status: u8,
    },
    /// Reading the USB frame counter timed out during enumeration or a probe.
    FrameTimeout,
    /// The root port never began generating USB frames after reset.
    NoFrames,
    /// A USB endpoint halted.
    Stall,
    /// The controller failed to complete a packet.
    Transfer,
    /// A descriptor, data length, or command status was inconsistent.
    Protocol,
    /// Unsupported USB device, disk geometry, or hub topology.
    Unsupported,
    /// The device did not become ready, or this session is no longer usable.
    NotReady,
    /// The request runs past the reported disk capacity.
    OutOfBounds,
    /// The device rejected the SCSI command.
    CommandFailed,
}

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::Disconnected => "no USB drive",
            Self::RegisterTimeout { register, write } => {
                let operation = if *write { "write" } else { "read" };
                return write!(f, "USB register {operation} timeout at 0x{register:02X}");
            }
            Self::PacketTimeout { packet, status } => {
                return write!(f, "USB {packet} timeout with status 0x{status:02X}");
            }
            Self::FrameTimeout => "USB frame register timeout",
            Self::NoFrames => "USB frame counter stopped",
            Self::Stall => "USB endpoint stalled",
            Self::Transfer => "USB transfer failed",
            Self::Protocol => "invalid USB reply",
            Self::Unsupported => "unsupported USB device or disk",
            Self::NotReady => "USB drive not ready",
            Self::OutOfBounds => "read beyond end of disk",
            Self::CommandFailed => "drive rejected command",
        })
    }
}

impl core::error::Error for Error {}

/// Transport state for one attachment, including the initial SCSI probe.
/// Counters saturate and start over on the next connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Diagnostics {
    /// Packet commands reissued by software, excluding ordinary status polls.
    pub packet_retries: u32,
    /// Bulk-Only Transport reset recovery attempts, including failed resets.
    pub recoveries: u32,
    /// Last command phase, or `IDLE` after success.
    pub phase: &'static str,
    /// Data bytes copied and retired in the latest command attempt.
    /// Excludes command and status wrappers. Always discard a failed
    /// read. Even a full count cannot establish that a write reached
    /// the medium. Check status and flush the device cache.
    pub data_bytes: u32,
    /// Optional observation of a pending bulk IN request beyond 500 ms.
    pub bulk_in_probe: Option<BulkInProbe>,
}

impl Default for Diagnostics {
    fn default() -> Self {
        Self {
            packet_retries: 0,
            recoveries: 0,
            phase: "IDLE",
            data_bytes: 0,
            bulk_in_probe: None,
        }
    }
}

/// Exclusive use of USB0 for storage on CPU0.
#[derive(Debug)]
pub struct StorageHost {
    _detach: usb::Detach,
    port: UsbPort,
}

impl UsbPort {
    /// Reserve USB0 for storage. The first Embassy attachment starts the PHY.
    ///
    /// # Safety
    /// Use only with a qualified board and USB setup. Across all transfers,
    /// resets, disconnections, and replacements, USB0 must confine each RX
    /// write, including any trailer, to the 2 KiB at the programmed address.
    /// EP0 TX reads must stay inside the shared 2 KiB control buffer and
    /// EP1 TX reads inside the 68-byte output buffer. Each TX read must
    /// retire before CPU reuse or a subsequent RX targeting the same bytes,
    /// including the transition from SETUP to control IN on EP0. USB0 must
    /// leave the buffers alone while the CPU prepares a packet, until
    /// publication. Completion followed by SSYNC must hand RX exclusively
    /// to CPU0 until release. An explicit terminal stall or transfer error
    /// must also retire the failed packet's DMA before recovery can reuse
    /// either buffer. Resetting the controller must stop all pending
    /// accesses before reuse. Keep USB0 interrupts masked.
    /// The AC791N does not enforce these conditions for arbitrary peripherals.
    #[must_use]
    pub unsafe fn into_storage_host(self) -> StorageHost {
        StorageHost {
            _detach: usb::Detach,
            port: self,
        }
    }

    /// Experimentally service multi-packet bulk IN from USB0 on CPU0.
    ///
    /// Bind IRQ 9 exclusively to [`on_usb0_interrupt`] and arrange independent
    /// CPU0 calls to [`on_usb0_tick`] at least every 10 ms. Use a CPU0 critical
    /// section and a real task waker suitable for interrupt context.
    /// Keep TIMER4 running. Ordinary OUT and short requests still poll.
    /// With usb-host-command an explicit eight-sector read also services
    /// the command OUT and status IN packets on USB0. The TX cause is
    /// only a hint. As for polling, both TxPktRdy and FIFONotEmpty must
    /// be clear without error before the next transfer may start.
    ///
    /// # Safety
    /// All DMA confinement, exclusive ownership, retirement and reset
    /// requirements of [`Self::into_storage_host`] apply. The sole exception
    /// to masking USB0 is this driver's CPU0 interrupt. No other handler or
    /// core may touch the controller. In particular do not chain the MIDI ISR.
    ///
    /// Qualify a single 2 KiB DMA address shared by EP0 (both directions)
    /// and EP1 RX. Only one packet can be outstanding. An inactive endpoint
    /// must not access the arena. After a successful transaction or terminal
    /// error the previous endpoint must have retired all accesses, including
    /// trailers, before the next endpoint can use those bytes. This includes
    /// switching from EP0 status OUT to bulk IN and back to SETUP. USB0 must
    /// honor the address map installed under reset even across a prior
    /// polling attachment. The IRQ attachment never publishes the polling
    /// host's EP0 buffer, which now holds CPU data between packets.
    ///
    /// In single-packet mode a successful release/reissue must invalidate
    /// the old RxPktRdy, and reset must drain outstanding SIE commands and
    /// invalidate old completions before a new request can appear ready.
    /// Verify these properties on the board and drive before use.
    #[cfg(feature = "usb-host-irq")]
    #[must_use]
    pub unsafe fn into_interrupt_storage_host(self) -> InterruptStorageHost {
        InterruptStorageHost::new(self)
    }
}

impl StorageHost {
    /// Stop the controller and recover the still claimed USB0 port.
    /// Finish any writes and discard the borrowed bus, volume, and file
    /// handles first. Cancellation does not establish that a write landed.
    /// The original DMA and reset requirements still apply.
    ///
    /// A live bus cannot cross the handoff.
    ///
    /// ```compile_fail,E0505
    /// fn change(mut host: fm1::usb_host::StorageHost) {
    ///     let bus = host.embassy_port();
    ///     let port = host.into_port();
    ///     drop(bus);
    /// }
    /// ```
    #[must_use]
    pub fn into_port(self) -> UsbPort {
        self.port
    }
}

async fn yield_once() {
    let mut yielded = false;
    poll_fn(|cx| {
        if yielded {
            Poll::Ready(())
        } else {
            yielded = true;
            cx.waker().wake_by_ref();
            Poll::Pending
        }
    })
    .await
}

async fn delay_ms(ms: u32) {
    let start = cycles();
    let span = ms.saturating_mul(Timers::CRYSTAL_HZ / 1000);
    while cycles().wrapping_sub(start) < span {
        yield_once().await;
    }
}

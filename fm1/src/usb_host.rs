//! USB mass storage on the FM-1's USB0 port. The default profile is read-only.
//!
//! A [`StorageHost`] claims the same [`UsbPort`] used for USB MIDI. Attach
//! one full-speed stick through a powered OTG adapter. The FM-1 cannot
//! supply VBUS. Hubs are unsupported. Borrow a fresh [`Port`] from
//! [`StorageHost::embassy_port`] for each connection. The `fm1-fat32` crate
//! uses Embassy to enumerate the device and open logical unit zero.
//!
//! These futures poll the controller and wake themselves while waiting.
//! Run them in a low-priority task, never from an audio callback. They need
//! TIMER4 running and no USB0 interrupt handler. No caller buffer is used
//! as a DMA target.

mod controller;
mod embassy;

pub use embassy::{BulkInProbe, Pipe, Port};

use crate::{
    time::{Timers, cycles},
    usb::{self, UsbPort},
};
use controller::Controller;
use core::{future::poll_fn, task::Poll};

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

// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! In-process HCI controller for scanning, advertising, and one LE link.
//!
//! Enable `hci` and use [`Controller`] with a `bt-hci` 0.10 host. Both the
//! WL82 (feature `fm1`) and [`SimulatedRadio`] run the same link layer.
//! By default the host owns L2CAP and ATT on an open link. With the
//! `hci-pairing` feature the controller can complete LE Legacy Pairing
//! as a central before making a connection available to the host.
//!
//! With TrouBLE 0.8, configure the random address from [`Controller::address`]
//! and run the host alongside its scanner and central. Use a 40 ms scan
//! interval, a 37.5 ms window, and disabled duplicate filtering. Stop scanning
//! before connecting to one peer by address. As a peripheral, use undirected
//! connectable legacy advertising on all three primary channels. Start a new
//! advertising session after each disconnection. Keep the host runner alive
//! to process cancellation, disconnection, and packet completions.
//!
//! If the WL82 cannot confirm that its link stopped, the pending reader
//! wakes with [`Error::StopFailed`]. Further radio commands, including HCI
//! Reset, report Hardware Failure. Reset the board before using BLE again.

mod advertising;
mod commands;
mod events;
mod reports;
mod simulated;
mod state;
#[cfg(feature = "fm1")]
mod wl82;
#[cfg(feature = "fm1")]
pub use wl82::PreparedController;

#[cfg(all(test, not(target_os = "none")))]
mod tests;

use crate::Scan;
#[cfg(feature = "hci-pairing")]
pub use crate::stack::{SetupError, SetupReport};
use bt_hci::{ControllerToHostPacket, data, param::Error as Status};
use core::cell::Cell;
#[cfg(feature = "fm1")]
use core::cell::RefCell;
use core::fmt;
use core::future::poll_fn;
use events::Buffer;
pub use simulated::SimulatedRadio;
use state::{Action, State};

/// Local interface failures. HCI command errors are returned separately.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    /// Unsupported transport, packet boundary, or broadcast mode.
    Unsupported,
    /// A read is already pending, or configuration requires an idle radio.
    Busy,
    /// The ACL handle is unknown or the link is closing.
    Disconnected,
    /// The ACL payload length or ATT receive MTU is outside the supported range.
    InvalidLength,
    /// All of the advertised ACL buffers are outstanding.
    NoCredits,
    /// The WL82 did not become idle. Reset the board before retrying.
    StopFailed,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Unsupported => "unsupported HCI data transport",
            Self::Busy => "HCI controller busy",
            Self::Disconnected => "no active link for this handle",
            Self::InvalidLength => "invalid packet length",
            Self::NoCredits => "no ACL credits available",
            Self::StopFailed => "WL82 failed to stop, reset the board",
        })
    }
}

impl core::error::Error for Error {}

impl embedded_io::Error for Error {
    fn kind(&self) -> embedded_io::ErrorKind {
        match self {
            Self::Unsupported => embedded_io::ErrorKind::Unsupported,
            Self::InvalidLength => embedded_io::ErrorKind::InvalidInput,
            Self::Disconnected => embedded_io::ErrorKind::NotConnected,
            Self::Busy | Self::NoCredits | Self::StopFailed => embedded_io::ErrorKind::Other,
        }
    }
}

enum Radio<'a> {
    Simulated(&'a SimulatedRadio),
    #[cfg(feature = "fm1")]
    Wl82(RefCell<fm1::bluetooth::Foreground<State>>),
}

impl Radio<'_> {
    // Do not invoke executor callbacks or await with a radio borrow.
    fn poll<T>(&self, f: impl FnOnce(&mut State) -> T) -> T {
        match self {
            Self::Simulated(radio) => f(&mut radio.state.borrow_mut()),
            #[cfg(feature = "fm1")]
            Self::Wl82(port) => port.borrow_mut().poll(f),
        }
    }

    // A synchronous cancellation can complete without any more interrupts.
    // Wake its reader after releasing the foreground and radio borrows.
    fn run(&self, action: Action) -> Result<(), Status> {
        let result = match self {
            Self::Simulated(radio) => radio.run(action),
            #[cfg(feature = "fm1")]
            Self::Wl82(port) => port
                .borrow_mut()
                .with(|state, radio| state.run(&mut crate::bsp::controller_io(radio), action)),
        };
        // The BSP reports a failed stop to the handler after the command
        // closure returns. Check it before reporting successful completion.
        let (result, wake) =
            self.poll(|state| (state.check_radio().and(result), state.take_waker()));
        if let Some(waker) = wake {
            waker.wake();
        }
        result
    }
}

/// A single-link [`bt_hci::controller::Controller`] with one async reader.
///
/// The controller owns the radio until dropped. The physical radio
/// remains reserved until reset. Its executor must accept IRQ wakeups on
/// CPU0. No task is polled by the controller or the interrupt handler.
pub struct Controller<'a> {
    #[cfg(feature = "hci-pairing")]
    report: Option<&'a Cell<Option<SetupReport>>>,
    radio: Radio<'a>,
    address: [u8; 6],
    random: Cell<Option<[u8; 6]>>,
    params: Cell<Option<commands::Parameters>>,
    reading: Cell<bool>,
}

impl fmt::Debug for Controller<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Controller").finish_non_exhaustive()
    }
}

impl<'a> Controller<'a> {
    /// Record setup failures in the foreground. Successful setup clears
    /// the previous report and publishes the ACL trace on disconnection.
    #[cfg(feature = "hci-pairing")]
    #[must_use]
    pub fn with_setup_report(mut self, report: &'a Cell<Option<SetupReport>>) -> Self {
        self.report = Some(report);
        self
    }

    /// Require encryption before reporting a successful LE connection.
    ///
    /// Use with a host that leaves pairing to this adapter. The adapter
    /// handles SMP until the link is encrypted, then hands ACL to the host.
    /// It uses LE Legacy Just Works with a 16-byte key. This does not
    /// authenticate the peer. Failure terminates the link without exposing
    /// plaintext data. HCI Reset forgets the RAM bond and retains the policy.
    /// This policy disables advertising because pairing is central-only.
    ///
    /// # Errors
    /// Returns [`Error::Busy`] if the controller is already scanning,
    /// advertising, connecting, connected, or waiting for the host to drain events.
    /// Returns [`Error::StopFailed`] if the radio requires a board reset.
    #[cfg(feature = "hci-pairing")]
    pub fn require_encryption(self) -> Result<Self, Error> {
        self.radio.poll(|state| state.require_encryption(None))?;
        Ok(self)
    }

    /// Require encryption and answer early MTU requests on behalf of the host.
    ///
    /// Some peripherals initiate an ATT exchange before pairing. This variant
    /// of [`Self::require_encryption`] lets the controller reply with the host's
    /// receive limit even on the unencrypted link. No attribute access is
    /// allowed. The host must use the same limit in its own encrypted exchange.
    ///
    /// # Errors
    /// Returns [`Error::InvalidLength`] for an MTU below 23 and [`Error::Busy`]
    /// unless the controller is idle. Returns [`Error::StopFailed`] if the
    /// radio requires a board reset.
    #[cfg(feature = "hci-pairing")]
    pub fn require_encryption_with_att_mtu(self, rx_mtu: u16) -> Result<Self, Error> {
        if rx_mtu < 23 {
            return Err(Error::InvalidLength);
        }
        self.radio
            .poll(|state| state.require_encryption(Some(rx_mtu)))?;
        Ok(self)
    }

    /// Claim a simulated radio until this controller is dropped.
    /// Returns `None` if it already has a host.
    #[must_use]
    pub fn simulated(radio: &'a SimulatedRadio) -> Option<Self> {
        if !radio.claim() {
            return None;
        }
        // A reproducible random static address for off-board tests only.
        Some(Self::new(Radio::Simulated(radio), [1, 2, 3, 4, 5, 0xc6]))
    }

    fn new(radio: Radio<'a>, address: [u8; 6]) -> Self {
        Self {
            #[cfg(feature = "hci-pairing")]
            report: None,
            radio,
            address,
            random: Cell::new(None),
            params: Cell::new(None),
            reading: Cell::new(false),
        }
    }

    /// Suggested random static address, least significant byte first.
    /// Set it via LE Set Random Address before initiating or active scanning. On hardware
    /// the BSP generates a fresh address at radio startup.
    #[must_use]
    pub fn address(&self) -> [u8; 6] {
        self.address
    }
}

impl Drop for Controller<'_> {
    fn drop(&mut self) {
        // A hardware Foreground stops its radio in its own destructor.
        match &self.radio {
            Radio::Simulated(radio) => radio.release(),
            #[cfg(feature = "fm1")]
            Radio::Wl82(_) => {}
        }
    }
}

impl embedded_io::ErrorType for Controller<'_> {
    type Error = Error;
}

struct Reader<'a, 'r>(&'a Controller<'r>);

impl Drop for Reader<'_, '_> {
    fn drop(&mut self) {
        // Cancellation must release the old task even if the radio never
        // produces another report. Drop the waker outside the radio borrow.
        let old = self.0.radio.poll(|rx| rx.reader.take());
        self.0.reading.set(false);
        drop(old);
    }
}

impl bt_hci::controller::Controller for Controller<'_> {
    type Buffer<'a> = Buffer;

    fn alloc_buf(&self) -> Result<Self::Buffer<'_>, Error> {
        Ok([0; events::MAX_PACKET])
    }

    async fn read<'a>(
        &self,
        buf: &'a mut Self::Buffer<'_>,
    ) -> Result<ControllerToHostPacket<'a>, Error> {
        if self.reading.replace(true) {
            return Err(Error::Busy);
        }
        let _reader = Reader(self);
        let packet = poll_fn(|cx| {
            // Check the queue and install the waker with the radio masked
            // in one operation. Waker clone and drop can call user code.
            let mut waker = Some(cx.waker().clone());
            self.radio.poll(|rx| rx.poll_packet(buf, &mut waker))
        })
        .await?;
        #[cfg(feature = "hci-pairing")]
        if let Some(report) = self.report {
            match &packet {
                events::Packet::Complete(_, status, _) => {
                    report.set((*status != 0).then(|| SetupReport {
                        status: *status,
                        ..self.radio.poll(State::report)
                    }))
                }
                events::Packet::Disconnected(..) => {
                    report.set(Some(self.radio.poll(State::report)))
                }
                _ => {}
            }
        }
        Ok(packet.borrow(buf))
    }

    async fn write_acl_data(&self, packet: &data::AclPacket<'_>) -> Result<(), Error> {
        self.radio.poll(|state| state.write(packet))
    }

    async fn write_sync_data(&self, _: &data::SyncPacket<'_>) -> Result<(), Error> {
        Err(Error::Unsupported)
    }

    async fn write_iso_data(&self, _: &data::IsoPacket<'_>) -> Result<(), Error> {
        Err(Error::Unsupported)
    }
}

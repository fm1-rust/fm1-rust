// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! In-process HCI controller for legacy LE scanning.
//!
//! Enable `hci` and use [`Controller`] with a `bt-hci` 0.10 host. The radio
//! can be a physical WL82 (feature `fm1`) or a [`SimulatedRadio`]. Both
//! use the link layer's bounded report queue. This is an observer only.
//! Connections, ACL traffic, advertising, and extended scans are unsupported.
//! The existing MIDI central remains independent of HCI.
//!
//! With TrouBLE 0.8, pass the controller to `trouble_host::new`, configure
//! the random address returned by [`Controller::address`], and run the host
//! alongside its scanner. Use a 40 ms interval, a 37.5 ms window, an empty
//! filter accept list, and disabled duplicate filtering. Keep the runner
//! alive after dropping a scan session so it can disable scanning.

mod commands;
mod reports;
#[cfg(feature = "fm1")]
mod wl82;

#[cfg(all(test, not(target_os = "none")))]
mod tests;

use bt_hci::{ControllerToHostPacket, data};
use core::cell::{Cell, RefCell};
use core::fmt;
use core::future::poll_fn;
use reports::Reports;

/// Local interface failures. HCI command errors are returned separately.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    /// This controller cannot transport connection data.
    Unsupported,
    /// Another task already has an outstanding HCI read.
    Busy,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Unsupported => "unsupported HCI data transport",
            Self::Busy => "HCI read already pending",
        })
    }
}

impl core::error::Error for Error {}

impl embedded_io::Error for Error {
    fn kind(&self) -> embedded_io::ErrorKind {
        match self {
            Self::Unsupported => embedded_io::ErrorKind::Unsupported,
            Self::Busy => embedded_io::ErrorKind::Other,
        }
    }
}

/// A source of legacy advertising PDUs for testing a host off the board.
/// Inject reports through this handle while the host owns the controller.
pub struct SimulatedRadio {
    reports: RefCell<Reports>,
    taken: Cell<bool>,
}

impl fmt::Debug for SimulatedRadio {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SimulatedRadio").finish_non_exhaustive()
    }
}

impl Default for SimulatedRadio {
    fn default() -> Self {
        Self::new()
    }
}

impl SimulatedRadio {
    /// Create an idle, unclaimed radio.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            reports: RefCell::new(Reports::new()),
            taken: Cell::new(false),
        }
    }

    /// Whether the host has enabled scanning.
    #[must_use]
    pub fn scanning(&self) -> bool {
        self.reports.borrow().scanning()
    }

    /// Deliver one radio interrupt. Include the two-byte link header,
    /// the advertiser address in wire order, and the advertising data.
    /// The signal strength is an uncalibrated WL82 reading.
    pub fn advertisement(&self, pdu: &[u8], rssi: u16) {
        let wake = {
            let mut reports = self.reports.borrow_mut();
            reports.advertisement(pdu, rssi);
            reports.take_waker()
        };
        if let Some(waker) = wake {
            waker.wake();
        }
    }
}

enum Radio<'a> {
    Simulated(&'a SimulatedRadio),
    #[cfg(feature = "fm1")]
    Wl82(RefCell<fm1::bluetooth::Foreground<Reports>>),
}

impl Radio<'_> {
    // Do not invoke executor callbacks or await with a radio borrow.
    fn poll<T>(&self, f: impl FnOnce(&mut Reports) -> T) -> T {
        match self {
            Self::Simulated(radio) => f(&mut radio.reports.borrow_mut()),
            #[cfg(feature = "fm1")]
            Self::Wl82(port) => port.borrow_mut().poll(f),
        }
    }

    fn scan(&self, config: Option<Scan>) {
        match self {
            Self::Simulated(radio) => radio.reports.borrow_mut().configure(config),
            #[cfg(feature = "fm1")]
            Self::Wl82(port) => port.borrow_mut().with(|reports, radio| {
                reports.scan_radio(radio, config);
            }),
        }
    }
}

/// Scan timing in units of 625 us. Only active scans send our address.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Scan {
    interval: u16,
    window: u16,
    active: bool,
    address: [u8; 6],
}

/// A scan-only [`bt_hci::controller::Controller`] with one async reader.
///
/// The controller owns the scanner until dropped. The physical radio
/// remains reserved until reset. Its executor must accept IRQ wakeups on
/// CPU0. No task is polled by the controller or the interrupt handler.
pub struct Controller<'a> {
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
    /// Claim a simulated radio until this controller is dropped.
    /// Returns `None` if it already has a host.
    #[must_use]
    pub fn simulated(radio: &'a SimulatedRadio) -> Option<Self> {
        if radio.taken.replace(true) {
            return None;
        }
        // A reproducible random static address for off-board tests only.
        Some(Self::new(Radio::Simulated(radio), [1, 2, 3, 4, 5, 0xc6]))
    }

    fn new(radio: Radio<'a>, address: [u8; 6]) -> Self {
        Self {
            radio,
            address,
            random: Cell::new(None),
            params: Cell::new(None),
            reading: Cell::new(false),
        }
    }

    /// Suggested random static address, least significant byte first.
    /// Set it via LE Set Random Address before active scanning. On hardware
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
            Radio::Simulated(radio) => {
                let old = radio.reports.replace(Reports::new());
                radio.taken.set(false);
                drop(old);
            }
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
    type Buffer<'a> = [u8; reports::MAX_EVENT];

    fn alloc_buf(&self) -> Result<Self::Buffer<'_>, Error> {
        Ok([0; reports::MAX_EVENT])
    }

    async fn read<'a>(
        &self,
        buf: &'a mut Self::Buffer<'_>,
    ) -> Result<ControllerToHostPacket<'a>, Error> {
        if self.reading.replace(true) {
            return Err(Error::Busy);
        }
        let _reader = Reader(self);
        let report = poll_fn(|cx| {
            // Check the queue and install the waker with the radio masked
            // in one operation. Waker clone and drop can call user code.
            let mut waker = Some(cx.waker().clone());
            self.radio.poll(|rx| rx.poll_report(&mut waker))
        })
        .await;
        Ok(ControllerToHostPacket::Event(report.event(buf)))
    }

    async fn write_acl_data(&self, _: &data::AclPacket<'_>) -> Result<(), Error> {
        Err(Error::Unsupported)
    }

    async fn write_sync_data(&self, _: &data::SyncPacket<'_>) -> Result<(), Error> {
        Err(Error::Unsupported)
    }

    async fn write_iso_data(&self, _: &data::IsoPacket<'_>) -> Result<(), Error> {
        Err(Error::Unsupported)
    }
}

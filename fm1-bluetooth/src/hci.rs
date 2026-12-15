// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! In-process HCI controller for legacy scanning and one LE central link.
//!
//! Enable `hci` and use [`Controller`] with a `bt-hci` 0.10 host. Both the
//! WL82 (feature `fm1`) and [`SimulatedRadio`] run the same link layer.
//! The host owns L2CAP and ATT. This transport supports unencrypted links.
//! Use the built-in MIDI central for pairing and encrypted MIDI.
//!
//! With TrouBLE 0.8, configure the random address from [`Controller::address`]
//! and run the host alongside its scanner and central. Use a 40 ms scan
//! interval, a 37.5 ms window, and disabled duplicate filtering. Stop scanning
//! before connecting to one peer by address. Keep the host runner alive to
//! process cancellation, disconnection, and packet completions.

mod commands;
mod events;
mod reports;
mod simulated;
mod state;
#[cfg(feature = "fm1")]
mod wl82;

#[cfg(all(test, not(target_os = "none")))]
mod tests;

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
    /// Another task already has an outstanding HCI read.
    Busy,
    /// The ACL handle is unknown or the link is closing.
    Disconnected,
    /// The ACL payload length is outside the controller's limits.
    InvalidLength,
    /// All of the advertised ACL buffers are outstanding.
    NoCredits,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Unsupported => "unsupported HCI data transport",
            Self::Busy => "HCI read already pending",
            Self::Disconnected => "no active link for this handle",
            Self::InvalidLength => "invalid ACL payload length",
            Self::NoCredits => "no ACL credits available",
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
            Self::Busy | Self::NoCredits => embedded_io::ErrorKind::Other,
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
        match self {
            Self::Simulated(radio) => radio.run(action),
            #[cfg(feature = "fm1")]
            Self::Wl82(port) => {
                let (result, wake) = port.borrow_mut().with(|state, radio| {
                    let result = state.run(&mut crate::bsp::controller_io(radio), action);
                    (result, state.take_waker())
                });
                if let Some(waker) = wake {
                    waker.wake();
                }
                result
            }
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

/// A single-link [`bt_hci::controller::Controller`] with one async reader.
///
/// The controller owns the radio until dropped. The physical radio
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
        if !radio.claim() {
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
        .await;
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

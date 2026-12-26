//! BLE MIDI endpoints for the FM-1 board's WL82 radio.

use crate::{Encryption, EventPacket, Pairing, Received, Role};
use fm1::bluetooth::BluetoothPort;
pub use fm1::bluetooth::StartError;

mod central;
mod device;
mod queues;

pub use central::{Failure, MidiCentral, Report};
#[cfg(feature = "hci")]
pub(crate) use device::controller_io;
use queues::Queues;

/// State of the single radio link.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Link {
    /// Advertising the BLE MIDI service.
    Advertising,
    /// Looking for peripherals. Read reports with [`MidiCentral::try_scan`].
    Scanning,
    /// Waiting for an advertisement from the selected peer.
    Connecting,
    /// Connected, awaiting service discovery or notification subscription.
    Connected,
    /// MIDI notifications are enabled. Both directions are ready.
    Ready,
    /// The radio failed to stop. The endpoint is unavailable until board reset.
    StopFailed,
}

/// A packet could not be queued. The caller retains the original event.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SendError {
    /// The link is not ready to send MIDI.
    NotReady,
    /// Retry after the radio drains queued events.
    Full,
    /// Invalid cable, Code Index Number, MIDI data, or SysEx continuation.
    InvalidPacket,
}

/// A break in the receive stream. Release held notes and discard partial SysEx.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReceiveError {
    /// The previous link closed, possibly before the application noticed.
    Disconnected,
    /// The receive queue filled. The backlog was discarded.
    Overrun,
}

/// Exclusive CPU0 BLE MIDI endpoint. Dropping it requests a radio stop
/// and disconnects locally. The radio stays reserved until the next reset.
///
/// Both queues live in static SRAM. No application code runs from a radio
/// interrupt. A central may write MIDI before subscribing to notifications.
#[derive(Debug)]
pub struct BleMidi {
    address: [u8; 6],
    foreground: device::Foreground,
}

/// Start BLE MIDI with the [`BluetoothPort`] from `board.radio.bluetooth()`.
/// Either role consumes the port. A failed start or a dropped endpoint
/// leaves the radio reserved until reset.
///
/// Start from CPU0 before the audio worker. The radio owns CPU0 interrupts
/// 29 and 45 at priority 2.
pub trait BluetoothExt {
    /// Calibrate the radio and advertise as `FM-1 XXXX` with a new random
    /// static address. No flash settings are read or written. Call once in
    /// CPU0 startup, before starting CPU1 or any time-critical streaming.
    ///
    /// # Errors
    /// Returns a [`StartError`] on a host, if CPU1 is active, if a radio
    /// interrupt is in use, or if radio initialization fails.
    fn start_midi(self, pairing: Pairing) -> Result<BleMidi, StartError>;

    /// Calibrate the radio and actively scan for MIDI peripherals on CPU0.
    /// Call once at startup before launching CPU1, as for [`Self::start_midi`].
    ///
    /// # Errors
    /// Returns a [`StartError`] if the radio cannot start.
    fn start_midi_central(self, pairing: Pairing) -> Result<MidiCentral, StartError>;
}

impl BluetoothExt for BluetoothPort {
    fn start_midi(self, pairing: Pairing) -> Result<BleMidi, StartError> {
        BleMidi::start(self, Role::Peripheral, pairing)
    }

    fn start_midi_central(self, pairing: Pairing) -> Result<MidiCentral, StartError> {
        let endpoint = BleMidi::start(self, Role::Central, pairing)?;
        Ok(MidiCentral { endpoint })
    }
}

impl BleMidi {
    /// Hardware CCM operations and first engine fault, if an engine is installed.
    #[cfg(feature = "hardware-aes")]
    pub fn aes_status(&mut self) -> Option<(u32, Option<fm1::bluetooth::aes::Error>)> {
        self.foreground.aes_status()
    }

    fn start(port: BluetoothPort, role: Role, pairing: Pairing) -> Result<Self, StartError> {
        let mut address = [0; 6];
        let foreground = device::start(port, &mut address, role, pairing)?;
        Ok(Self {
            address,
            foreground,
        })
    }

    /// Random static device address, least significant octet first. The
    /// advertised suffix is `u16::from_le_bytes([address[0], address[1]])`
    /// formatted as four uppercase hex digits.
    #[must_use]
    pub fn address(&self) -> [u8; 6] {
        self.address
    }

    /// Snapshot of the link. [`Self::try_send`] rechecks it at enqueue time.
    #[must_use]
    pub fn link(&self) -> Link {
        self.foreground.link()
    }

    /// Whether link-layer encryption is active. Just Works can encrypt a
    /// link without authenticating the identity of the other device.
    #[must_use]
    pub fn encrypted(&self) -> bool {
        self.encryption().active
    }

    /// Read both indicators without initiating pairing or feature exchange.
    #[must_use]
    pub fn encryption(&self) -> Encryption {
        self.foreground.encryption()
    }

    /// Queue a cable-zero event with the sender's wrapping millisecond
    /// clock. Only the low 13 bits go on air. Success means queued locally.
    ///
    /// # Errors
    /// Returns [`SendError`] for invalid input, a full queue, or no subscriber.
    pub fn try_send(&mut self, packet: EventPacket, timestamp_ms: u32) -> Result<(), SendError> {
        self.foreground
            .with_queues(|q| q.send(packet, timestamp_ms))
    }

    /// Receive one event without blocking, or `Ok(None)` if the queue is empty.
    ///
    /// # Errors
    /// Reports [`ReceiveError`] once before handing out events after a gap.
    pub fn try_receive(&mut self) -> Result<Option<Received>, ReceiveError> {
        self.foreground.with_queues(Queues::receive)
    }
}

#[cfg(all(test, not(target_os = "none")))]
#[test]
fn central_api_links_on_a_host_without_interrupt_stubs() {
    // Compile a real caller, including the generic foreground operations.
    // Even though Board::take returns None on a host, the linker must be
    // able to resolve the caller without the pi32v2 runtime archive.
    let link = fm1::Board::take().map(|board| {
        let mut central = board
            .radio
            .bluetooth()
            .start_midi_central(Pairing::OnRequest)?;
        if let Some(report) = central.try_scan() {
            let _ = central.connect(report.peer);
        }
        Ok::<_, StartError>(central.midi().encryption())
    });
    assert!(link.is_none());
}

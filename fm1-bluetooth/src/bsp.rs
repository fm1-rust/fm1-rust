//! BLE MIDI endpoints for the FM-1 board's WL82 radio.

use crate::PairingStage;
use fm1::bluetooth::BluetoothPort;
pub use fm1::bluetooth::StartError;

mod central;
mod device;
mod queues;

pub use central::{Failure, MidiCentral, Peer, Report};
use queues::Queues;

/// A four-byte USB-MIDI event packet. The radio uses cable zero.
pub type EventPacket = [u8; 4];

/// LE Legacy Pairing policy for the lifetime of the radio.
///
/// A central keeps one bond in RAM. All policies allow open links. A device
/// name does not authenticate the peer. Treat incoming data as untrusted
/// and keep it separate from firmware update handlers.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Pairing {
    /// Use open links only.
    #[default]
    Disabled,
    /// Allow pairing when requested by the peer or required for discovery.
    OnRequest,
    /// As a central, request encryption before discovery when both devices
    /// support it. As a peripheral, behave like [`Self::OnRequest`].
    Proactive,
}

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
}

/// An incoming MIDI message with the sender's 13-bit millisecond timestamps.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Received {
    /// A USB-MIDI event packet on cable zero.
    pub packet: EventPacket,
    /// Sender time of this event, modulo 8192 ms.
    pub timestamp_ms: u16,
    /// Sender time of the final event in this BLE packet, modulo 8192 ms.
    pub last_timestamp_ms: u16,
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

/// Link-layer encryption state at one instant on the current connection.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Encryption {
    /// Whether this link is currently encrypted.
    pub active: bool,
    /// Mutual LE Encryption support, if the local radio advertises it
    /// and the peer supplied a valid feature octet.
    pub supported: Option<bool>,
    /// Current pairing or key reuse operation, if any.
    pub stage: Option<PairingStage>,
}

/// Exclusive CPU0 BLE MIDI endpoint. Dropping it stops the radio and
/// disconnects locally. The radio stays reserved until the next reset.
///
/// Both queues live in static SRAM. No application code runs from a radio
/// interrupt. A central may write MIDI before subscribing to notifications.
#[derive(Debug)]
pub struct BleMidi {
    address: [u8; 6],
    foreground: device::Foreground,
}

/// Start BLE MIDI using the [`BluetoothPort`] supplied by the FM-1 board.
/// Either role consumes the port returned by [`fm1::Board::take_bluetooth`].
///
/// Link XIP firmware with `-Tfm1.ld -Tfm1-xip-ram.x`. Start from CPU0 before
/// the audio worker. The radio owns CPU0 interrupts 29 and 45 at priority 2.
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
        BleMidi::start(self, Link::Advertising, pairing)
    }

    fn start_midi_central(self, pairing: Pairing) -> Result<MidiCentral, StartError> {
        let endpoint = BleMidi::start(self, Link::Scanning, pairing)?;
        Ok(MidiCentral { endpoint, pairing })
    }
}

impl BleMidi {
    fn start(port: BluetoothPort, idle: Link, pairing: Pairing) -> Result<Self, StartError> {
        let mut address = [0; 6];
        let foreground = device::start(
            port,
            &mut address,
            idle == Link::Scanning,
            pairing != Pairing::Disabled,
        )?;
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
        let (active, supported, stage) = self.foreground.encryption();
        Encryption {
            active,
            supported,
            stage,
        }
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
    let port = fm1::Board::take().and_then(|board| board.take_bluetooth());
    let link = port.map(|port| {
        let mut central = port.start_midi_central(Pairing::OnRequest)?;
        if let Some(report) = central.try_scan() {
            let _ = central.connect(report.peer);
        }
        Ok::<_, StartError>(central.midi().encryption())
    });
    assert!(link.is_none());
}

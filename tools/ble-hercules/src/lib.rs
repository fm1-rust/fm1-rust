//! Experimental Bluetooth LE MIDI on the FM-1's WL82 radio.
//!
//! Link XIP firmware with `-Tfm1.ld -Tfm1-xip-ram.x`. Start from CPU0 before
//! the audio worker. The radio owns CPU0 interrupts 29 and 45 at priority 2.
//! Both queues live in static SRAM. No application code runs from a radio
//! interrupt. A central may write MIDI before subscribing to notifications.
//!
//! Links are open by default. `pairing` adds LE Legacy Pairing on
//! peer request, with one volatile bond. `proactive-pairing` asks for
//! encryption before discovery when the peer reports support. Both
//! options allow open links. A device name does not authenticate the
//! peer. Treat incoming data as untrusted and keep it separate from
//! firmware update handlers.

#![no_std]

// Compile the same private stack as the library while the BSP API is in
// development. Only this stand-alone monitor supplies the device hooks.
#[allow(unused_attributes)]
#[path = "../../../fm1-bluetooth/src/lib.rs"]
mod bluetooth;
use bluetooth::platform;
#[cfg(any(fm1, test))]
use bluetooth::stack;
pub use bluetooth::stack::PairingStage;
#[cfg(fm1)]
use stack::adapter as raw;
#[cfg(fm1)]
mod device;

#[cfg(test)]
extern crate alloc;
#[cfg(test)]
extern crate std;

/// A four-byte USB-MIDI event packet. The radio uses cable zero.
pub type EventPacket = [u8; 4];

// Confine the endpoint and its interrupt mask to the CPU that started it.
#[derive(Debug)]
struct Token(core::marker::PhantomData<*mut ()>);

mod central;
mod queues;
pub use central::{Failure, MidiCentral, Peer, Report};
use queues::Queues;

/// The board's idle radio. Consume it to start Bluetooth once per boot.
#[derive(Debug)]
pub struct BluetoothPort(Token);

/// State of the single radio link.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Link {
    /// Looking for peripherals. Read reports with [`MidiCentral::try_scan`].
    Scanning,
    /// Waiting for an advertisement from the selected peer.
    Connecting,
    /// Advertising the BLE MIDI service.
    Advertising,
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

/// Reason the radio could not start.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum StartError {
    /// CPU1 is already running.
    Cpu1Active,
    /// An interrupt runtime already enabled one of the two radio vectors.
    InterruptInUse,
    /// Radio initialization or calibration failed. Reset before retrying.
    Calibration,
    /// The random source returned only reserved addresses. Reset before retrying.
    Address,
    /// There is no FM-1 radio on the host.
    Unavailable,
}

/// A packet could not be queued. The caller retains the original event.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SendError {
    /// No central is subscribed to MIDI notifications.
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
    /// Mutual LE Encryption support, if the local build advertises it
    /// and the peer supplied a valid feature octet.
    pub supported: Option<bool>,
    /// Current pairing or key reuse operation, if any.
    pub stage: Option<PairingStage>,
}

/// Exclusive CPU0 BLE MIDI endpoint. Dropping it stops the radio and
/// disconnects locally. The radio stays reserved until the next reset.
#[derive(Debug)]
pub struct BleMidi {
    _core: Token,
    address: [u8; 6],
}

impl BluetoothPort {
    /// Claim the radio during board initialization.
    ///
    /// # Safety
    /// The BSP must call this only once per reset on CPU0. It must provide
    /// the FM-1 runtime, TIMER4 at 24 MHz, and low SRAM for DMA. Reserve the
    /// radio and vectors 29 and 45 exclusively until reset. Do not run a
    /// second core or perform flash writes during calibration.
    #[must_use]
    pub unsafe fn from_reset() -> Self {
        Self(Token(core::marker::PhantomData))
    }

    /// Calibrate the radio and advertise as `FM-1 XXXX` with a new random
    /// static address. No flash settings are read or written. Call once in
    /// CPU0 startup, before starting CPU1 or any time-critical streaming.
    ///
    /// # Errors
    /// Returns a [`StartError`] on a host, a busy CPU1 or
    /// interrupt, or failed radio initialization. No advertising on failure.
    pub fn start_midi(self) -> Result<BleMidi, StartError> {
        self.start(Link::Advertising)
    }

    /// Calibrate the radio and actively scan for MIDI peripherals on CPU0.
    /// Call once at startup before launching CPU1, as for [`Self::start_midi`].
    ///
    /// # Errors
    /// Returns a [`StartError`] if the radio cannot start.
    pub fn start_midi_central(self) -> Result<MidiCentral, StartError> {
        self.start(Link::Scanning).map(MidiCentral)
    }

    fn start(self, idle: Link) -> Result<BleMidi, StartError> {
        let mut address = [0; 6];
        start(&mut address, idle)?;
        Ok(BleMidi {
            _core: self.0,
            address,
        })
    }
}

#[cfg(fm1)]
fn start(address: &mut [u8; 6], idle: Link) -> Result<(), StartError> {
    use raw::fm1_ble_start;
    queues::with(|q| {
        q.idle = idle;
        q.link = idle;
    });
    // SAFETY: the board is on CPU0, the claim is exclusive, and the native
    // startup writes six bytes synchronously. DMA uses only its own statics.
    match unsafe { fm1_ble_start(address, idle == Link::Scanning) } {
        0 => Ok(()),
        1 => Err(StartError::Cpu1Active),
        2 => Err(StartError::InterruptInUse),
        4 => Err(StartError::Address),
        _ => Err(StartError::Calibration),
    }
}

#[cfg(not(fm1))]
fn start(_: &mut [u8; 6], _: Link) -> Result<(), StartError> {
    Err(StartError::Unavailable)
}

impl BleMidi {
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
        queues::with(|q| q.link)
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
        #[cfg(all(fm1, feature = "pairing"))]
        {
            // SAFETY: a snapshot on CPU0 with both radio vectors masked.
            let (active, supported, stage) = unsafe { raw::fm1_ble_encryption() };
            Encryption {
                active,
                supported,
                stage,
            }
        }
        #[cfg(not(all(fm1, feature = "pairing")))]
        Encryption::default()
    }

    /// Queue a cable-zero event with the sender's wrapping millisecond
    /// clock. Only the low 13 bits go on air. Success means queued locally.
    ///
    /// # Errors
    /// Returns [`SendError`] for invalid input, a full queue, or no subscriber.
    pub fn try_send(&mut self, packet: EventPacket, timestamp_ms: u32) -> Result<(), SendError> {
        queues::with(|q| q.send(packet, timestamp_ms))
    }

    /// Receive one event without blocking, or `Ok(None)` if the queue is empty.
    ///
    /// # Errors
    /// Reports [`ReceiveError`] once before handing out events after a gap.
    pub fn try_receive(&mut self) -> Result<Option<Received>, ReceiveError> {
        queues::with(Queues::receive)
    }
}

impl Drop for BleMidi {
    fn drop(&mut self) {
        #[cfg(fm1)]
        {
            // SAFETY: only a successful startup creates this CPU0 handle.
            // No application-owned memory is reachable from either vector.
            unsafe { raw::fm1_ble_stop() };
        }
    }
}

#[cfg(all(test, not(fm1)))]
#[test]
fn host_has_no_radio() {
    assert_eq!(
        BluetoothPort(Token(core::marker::PhantomData))
            .start_midi_central()
            .expect_err("no radio"),
        StartError::Unavailable
    );
    let port = BluetoothPort(Token(core::marker::PhantomData));
    assert_eq!(
        port.start_midi().expect_err("no radio"),
        StartError::Unavailable
    );
}

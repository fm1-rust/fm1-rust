// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Radio scheduling and application callbacks for the BLE stack.

use crate::{EventPacket, Received};

/// The built-in MIDI host resumes this role after a disconnect.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Role {
    /// Scan for a peripheral and initiate connections.
    Central,
    /// Advertise the BLE MIDI service and accept connections.
    Peripheral,
}

/// Address from a scan report. A private address can change between scans.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Peer {
    /// Device address, least significant octet first.
    pub address: [u8; 6],
    /// True for a random address, false for a public one.
    pub random: bool,
}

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

/// State reported by the built-in MIDI host to its radio and queues.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LinkEvent {
    /// No link or pending attempt. Resume the selected role unless stopped.
    Idle,
    /// Waiting for the selected peripheral to advertise.
    Connecting,
    /// A link is up, but MIDI notifications are disabled.
    Connected,
    /// MIDI notifications are enabled.
    Ready,
}

/// Legacy scan timing and the local address used for scan requests.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Scan {
    /// Time between scan windows in units of 625 us.
    pub interval: u16,
    /// Time spent listening per interval in units of 625 us.
    pub window: u16,
    /// Send scan requests to retrieve scan responses.
    pub active: bool,
    /// Local address, least significant octet first.
    pub address: [u8; 6],
    /// True for a random address, false for a public one.
    pub random: bool,
}

/// Link parameters from a legacy `CONNECT_IND` packet.
///
/// Timing fields retain their on-air units so the radio can schedule
/// connection events without rounding to whole milliseconds.
#[derive(Copy, Clone, Debug)]
pub struct Connection {
    /// Access address for data channel packets.
    pub aa: u32,
    /// Initial value of the 24-bit packet CRC.
    pub crc_init: u32,
    /// Width of the first transmit window in units of 1.25 ms.
    pub win_size: u8,
    /// Offset of the first transmit window after the transmit window delay,
    /// in units of 1.25 ms.
    pub win_offset: u16,
    /// Time between connection events in units of 1.25 ms.
    pub interval: u16,
    /// Maximum number of consecutive events the peripheral may skip.
    pub latency: u16,
    /// Supervision timeout in units of 10 ms.
    pub timeout: u16,
    /// Data channel map. Bit 0 of the first byte selects channel 0,
    /// and bit 4 of the last byte selects channel 36.
    pub chm: [u8; 5],
    /// Channel selection algorithm #1 hop increment, from 5 through 16.
    pub hop: u8,
    /// Central sleep clock accuracy class, from 0 through 7.
    pub sca: u8,
}

/// New timing parameters from an `LL_CONNECTION_UPDATE_IND` packet.
#[derive(Copy, Clone, Debug)]
pub struct ConnectionUpdate {
    /// Width of the transmit window at the instant in units of 1.25 ms.
    pub win_size: u8,
    /// Offset from the old anchor point at the instant in units of 1.25 ms.
    pub win_offset: u16,
    /// New time between connection events in units of 1.25 ms.
    pub interval: u16,
    /// Maximum number of consecutive events the peripheral may skip.
    pub latency: u16,
    /// Supervision timeout in units of 10 ms.
    pub timeout: u16,
    /// Wrapping connection event counter at which the update takes effect.
    pub instant: u16,
}

/// Services the BLE stack needs from the radio and application.
///
/// Calls can run in interrupt context. Keep them bounded and avoid calling
/// back into the stack. Copy any packet or parameters the radio needs after
/// a call returns into storage owned by the driver.
pub trait Radio {
    /// Prepare one AES-128 key and lend the forward block operation for
    /// pairing or one CCM packet. Return None if unavailable or if any
    /// block fails. An unencrypted radio may leave this unimplemented.
    fn with_aes<T>(
        &mut self,
        _key: &[u8; 16],
        _op: impl FnOnce(&mut dyn FnMut(&[u8; 16]) -> Option<[u8; 16]>) -> T,
    ) -> Option<T>
    where
        Self: Sized,
    {
        None
    }

    /// Report a change in connection or MIDI subscription state.
    fn link(&mut self, event: LinkEvent);

    /// Deliver one decoded USB-MIDI event with the peer's timestamps.
    fn midi_in(&mut self, event: Received);

    /// Peek at the next outgoing USB-MIDI event and its local time in ms.
    ///
    /// Use cable zero for all events and CIN 5 for Tune Request. The encoder
    /// takes the timestamp modulo 8192 ms. Keep the event at the head of the
    /// queue until [`Self::midi_pop`] removes it.
    fn midi_peek(&self) -> Option<(EventPacket, u32)>;

    /// Remove the event returned by [`Self::midi_peek`].
    fn midi_pop(&mut self);

    /// Select the built-in MIDI host's pairing policy.
    fn pairing(&self) -> Pairing {
        Pairing::Disabled
    }

    /// Read a monotonic microsecond counter that wraps at 2^32.
    fn time_us(&self) -> u32;

    /// Fill all of `out` with fresh random bytes suitable for pairing.
    fn rand(&self, out: &mut [u8]);

    /// Start or refresh legacy advertising at an interval in units of 625 us.
    ///
    /// Each slice is a complete PDU including the two-byte header and
    /// six-byte advertiser address. Bits 0, 1, and 2 of `channels`
    /// select primary advertising channels 37, 38, and 39, respectively.
    /// The FM-1 uses a fixed configuration and only supports `0b111`.
    fn adv_start(&mut self, adv: &[u8], scan_rsp: &[u8], interval: u16, channels: u8);

    /// Stop advertising and responding to scan requests.
    fn adv_stop(&mut self);

    /// Start listening for advertisements with the selected scan policy.
    fn scan_start(&mut self, scan: Scan);

    /// Stop scanning for advertisements.
    fn scan_stop(&mut self);

    /// Scan for the peer addressed by the complete `CONNECT_IND` PDU in
    /// `cind`. Transmit it on a match and use `conn` for the new central link.
    /// The scan interval and window are in units of 625 us.
    fn init_start(&mut self, interval: u16, window: u16, cind: &[u8; 36], conn: &Connection);

    /// Cancel an outstanding connection attempt.
    fn init_stop(&mut self);

    /// Schedule peripheral connection events after accepting a connection.
    fn conn_start(&mut self, conn: &Connection);

    /// Stop scheduling events for the current connection.
    fn conn_stop(&mut self);

    /// Schedule a timing change for the event specified by `update.instant`.
    fn conn_update(&mut self, update: &ConnectionUpdate);

    /// Apply a new [`Connection::chm`] when the event counter reaches `instant`.
    fn chmap_update(&mut self, map: &[u8; 5], instant: u16);
}

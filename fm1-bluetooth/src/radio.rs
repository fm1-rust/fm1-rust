// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Radio scheduling and application callbacks for the BLE stack.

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
    /// Report the connection, MIDI subscription, and outbound initiation state.
    fn link(&mut self, connected: bool, subscribed: bool, initiating: bool);

    /// Deliver one USB-MIDI event packed in little-endian byte order.
    ///
    /// `time_ms` is the event's timestamp and `last_ms` is the final timestamp
    /// in the same BLE-MIDI packet. Both use the peer's clock modulo 8192 ms.
    fn midi_in(&mut self, packet: u32, time_ms: u16, last_ms: u16);

    /// Peek at the next outgoing USB-MIDI event and its local time in ms.
    ///
    /// Pack a cable-zero [`crate::EventPacket`] with [`u32::from_le_bytes`].
    /// Use CIN 5 for Tune Request. Keep the event at
    /// the head of the queue until [`Self::midi_pop`] removes it.
    fn midi_peek(&self) -> Option<(u32, u32)>;

    /// Remove the event returned by [`Self::midi_peek`].
    fn midi_pop(&mut self);

    /// Return whether the application currently permits pairing.
    fn pairing_allowed(&self) -> bool;

    /// Read a monotonic microsecond counter that wraps at 2^32.
    fn time_us(&self) -> u32;

    /// Fill all of `out` with fresh random bytes suitable for pairing.
    fn rand(&self, out: &mut [u8]);

    /// Start or refresh legacy advertising at an interval in units of 625 us.
    ///
    /// Each length counts valid bytes from the start of the corresponding
    /// buffer, including the two-byte header. Bits 0, 1, and 2 of `channels`
    /// select primary advertising channels 37, 38, and 39, respectively.
    fn adv_start(
        &mut self,
        adv: &[u8; 39],
        adv_len: u8,
        scan_rsp: &[u8; 39],
        scan_rsp_len: u8,
        interval: u16,
        channels: u8,
    );

    /// Stop advertising and responding to scan requests.
    fn adv_stop(&mut self);

    /// Scan for `window` out of every `interval`, both in units of 625 us.
    ///
    /// When `active` is nonzero, send scan requests using address `own`.
    /// A nonzero `own_rand` identifies a random address and zero a public one.
    fn scan_start(&mut self, interval: u16, window: u16, active: u8, own_rand: u8, own: &[u8; 6]);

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

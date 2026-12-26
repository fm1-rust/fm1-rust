//! Low-level WL82 Bluetooth LE radio on CPU0.
//!
//! The BSP owns the registers, DMA arena, and interrupt vectors 29 and 45.
//! A [`Handler`] owns the state that interprets link packets. For the BLE MIDI
//! central and peripheral, use the `fm1-bluetooth` crate with its `fm1` feature.
//!
//! The adapter serializes foreground access and interrupt callbacks. The
//! baseband control block and DMA slots stay in the fixed WL82 memory window.
//! See the BSP README for the origin of the translated radio code.

#![cfg_attr(
    not(fm1),
    allow(
        dead_code,
        reason = "Only the board installs the radio and interrupt handlers"
    )
)]

mod adapter;
#[cfg(feature = "bluetooth-trace")]
pub mod handoff;

pub use wl82_hal::aes;

/// CPU-local packet engine. A failed operation reserves the engine until reset.
#[derive(Debug)]
pub struct PacketAes {
    engine: aes::Aes128,
    operations: u32,
    fault: Option<aes::Error>,
}

impl PacketAes {
    /// Take exclusive ownership of a hardware or simulated engine.
    #[must_use]
    pub fn new(engine: aes::Aes128) -> Self {
        Self {
            engine,
            operations: 0,
            fault: None,
        }
    }

    /// Completed operations (wrapping) and the first hardware error.
    #[must_use]
    pub fn status(&self) -> (u32, Option<aes::Error>) {
        (self.operations, self.fault)
    }

    /// Lend the forward block operation for this key. A failed block
    /// invalidates the whole result and prevents further use until reset.
    pub fn with_aes<T>(
        &mut self,
        key: &[u8; 16],
        op: impl FnOnce(&mut dyn FnMut(&[u8; 16]) -> Option<[u8; 16]>) -> T,
    ) -> Option<T> {
        if self.fault.is_some() {
            return None;
        }
        let result = self.engine.prepare(key).and_then(|mut prepared| {
            let mut fault = None;
            let value = op(&mut |input| {
                if fault.is_some() {
                    return None;
                }
                prepared.encrypt(input).map_err(|e| fault = Some(e)).ok()
            });
            fault.map_or(Ok(value), Err)
        });
        match &result {
            Ok(_) => self.operations = self.operations.wrapping_add(1),
            Err(error) => self.fault = Some(*error),
        }
        result.ok()
    }
}

mod advertising;
mod agc;
mod baseband;
mod connection;
mod dma;
mod initiating;
mod interrupts;
mod registers;
mod scanning;
mod state;

use crate::registers::csync as sync_peripherals;
pub use adapter::{Foreground, Radio, Storage};
use registers::compiler_barrier;
use state::Mode;

/// Bluetooth access selected with [`crate::radio::RadioPort::bluetooth`].
/// Starting the radio consumes the only port.
/// Even after a failed start or shutdown, the radio stays reserved until reset.
///
/// ```compile_fail,E0382
/// fn use_twice(board: fm1::Board) {
///     let port = board.radio.bluetooth();
///     let first = port;
///     let second = port;
/// }
/// ```
///
/// ```compile_fail,E0277
/// fn require_send<T: Send>() {}
/// require_send::<fm1::bluetooth::BluetoothPort>();
/// ```
pub struct BluetoothPort(pub(crate) crate::radio::RadioPort);

impl core::fmt::Debug for BluetoothPort {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("BluetoothPort").finish_non_exhaustive()
    }
}

impl BluetoothPort {
    /// Calibrate on CPU0 and initialize the handler with a static random
    /// address before enabling either interrupt. Call once before launching
    /// CPU1. The handler and scratch storage stay reserved until reset.
    ///
    /// # Errors
    /// Returns [`StartError::SupplySetup`] before touching the radio if board
    /// startup exhausted its P33 retries. Successful transactions cannot
    /// confirm the physical rail voltages.
    ///
    /// Returns [`StartError`] if another runtime owns the vectors, CPU1 is
    /// running, calibration or address generation fails, the initial link
    /// cannot be stopped, or this is a host.
    pub fn start<C: Handler>(
        self,
        storage: &'static Storage<C>,
        init: impl FnOnce(&mut C, &mut Radio, [u8; 6]),
    ) -> Result<Foreground<C>, StartError> {
        let Self(port) = self;
        match port.supply_setup {
            crate::power::SupplySetup::Complete { .. } => {}
            crate::power::SupplySetup::Failed(error) => return Err(StartError::SupplySetup(error)),
            crate::power::SupplySetup::Unavailable => return Err(StartError::Unavailable),
        }
        #[cfg(fm1)]
        {
            // SAFETY: Board issues exactly one CPU0 token after initializing
            // the timer. Passing it consumes the sole right to start the radio.
            unsafe { adapter::start(port, storage, init) }
        }
        #[cfg(not(fm1))]
        {
            let _ = (port.startup, storage, init);
            Err(StartError::Unavailable)
        }
    }
}

/// Reason the radio could not start.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum StartError {
    /// The P33 bridge failed during all three supply setup attempts.
    /// No radio interrupts were installed and calibration did not run.
    SupplySetup(crate::power::Error),
    /// CPU1 is already running.
    Cpu1Active,
    /// An interrupt runtime already enabled one of the two radio vectors.
    InterruptInUse,
    /// Radio initialization or calibration failed. Reset before retrying.
    Calibration,
    /// The random source returned only reserved addresses. Reset before retrying.
    Address,
    /// The baseband stayed busy during initial link configuration.
    /// Reset the board before retrying.
    StopFailed,
    /// There is no FM-1 radio on the host.
    Unavailable,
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

/// Client of a single radio. The driver calls these methods synchronously
/// on CPU0. Keep callbacks bounded. The radio borrow ends with each call.
///
/// The driver owns DMA storage. Received packets are snapshots, and a
/// transmit packet is copied to the available slot after the callback.
pub trait Handler: Send + 'static {
    /// A link stop timed out. Discard pending work and report the failure.
    /// Called once after the operation that failed, before an interrupt
    /// takes its waker or a foreground call returns. No further link
    /// operations are possible until the board resets.
    fn stop_failed(&mut self) {}

    /// Return a pending foreground notification after an interrupt.
    /// The BSP releases its device borrow before waking the task. Executors
    /// must support wakeups from an interrupt on CPU0.
    fn take_waker(&mut self) -> Option<core::task::Waker> {
        None
    }

    /// Finish an active link or scan when the foreground handle is dropped.
    fn stop(&mut self, radio: &mut Radio);
    /// A received advertisement or scan response and its raw signal strength.
    fn advertisement(&mut self, radio: &mut Radio, pdu: &[u8], rssi: u16);
    /// Handle a CONNECT_IND while advertising. To enter peripheral mode,
    /// call [`Radio::conn_start`] here and return true. Returning true alone
    /// consumes the request without granting a later mode change.
    fn connection_request(&mut self, radio: &mut Radio, pdu: &[u8]) -> bool;
    /// The radio has started a connection as central.
    fn central_connected(&mut self, radio: &mut Radio);
    /// A new data PDU, including its header, and private decryption scratch.
    fn receive(&mut self, radio: &mut Radio, pdu: &[u8], plaintext: &mut [u8; 251]);
    /// Write the next data PDU into `pdu` and return the written slice,
    /// including its two-byte header. Return `None` if no packet is ready.
    fn transmit<'a>(&mut self, radio: &mut Radio, pdu: &'a mut [u8; 257]) -> Option<&'a [u8]>;
    /// Whether there is more data after the outstanding transmission.
    fn tx_pending(&mut self, radio: &mut Radio) -> bool;
    /// The last transmission was acknowledged by the peer.
    fn tx_acked(&mut self, radio: &mut Radio);
    /// Finish an event, reporting its wrapping counter and reception status.
    fn event_end(&mut self, radio: &mut Radio, counter: u16, received: bool);
}

#[cfg(all(test, not(fm1)))]
mod tests {
    use super::*;

    struct Idle;

    impl Handler for Idle {
        fn stop(&mut self, _: &mut Radio) {}
        fn advertisement(&mut self, _: &mut Radio, _: &[u8], _: u16) {}
        fn connection_request(&mut self, _: &mut Radio, _: &[u8]) -> bool {
            false
        }
        fn central_connected(&mut self, _: &mut Radio) {}
        fn receive(&mut self, _: &mut Radio, _: &[u8], _: &mut [u8; 251]) {}
        fn transmit<'a>(&mut self, _: &mut Radio, _: &'a mut [u8; 257]) -> Option<&'a [u8]> {
            None
        }
        fn tx_pending(&mut self, _: &mut Radio) -> bool {
            false
        }
        fn tx_acked(&mut self, _: &mut Radio) {}
        fn event_end(&mut self, _: &mut Radio, _: u16, _: bool) {}
    }

    #[test]
    fn failed_supply_setup_prevents_radio_start() {
        use crate::power::{Error, SupplySetup};

        static STORAGE: Storage<Idle> = Storage::new(Idle);
        // Hold the simulated P33 bridge busy through all three attempts.
        crate::registers::write(0x13e08, 1);
        let mut board = crate::Board::init();
        crate::registers::write(0x13e08, 0);
        assert_eq!(board.supply_setup, SupplySetup::Failed(Error::Busy));

        // The public diagnostic can be overwritten by safe callers.
        board.supply_setup = SupplySetup::Complete { attempts: 1 };
        let mut initialized = false;
        let result = board
            .radio
            .bluetooth()
            .start(&STORAGE, |_, _, _| initialized = true);
        assert_eq!(
            result.expect_err("failed supply setup must block startup"),
            StartError::SupplySetup(Error::Busy)
        );
        assert!(!initialized);
    }

    #[test]
    fn host_has_no_radio() {
        static STORAGE: Storage<Idle> = Storage::new(Idle);
        let mut initialized = false;
        let board = crate::Board::init();
        let port = board.radio.bluetooth();
        let result = port.start(&STORAGE, |_, _, _| initialized = true);
        assert!(matches!(result, Err(StartError::Unavailable)));
        assert!(!initialized);
    }
}

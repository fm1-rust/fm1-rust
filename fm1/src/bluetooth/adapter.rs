// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! FM-1 radio ownership, startup, and callbacks across the platform boundary.
//!
//! Only CPU0 uses the radio. The two vectors run at equal priority. The
//! foreground masks both before borrowing the device and releases the borrow
//! before unmasking. Only a scoped radio borrow can reach the driver.

#[cfg(fm1)]
use super::baseband;
use super::compiler_barrier;
use super::registers::IrqMask;
use super::state::{Advertising, DriverState, Stats, Timing};
use super::{advertising, connection, initiating, interrupts, scanning};
use crate::Token;
#[cfg(fm1)]
use crate::bluetooth::StartError;
use crate::bluetooth::{Connection, ConnectionUpdate, Handler, Scan};
use crate::registers::with_interrupts_masked;
use core::{cell::RefCell, fmt};

#[cfg(all(test, not(fm1)))]
mod replay;

/// The CPU0 radio. Startup, interrupt callbacks, and [`Foreground::with`]
/// borrow the same peripheral handles for the life of the driver.
///
/// Starting advertising, scanning, or initiation over an active role
/// can wait up to 40 ms for a window or 3 ms for a connection to stop.
/// Inside a BLE interrupt a direct restart gets only 200 us. Defer
/// role changes to the foreground when a window may still be active.
/// A timeout latches [`Self::stop_failed`] until reset.
pub struct Radio {
    _core: Token,
    pub(super) state: DriverState,
    pub(super) timing: Timing,
    pub(super) stats: Stats,
    pub(super) trace: crate::radio::Trace,
    pub(super) link: super::registers::Link,
    pub(super) rng: wl82_pac::Rng,
    #[cfg(all(fm1, feature = "bluetooth-aes"))]
    aes: super::PacketAes,
}

impl fmt::Debug for Radio {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Radio").finish_non_exhaustive()
    }
}

#[test]
fn advertising_copies_only_the_supplied_bytes_of_each_pdu() {
    let mut adv = [0x55; 39];
    adv[..2].copy_from_slice(&[0x40, 37]);
    let response = [0x44, 6, 1, 2, 3, 4, 5, 0xc0];
    adv[2..8].copy_from_slice(&response[2..]);
    let config = Advertising::new(&adv, &response, 160);
    assert_eq!(config.packet.as_slice(), adv);
    assert_eq!(config.scan_rsp.as_slice(), response);
}

#[test]
#[should_panic]
fn advertising_rejects_a_truncated_address() {
    Advertising::new(&[0; 7], &[0; 8], 160);
}

#[test]
#[should_panic]
fn advertising_rejects_an_oversized_scan_response() {
    Advertising::new(&[0; 8], &[0; 40], 160);
}

impl Radio {
    /// Borrow the CPU0 AES engine for packet protection within this callback.
    #[cfg(feature = "bluetooth-aes")]
    pub fn packet_aes(&mut self) -> Option<&mut super::PacketAes> {
        #[cfg(fm1)]
        {
            Some(&mut self.aes)
        }
        #[cfg(not(fm1))]
        {
            None
        }
    }

    /// Whether a link stop failed to confirm that the baseband was idle.
    /// After a failure the driver ignores link changes and reserves the
    /// control block and DMA slots until the board resets.
    #[must_use]
    pub fn stop_failed(&self) -> bool {
        self.state.mode == super::Mode::StopFailed
    }

    /// Read a monotonic microsecond counter that wraps at 2^32.
    #[must_use]
    pub fn time_us(&self) -> u32 {
        self.timing.time_us(crate::time::cycles())
    }

    /// Fill all of `out` with fresh random bytes suitable for pairing.
    pub fn rand(&self, out: &mut [u8]) {
        for chunk in out.chunks_mut(4) {
            let word = super::registers::random_word(self).to_le_bytes();
            chunk.copy_from_slice(&word[..chunk.len()]);
        }
    }

    /// Start or refresh legacy advertising at an interval in units of 625 us.
    ///
    /// Each slice is a complete PDU including the two-byte header and
    /// six-byte advertiser address. Pass `0b111` for channels 37, 38, and 39.
    /// The WL82 driver uses a fixed configuration and ignores other masks.
    ///
    /// # Panics
    /// Panics if either length is outside 8 through 39 bytes.
    pub fn adv_start(&mut self, adv: &[u8], scan_rsp: &[u8], interval: u16, _channels: u8) {
        advertising::start(self, Advertising::new(adv, scan_rsp, interval))
    }

    /// Stop advertising and responding to scan requests.
    pub fn adv_stop(&mut self) {
        advertising::stop(self)
    }

    /// Start listening for advertisements with the selected scan policy.
    pub fn scan_start(&mut self, scan: Scan) {
        scanning::start(self, scan)
    }

    /// Stop scanning for advertisements.
    pub fn scan_stop(&mut self) {
        scanning::stop(self)
    }

    /// Scan for the peer addressed by the complete `CONNECT_IND` PDU in
    /// `cind`. Transmit it on a match and use `conn` for the new central link.
    /// The scan interval and window are in units of 625 us.
    pub fn init_start(&mut self, interval: u16, window: u16, cind: &[u8; 36], conn: &Connection) {
        initiating::start(self, interval, window, cind, conn)
    }

    /// Cancel an outstanding connection attempt.
    pub fn init_stop(&mut self) {
        initiating::stop(self)
    }

    /// Schedule peripheral connection events after accepting a connection.
    pub fn conn_start(&mut self, conn: &Connection) {
        connection::start_peripheral(self, conn)
    }

    /// Stop scheduling events for the current connection.
    pub fn conn_stop(&mut self) {
        connection::stop(self)
    }

    /// Schedule a timing change for the event specified by `update.instant`.
    pub fn conn_update(&mut self, update: &ConnectionUpdate) {
        connection::update(self, update)
    }

    /// Apply a new [`Connection::chm`] when the event counter reaches `instant`.
    pub fn chmap_update(&mut self, map: &[u8; 5], instant: u16) {
        connection::update_channels(self, map, instant)
    }
}

/// The caller's handler and packet scratch, separate from the DMA arena.
/// A PDU has a two-byte header and up to 255 bytes including a four-byte MIC.
pub(super) struct Device<C> {
    pub(super) stack: C,
    pub(super) packet: [u8; 257],
    pub(super) plaintext: [u8; 251],
}

/// Static storage for one handler, its packet snapshot, and decryption scratch.
/// Construct this in a static to keep large buffers off the interrupt stack.
/// Access is only possible through the one CPU0 port and its two interrupts.
pub struct Storage<C>(RefCell<Slot<C>>);

// Storage can be reserved before the board exists. Install the unique
// radio at startup, before making either interrupt reachable.
struct Slot<C> {
    device: Device<C>,
    radio: Installation,
}

// The empty variant needs an explicit zero tag. Option<Radio> can encode
// None as an invalid boolean (2) in the link state. That one nonzero byte
// puts the entire zero-initialized handler and its buffers in flash.
#[repr(u8)]
#[allow(
    clippy::large_enum_variant,
    reason = "The radio lives inline in static storage, without a heap"
)]
enum Installation {
    Empty,
    Active(Radio),
}

impl<C> Slot<C> {
    fn parts(&mut self) -> (&mut Device<C>, &mut Radio) {
        let Installation::Active(radio) = &mut self.radio else {
            unreachable!("radio installed before dispatch")
        };
        (&mut self.device, radio)
    }
}

impl<C: Handler> Slot<C> {
    // A callback can stop and try to restart in a single borrow. Notify
    // the handler after it returns so it cannot overwrite the failure
    // with the next protocol state. Never call into the handler recursively.
    fn run<R>(&mut self, f: impl FnOnce(&mut Device<C>, &mut Radio) -> R) -> R {
        let (device, radio) = self.parts();
        let failed = radio.stop_failed();
        let result = f(device, radio);
        if !failed && radio.stop_failed() {
            device.stack.stop_failed();
        }
        result
    }
}

// SAFETY: The cell is private. Only the unique CPU0 port can register it.
// Foreground operations mask the radio interrupts before borrowing the cell.
// Both vectors run at equal priority on CPU0. No other core has an accessor.
unsafe impl<C: Send> Sync for Storage<C> {}

impl<C> Storage<C> {
    /// Reserve handler state and packet buffers at compile time.
    pub const fn new(handler: C) -> Self {
        Self(RefCell::new(Slot {
            device: Device {
                stack: handler,
                packet: [0; 257],
                plaintext: [0; 251],
            },
            radio: Installation::Empty,
        }))
    }
}

impl<C> fmt::Debug for Storage<C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Storage").finish_non_exhaustive()
    }
}

// Erase the handler type only at the two interrupt vectors. The IRQ body
// and its calls into the handler remain monomorphized.
trait Dispatch: Sync {
    /// # Safety
    /// Call on the storage published for this radio, from its CPU0 RX
    /// vector if `rx` is true or its event vector otherwise. Neither BLE
    /// vector may nest, and all foreground borrows must have ended.
    unsafe fn interrupt(&self, rx: bool);
}

impl<C: Handler> Dispatch for Storage<C> {
    unsafe fn interrupt(&self, rx: bool) {
        let mut slot = self.0.borrow_mut();
        slot.run(|device, radio| {
            // SAFETY: Called from the matching vector with exclusive CPU0 access.
            unsafe {
                if rx {
                    interrupts::receive(radio, device);
                } else {
                    interrupts::event(radio, device);
                }
                if radio.stop_failed() {
                    IrqMask::MASKED.replace();
                }
            }
        });
        // A waker belongs to the executor. Do not call it with the
        // device borrowed or while the driver is handling a packet.
        let wake = slot.device.stack.take_waker();
        drop(slot);
        if let Some(waker) = wake {
            waker.wake();
        }
    }
}

static mut ACTIVE: Option<&'static dyn Dispatch> = None;

/// # Safety
/// Enter only from the non-nesting CPU0 BLE vectors, with `rx` true
/// exactly for the RX vector. Startup and shutdown must mask both vectors
/// while changing `ACTIVE`, and foreground access must exclude dispatch.
pub(super) unsafe fn dispatch(rx: bool) {
    // SAFETY: Only the two CPU0 vectors read this slot. Startup and shutdown
    // change it while both vectors are masked. The storage lives until reset.
    unsafe {
        if let Some(active) = ACTIVE {
            active.interrupt(rx);
        }
    }
}

/// # Safety
/// The port must be the sole CPU0 token issued by Board after timer setup.
#[cfg(fm1)]
pub(super) unsafe fn start<C: Handler>(
    port: crate::radio::RadioPort,
    storage: &'static Storage<C>,
    init: impl FnOnce(&mut C, &mut Radio, [u8; 6]),
) -> Result<Foreground<C>, StartError> {
    use super::registers::irqs_assigned;

    let addr = &mut [0; 6];
    // The foreground owns startup on CPU0. Check ownership and
    // mask the two newly attached vectors before restoring other interrupts.
    with_interrupts_masked(|| {
        if crate::radio::cpu1_active() {
            return Err(StartError::Cpu1Active);
        }
        if irqs_assigned() {
            return Err(StartError::InterruptInUse);
        }
        // SAFETY: Both sources were free and CPU0 interrupts remain masked.
        unsafe { interrupts::attach() };
        Ok(())
    })?;

    // Build the radio in its permanent slot so the caller's stack need
    // not retain a second copy of the link state. Neither vector can see
    // this slot until startup publishes ACTIVE below.
    let mut slot = storage.0.borrow_mut();
    slot.radio = Installation::Active(Radio {
        _core: Token::new(),
        state: DriverState::new(),
        timing: Timing::default(),
        stats: Stats::default(),
        trace: crate::radio::Trace::default(),
        link: super::registers::Link::new(port.baseband),
        rng: port.rng,
        #[cfg(all(fm1, feature = "bluetooth-aes"))]
        aes: super::PacketAes::new(super::aes::Aes128::new(
            port.aes,
            crate::time::cycles,
            core::num::NonZeroU32::new(crate::time::Timers::CRYSTAL_HZ / 10_000).expect("100 us"),
        )),
    });
    let (device, radio) = slot.parts();
    // SAFETY: CPU0 owns the radio and both radio vectors are masked.
    if !unsafe { baseband::start(radio, port.startup) } {
        slot.radio = Installation::Empty;
        return Err(StartError::Calibration);
    }

    // A static random address has both high bits set. The remaining
    // 46 bits must include both a set bit and a clear bit.
    for _ in 0..8 {
        radio.rand(addr);
        addr[5] |= 0xc0;
        if *addr == [0, 0, 0, 0, 0, 0xc0] || *addr == [0xff; 6] {
            continue;
        }
        init(&mut device.stack, radio, *addr);
        if radio.stop_failed() {
            // Neither vector has been published. Keep both masked and
            // leave the radio and its DMA arena in their permanent slots.
            device.stack.stop_failed();
            return Err(StartError::StopFailed);
        }
        drop(slot);
        // SAFETY: Both vectors are still masked and init's borrow has ended.
        // Publish the permanent storage before enabling either interrupt.
        unsafe {
            ACTIVE = Some(storage);
            compiler_barrier();
            IrqMask::ENABLED.replace();
        }
        return Ok(Foreground {
            storage,
            _core: Token::new(),
        });
    }
    slot.radio = Installation::Empty;
    Err(StartError::Address)
}

/// Exclusive foreground access to the running radio on CPU0. Dropping this
/// handle masks both vectors and calls [`Handler::stop`] before returning.
pub struct Foreground<C: Handler> {
    storage: &'static Storage<C>,
    _core: Token,
}

impl<C: Handler> fmt::Debug for Foreground<C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Foreground").finish_non_exhaustive()
    }
}

#[cfg(fm1)]
impl<C: Handler> Drop for Foreground<C> {
    fn drop(&mut self) {
        // SAFETY: Only a successful start creates this CPU0 handle.
        // Stop dispatch before lending the handler to the shutdown callback.
        unsafe {
            IrqMask::MASKED.replace();
            compiler_barrier();
            ACTIVE = None;
        }
        let mut slot = self.storage.0.borrow_mut();
        slot.run(|device, radio| device.stack.stop(radio));
    }
}

impl<C: Handler> Foreground<C> {
    /// Run a radio operation with both radio vectors masked. Other
    /// interrupts remain available during potentially long mode changes.
    pub fn with<R>(&mut self, f: impl FnOnce(&mut C, &mut Radio) -> R) -> R {
        // SAFETY: The unique CPU0 handle excludes competing foreground
        // transitions. End the cell borrow before allowing IRQ dispatch.
        #[cfg(fm1)]
        let saved = unsafe { IrqMask::MASKED.replace() };
        compiler_barrier();
        let mut slot = self.storage.0.borrow_mut();
        let result = slot.run(|device, radio| f(&mut device.stack, radio));
        #[cfg(fm1)]
        let resume = !slot.parts().1.stop_failed();
        drop(slot);
        compiler_barrier();
        #[cfg(fm1)]
        if resume {
            // SAFETY: The callback and its temporary borrows have ended.
            // A failed stop leaves both vectors masked until reset.
            unsafe { saved.replace() };
        }
        result
    }

    /// Copy a short snapshot. CPU0 interrupts are masked for the closure.
    pub fn read<R>(&self, f: impl FnOnce(&C) -> R) -> R {
        with_interrupts_masked(|| f(&self.storage.0.borrow().device.stack))
    }

    /// Update a short queue entry. CPU0 interrupts are masked for the closure.
    pub fn poll<R>(&mut self, f: impl FnOnce(&mut C) -> R) -> R {
        with_interrupts_masked(|| f(&mut self.storage.0.borrow_mut().device.stack))
    }
}

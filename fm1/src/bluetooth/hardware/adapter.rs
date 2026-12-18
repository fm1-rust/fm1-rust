// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! FM-1 radio ownership, startup, and callbacks across the platform boundary.
//!
//! Only CPU0 uses the radio. The two vectors run at equal priority. The
//! foreground masks both before borrowing the device and releases the borrow
//! before unmasking. Only a scoped radio borrow can reach the driver.

#[cfg(fm1)]
use super::baseband;
use super::baseband::Advertising;
use super::registers::fm1_ble_irqs_hold;
use super::state::{DriverState, Stats, Timing};
use super::{advertising, connection, initiating, interrupts, scanning};
use super::{fm1_ble_compiler_barrier, restore_interrupts, save_interrupts};
use crate::Token;
#[cfg(fm1)]
use crate::bluetooth::StartError;
use crate::bluetooth::{Connection, ConnectionUpdate, Handler, Scan};
use core::{cell::RefCell, fmt};

/// The CPU0 radio. Startup, interrupt callbacks, and [`Foreground::with`]
/// borrow the same peripheral handles for the life of the driver.
pub struct Radio {
    _core: Token,
    pub(super) state: DriverState,
    pub(super) timing: Timing,
    pub(super) stats: Stats,
    pub(super) clock: crate::bluetooth::RfClock,
    pub(super) baseband: wl82_pac::Baseband,
    pub(super) rng: wl82_pac::Rng,
}

impl fmt::Debug for Radio {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Radio").finish_non_exhaustive()
    }
}

impl Advertising {
    fn new(adv: &[u8], scan_rsp: &[u8], interval: u16, channels: u8) -> Self {
        // Both PDUs include the two-byte header and six-byte address.
        // Derive the lengths from the slices copied into driver storage.
        let mut config = Self {
            adv: [0; 39],
            adv_len: legacy_len(adv),
            scan_rsp: [0; 39],
            scan_rsp_len: legacy_len(scan_rsp),
            interval,
            channels,
        };
        config.adv[..adv.len()].copy_from_slice(adv);
        config.scan_rsp[..scan_rsp.len()].copy_from_slice(scan_rsp);
        config
    }
}

fn legacy_len(pdu: &[u8]) -> u8 {
    assert!((8..=39).contains(&pdu.len()));
    u8::try_from(pdu.len()).expect("legacy advertising PDU fits in 39 bytes")
}

#[test]
fn advertising_copies_only_the_supplied_bytes_of_each_pdu() {
    let mut adv = [0x55; 39];
    adv[..2].copy_from_slice(&[0x40, 37]);
    let response = [0x44, 6, 1, 2, 3, 4, 5, 0xc0];
    adv[2..8].copy_from_slice(&response[2..]);
    let config = Advertising::new(&adv, &response, 160, 7);
    assert_eq!(config.adv_len, 39);
    assert_eq!(config.adv, adv);
    assert_eq!(config.scan_rsp_len, 8);
    assert_eq!(config.scan_rsp[..8], response);
    assert_eq!(config.scan_rsp[8..], [0; 31]);
}

#[test]
#[should_panic]
fn advertising_rejects_a_truncated_address() {
    Advertising::new(&[0; 7], &[0; 8], 160, 7);
}

#[test]
#[should_panic]
fn advertising_rejects_an_oversized_scan_response() {
    Advertising::new(&[0; 8], &[0; 40], 160, 7);
}

impl Radio {
    /// Read a monotonic microsecond counter that wraps at 2^32.
    #[must_use]
    pub fn time_us(&self) -> u32 {
        self.timing.time_us(crate::time::cycles())
    }

    /// Fill all of `out` with fresh random bytes suitable for pairing.
    pub fn rand(&self, out: &mut [u8]) {
        for chunk in out.chunks_mut(4) {
            let word = super::registers::fm1_ble_rng32(self).to_le_bytes();
            chunk.copy_from_slice(&word[..chunk.len()]);
        }
    }

    /// Start or refresh legacy advertising at an interval in units of 625 us.
    ///
    /// Each slice is a complete PDU including the two-byte header and
    /// six-byte advertiser address. Bits 0, 1, and 2 of `channels`
    /// select primary advertising channels 37, 38, and 39, respectively.
    ///
    /// # Panics
    /// Panics if either length is outside 8 through 39 bytes.
    pub fn adv_start(&mut self, adv: &[u8], scan_rsp: &[u8], interval: u16, channels: u8) {
        let config = Advertising::new(adv, scan_rsp, interval, channels);
        advertising::start(self, &config)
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
    unsafe fn interrupt(&self, rx: bool);
}

impl<C: Handler> Dispatch for Storage<C> {
    unsafe fn interrupt(&self, rx: bool) {
        let mut slot = self.0.borrow_mut();
        let (device, radio) = slot.parts();
        // SAFETY: Called from the matching vector with exclusive CPU0 access.
        unsafe {
            if rx {
                interrupts::receive(radio, device);
            } else {
                interrupts::event(radio, device);
            }
        }
        // A waker belongs to the executor. Do not call it with the
        // device borrowed or while the driver is handling a packet.
        let wake = device.stack.take_waker();
        drop(slot);
        if let Some(waker) = wake {
            waker.wake();
        }
    }
}

static mut ACTIVE: Option<&'static dyn Dispatch> = None;

pub(super) unsafe fn dispatch(rx: bool) {
    // SAFETY: Only the two CPU0 vectors read this slot. Startup and shutdown
    // change it while both vectors are masked. The storage lives until reset.
    unsafe {
        if let Some(active) = ACTIVE {
            active.interrupt(rx);
        }
    }
}

unsafe fn hold_radio(hold: i32) {
    // SAFETY: Preserve the CPU0 interrupt mask across both vector updates.
    unsafe {
        let saved = save_interrupts();
        fm1_ble_irqs_hold(hold);
        restore_interrupts(saved);
    }
}

unsafe fn assigned(irq: u32) -> bool {
    let reg = (0x1eef100 + 4 * (irq >> 3)) as *const u32;
    // SAFETY: Called with one of the two WL82 BLE vector numbers.
    unsafe { core::ptr::read_volatile(reg) & (1 << (4 * (irq & 7))) != 0 }
}

/// # Safety
/// The port must be the sole CPU0 token issued by Board after timer setup.
#[cfg(fm1)]
pub(in crate::bluetooth) unsafe fn start<C: Handler>(
    port: crate::bluetooth::BluetoothPort,
    storage: &'static Storage<C>,
    init: impl FnOnce(&mut C, &mut Radio, [u8; 6]),
) -> Result<Foreground<C>, StartError> {
    use super::calibration::{
        fm1_rf_cal_on, fm1_rfc_scan_rc, fm1_rfc_scanned, fm1_rfc_trim_rc, fm1_rfc_trimmed,
    };
    use super::cpu1_active;
    use super::registers::{FM1_IRQ_BLE_EVENT, FM1_IRQ_BLE_RX};
    use super::rf::{ble_rf_trims, fm1_ble_rf_stat};

    let addr = &mut [0; 6];
    static TRIMS: ble_rf_trims = ble_rf_trims {
        x106: [11, 11],
        x107: [1, 7, 4, 7, 11, 1, 7],
        x108: [0; 20],
        x187: [0; 68],
    };
    // SAFETY: The foreground owns startup on CPU0. Check ownership and
    // mask the two newly attached vectors before restoring other interrupts.
    unsafe {
        let saved = save_interrupts();
        let c1_con = core::ptr::read_volatile(0x1eee004usize as *const u32);
        if cpu1_active() || c1_con & 0xa == 8 {
            restore_interrupts(saved);
            return Err(StartError::Cpu1Active);
        }
        if assigned(FM1_IRQ_BLE_RX) || assigned(FM1_IRQ_BLE_EVENT) {
            restore_interrupts(saved);
            return Err(StartError::InterruptInUse);
        }
        interrupts::attach();
        restore_interrupts(saved);
    }

    // Build the radio in its permanent slot so the caller's stack need
    // not retain a second copy of the link state. Neither vector can see
    // this slot until startup publishes ACTIVE below.
    let mut slot = storage.0.borrow_mut();
    slot.radio = Installation::Active(Radio {
        _core: port.core,
        state: DriverState::new(),
        timing: Timing::default(),
        stats: Stats::default(),
        clock: port.clock,
        baseband: port.baseband,
        rng: port.rng,
    });
    let (device, radio) = slot.parts();
    // SAFETY: CPU0 owns the radio, both vectors are masked, and only
    // this startup sequence reads the calibration results.
    unsafe {
        fm1_rf_cal_on = 1;
        baseband::start(radio, &TRIMS);
        if fm1_ble_rf_stat.ran == 0
            || fm1_ble_rf_stat.burst == 0
            || fm1_ble_rf_stat.bad_op != 0
            || fm1_ble_rf_stat.bbp_timeouts != 0
            || fm1_ble_rf_stat.spi_timeouts != 0
            || fm1_rfc_scanned == 0
            || fm1_rfc_trimmed == 0
            || fm1_rfc_scan_rc != 0
            || fm1_rfc_trim_rc != 0
        {
            slot.radio = Installation::Empty;
            return Err(StartError::Calibration);
        }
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
        drop(slot);
        // SAFETY: Both vectors are still masked and init's borrow has ended.
        // Publish the permanent storage before enabling either interrupt.
        unsafe {
            ACTIVE = Some(storage);
            fm1_ble_compiler_barrier();
            hold_radio(0);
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
            hold_radio(1);
            fm1_ble_compiler_barrier();
            ACTIVE = None;
        }
        let mut slot = self.storage.0.borrow_mut();
        let (device, radio) = slot.parts();
        device.stack.stop(radio);
    }
}

impl<C: Handler> Foreground<C> {
    /// Run a radio operation with both radio vectors masked. Other
    /// interrupts remain available during potentially long mode changes.
    pub fn with<R>(&mut self, f: impl FnOnce(&mut C, &mut Radio) -> R) -> R {
        // A host cannot construct this handle, but generic callers still
        // instantiate these methods. Keep interrupt symbols target-only.
        // SAFETY: The unique CPU0 handle excludes competing foreground
        // transitions. End the cell borrow before allowing IRQ dispatch.
        #[cfg(fm1)]
        unsafe {
            hold_radio(1)
        };
        fm1_ble_compiler_barrier();
        let result = {
            let mut slot = self.storage.0.borrow_mut();
            let (device, radio) = slot.parts();
            f(&mut device.stack, radio)
        };
        fm1_ble_compiler_barrier();
        // SAFETY: The callback and its temporary borrows have ended.
        #[cfg(fm1)]
        unsafe {
            hold_radio(0)
        };
        result
    }

    /// Copy a short snapshot. CPU0 interrupts are masked for the closure.
    pub fn read<R>(&self, f: impl FnOnce(&C) -> R) -> R {
        self.masked(|| f(&self.storage.0.borrow().device.stack))
    }

    /// Update a short queue entry. CPU0 interrupts are masked for the closure.
    pub fn poll<R>(&mut self, f: impl FnOnce(&mut C) -> R) -> R {
        self.masked(|| f(&mut self.storage.0.borrow_mut().device.stack))
    }

    fn masked<R>(&self, f: impl FnOnce() -> R) -> R {
        // SAFETY: This handle cannot move off CPU0. Both internal closures
        // release the handler before restoring the complete prior mask.
        #[cfg(fm1)]
        let saved = unsafe { save_interrupts() };
        fm1_ble_compiler_barrier();
        let result = f();
        fm1_ble_compiler_barrier();
        // SAFETY: Restore the state from the matching save on this core.
        #[cfg(fm1)]
        unsafe {
            restore_interrupts(saved)
        };
        result
    }
}

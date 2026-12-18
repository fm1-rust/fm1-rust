// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! FM-1 radio ownership, startup, and callbacks across the platform boundary.
//!
//! Only CPU0 uses the radio. The two vectors run at equal priority. The
//! foreground masks both before borrowing the device and releases the borrow
//! before unmasking. Only a scoped radio borrow can reach the driver.

use super::baseband::ble_hw_adv;
use super::driver;
use super::registers::fm1_ble_irqs_hold;
use super::{fm1_ble_compiler_barrier, restore_interrupts, save_interrupts};
use crate::Token;
#[cfg(fm1)]
use crate::bluetooth::StartError;
use crate::bluetooth::{Connection, ConnectionUpdate, Handler};
use core::{cell::RefCell, fmt};

/// The CPU0 radio. Startup, interrupt callbacks, and [`Foreground::with`]
/// borrow the same peripheral handles for the life of the driver.
pub struct Radio {
    _core: Token,
    pub(super) clock: crate::bluetooth::RfClock,
    pub(super) baseband: wl82_pac::Baseband,
    pub(super) rng: wl82_pac::Rng,
}

impl fmt::Debug for Radio {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Radio").finish_non_exhaustive()
    }
}

impl Radio {
    /// Read a monotonic microsecond counter that wraps at 2^32.
    #[must_use]
    pub fn time_us(&self) -> u32 {
        // SAFETY: Device access serializes updates to the extended clock.
        unsafe { driver::ble_hw_time_us() }
    }

    /// Fill all of `out` with fresh random bytes suitable for pairing.
    pub fn rand(&self, out: &mut [u8]) {
        driver::ble_hw_rand(self, out)
    }

    /// Start or refresh legacy advertising at an interval in units of 625 us.
    ///
    /// Each length counts valid bytes from the start of the corresponding
    /// buffer, including the two-byte header. Bits 0, 1, and 2 of `channels`
    /// select primary advertising channels 37, 38, and 39, respectively.
    ///
    /// # Panics
    /// Panics if either length is outside 8 through 39 bytes.
    pub fn adv_start(
        &mut self,
        adv: &[u8; 39],
        adv_len: u8,
        scan_rsp: &[u8; 39],
        scan_rsp_len: u8,
        interval: u16,
        channels: u8,
    ) {
        // Both legacy PDUs include a two-byte header and six-byte address.
        assert!((8..=39).contains(&adv_len) && (8..=39).contains(&scan_rsp_len));
        let config = ble_hw_adv {
            adv: *adv,
            adv_len,
            scan_rsp: *scan_rsp,
            scan_rsp_len,
            interval,
            channels,
        };
        // SAFETY: The driver owns copies for later advertising events.
        unsafe { driver::ble_hw_adv_start(self, &config) }
    }

    /// Stop advertising and responding to scan requests.
    pub fn adv_stop(&mut self) {
        // SAFETY: Exclusive radio access during the state transition.
        unsafe { driver::ble_hw_adv_stop(self) }
    }

    /// Scan for `window` out of every `interval`, both in units of 625 us.
    ///
    /// When `active` is nonzero, send scan requests using address `own`.
    /// A nonzero `own_rand` identifies a random address and zero a public one.
    pub fn scan_start(
        &mut self,
        interval: u16,
        window: u16,
        active: u8,
        own_rand: u8,
        own: &[u8; 6],
    ) {
        // SAFETY: The radio copies all six address bytes during setup.
        unsafe { driver::ble_hw_scan_start(self, interval, window, active, own_rand, own) }
    }

    /// Stop scanning for advertisements.
    pub fn scan_stop(&mut self) {
        // SAFETY: Exclusive radio access during the state transition.
        unsafe { driver::ble_hw_scan_stop(self) }
    }

    /// Scan for the peer addressed by the complete `CONNECT_IND` PDU in
    /// `cind`. Transmit it on a match and use `conn` for the new central link.
    /// The scan interval and window are in units of 625 us.
    pub fn init_start(&mut self, interval: u16, window: u16, cind: &[u8; 36], conn: &Connection) {
        // SAFETY: The driver copies the full CONNECT_IND and parameters.
        unsafe { driver::ble_hw_init_start(self, interval, window, cind, conn) }
    }

    /// Cancel an outstanding connection attempt.
    pub fn init_stop(&mut self) {
        // SAFETY: Exclusive radio access during the state transition.
        unsafe { driver::ble_hw_init_stop(self) }
    }

    /// Schedule peripheral connection events after accepting a connection.
    pub fn conn_start(&mut self, conn: &Connection) {
        // SAFETY: The radio consumes the parameters synchronously.
        unsafe { driver::ble_hw_conn_start(self, conn) }
    }

    /// Stop scheduling events for the current connection.
    pub fn conn_stop(&mut self) {
        // SAFETY: Exclusive radio access during the state transition.
        unsafe { driver::ble_hw_conn_stop(self) }
    }

    /// Schedule a timing change for the event specified by `update.instant`.
    pub fn conn_update(&mut self, update: &ConnectionUpdate) {
        // SAFETY: The radio saves its own copy until the update instant.
        unsafe { driver::ble_hw_conn_update(self, update) }
    }

    /// Apply a new [`Connection::chm`] when the event counter reaches `instant`.
    pub fn chmap_update(&mut self, map: &[u8; 5], instant: u16) {
        // SAFETY: The radio copies all five bytes into its pending map.
        unsafe { driver::ble_hw_chmap_update(self, map, instant) }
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
    radio: Option<Radio>,
}

impl<C> Slot<C> {
    fn parts(&mut self) -> (&mut Device<C>, &mut Radio) {
        let radio = self
            .radio
            .as_mut()
            .expect("radio installed before dispatch");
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
            radio: None,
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
                driver::hw_rx_irq(radio, device);
            } else {
                driver::hw_event_irq(radio, device);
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

    let mut radio = Radio {
        _core: port.core,
        clock: port.clock,
        baseband: port.baseband,
        rng: port.rng,
    };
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
        driver::ble_hw_wl82_attach();
        restore_interrupts(saved);
        fm1_rf_cal_on = 1;
        driver::ble_hw_wl82_start(&mut radio, &TRIMS);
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
        {
            let mut slot = storage.0.borrow_mut();
            init(&mut slot.device.stack, &mut radio, *addr);
            slot.radio = Some(radio);
        }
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

//! Polled UART1 receive DMA on the WL82. The board owns the ring,
//! interrupt mask, barriers, pin routing, and clock selection.
//!
//! The [UART register notes] describe the SDK's `uartx_isr` handshake.
//! Use complete CON0 commands. Reading back and modifying status would
//! replay unrelated bits. Both RDC and ACK also enable receive DMA, so
//! only an armed [`Rx`] can issue them.
//!
//! [UART register notes]: https://github.com/fm1-rust/fm1-rust/blob/0b8618b29d805188ca092c8e6df6ec5d918458fa/wl82-pac/README.md#L119-L142

use core::{marker::PhantomData, ops::Range};
use wl82_pac as pac;

const RX_PENDING: u32 = 1 << 14;
const TIMEOUT_PENDING: u32 = 1 << 11;
const CLEAR_RX_TIMEOUT: u32 = 0x1400;
const STOP: u32 = CLEAR_RX_TIMEOUT | (1 << 13);
const RDC: u32 = 1 << 7;
const DMA: u32 = 1 << 6;
const ENABLED: u32 = DMA | 1;

/// Board synchronization for the UART1 control sequence.
pub trait RxSync {
    /// Complete preceding peripheral writes with CSYNC.
    fn csync();

    /// Run the count handshake once with local interrupts masked. Restore
    /// the previous mask on return, including when called from an ISR.
    fn with_interrupts_masked<T>(f: impl FnOnce() -> T) -> T;
}

/// A snapshot of the hardware count. The count can wrap and DMA can
/// already be writing the next batch. This never grants a buffer borrow.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Batch {
    /// Low 16 bits of the number of bytes since the previous latch.
    pub bytes: u16,
    /// The receive threshold was pending at the second status read.
    pub watermark: bool,
}

#[cfg(not(target_arch = "pi32v2"))]
#[derive(Debug)]
struct Model {
    read: fn(usize) -> u32,
    write: fn(usize, u32),
}

/// Exclusive, CPU-local UART1 claim. Construction and drop are inert.
///
/// ```compile_fail,E0599
/// fn retained_flag(mut idle: wl82_hal::uart::Uart1) {
///     idle.capture();
/// }
/// ```
#[derive(Debug)]
pub struct Uart1 {
    base: *mut u8,
    #[cfg(not(target_arch = "pi32v2"))]
    model: Option<Model>,
}

/// UART1 writing into one fixed ring. Dropping this handle issues a
/// stop and CSYNC. Neither drop nor a count snapshot proves that all
/// outstanding writes have reached memory.
///
/// A receiver keeps the synchronization policy chosen when arming DMA.
/// Even a subtype coercion must preserve that choice through drop.
///
/// ```compile_fail,E0308
/// use core::marker::PhantomData;
/// use wl82_hal::uart::{Rx, RxSync};
///
/// struct Policy<T>(PhantomData<T>);
/// impl<T> RxSync for Policy<T> {
///     fn csync() { unreachable!() }
///     fn with_interrupts_masked<R>(_: impl FnOnce() -> R) -> R { unreachable!() }
/// }
/// fn change(rx: Rx<Policy<fn(&())>>) -> Rx<Policy<fn(&'static ())>> {
///     rx
/// }
/// ```
#[derive(Debug)]
pub struct Rx<S: RxSync> {
    port: Uart1,
    ring: Range<u32>,
    watermark: u32,
    // Keep S invariant. Safe code must not substitute a different RxSync
    // implementation between into_rx and a later restart, capture, or drop.
    sync: PhantomData<(S, *mut S)>,
}

// Byte offsets in the UART register block. CON0, CON1, BAUD, and HRXCNT
// have 16 meaningful bits in the PAC. Preserve the firmware's 32-bit
// bus operations on those aligned words, including for acknowledgements.
#[derive(Clone, Copy)]
#[repr(usize)]
enum Register {
    Control = 0,
    Flow = 4,
    Baud = 8,
    Timeout = 0x10,
    Start = 0x1c,
    End = 0x20,
    Threshold = 0x24,
    Count = 0x28,
}

impl Uart1 {
    /// Consume the PAC claim without touching the device.
    #[must_use]
    pub fn new(port: pac::Uart1) -> Self {
        Self {
            base: port.con0().as_ptr().cast(),
            #[cfg(not(target_arch = "pi32v2"))]
            model: None,
        }
    }

    /// Use a host model with absolute byte addresses and 32-bit bus words.
    #[cfg(not(target_arch = "pi32v2"))]
    #[must_use]
    pub fn simulated(read: fn(usize) -> u32, write: fn(usize, u32)) -> Self {
        Self {
            base: pac::Uart1::ptr().cast_mut(),
            model: Some(Model { read, write }),
        }
    }

    fn read(&self, reg: Register) -> u32 {
        let ptr = self.base.wrapping_add(reg as usize);
        #[cfg(not(target_arch = "pi32v2"))]
        if let Some(model) = &self.model {
            return (model.read)(ptr.addr());
        }
        // SAFETY: Only CON0 and HRXCNT are sampled. The owned UART1
        // block places each on an aligned, readable bus word.
        unsafe { ptr.cast::<u32>().read_volatile() }
    }

    fn write(&mut self, reg: Register, value: u32) {
        let ptr = self.base.wrapping_add(reg as usize);
        #[cfg(not(target_arch = "pi32v2"))]
        if let Some(model) = &self.model {
            return (model.write)(ptr.addr(), value);
        }
        // SAFETY: All destinations are writable, aligned UART1 words.
        // Only Rx programs the ring or writes a DMA-enabling command,
        // using the bounds established by into_rx.
        unsafe { ptr.cast::<u32>().write_volatile(value) }
    }

    /// Disable UART1, clear retained events, and turn off flow control.
    /// Call before routing the pins and selecting the board's clock.
    pub fn prepare(&mut self) {
        self.write(Register::Control, STOP);
        self.write(Register::Flow, 0);
    }

    /// Set BAUD and OTCNT, then start polled RX with interrupts disabled.
    /// The baud rate is the UART clock divided by `4 * (divider + 1)`.
    /// The timeout counts UART clock cycles of silence.
    ///
    /// # Safety
    ///
    /// Prepare the idle UART and configure its pins and clock first.
    /// Supply a nonempty, aligned, DMA-writable bus range with an exclusive
    /// end, a valid nonzero threshold within that range, and working board
    /// synchronization. S must provide the documented CSYNC and interrupt
    /// masking on every call, including restart, capture, and drop.
    /// Reserve the entire ring for this UART, including
    /// across restarts, drop, or a forgotten receiver. Avoid conflicting CPU
    /// access and never reclaim storage until hardware is known quiescent.
    ///
    /// ```compile_fail,E0133
    /// use wl82_hal::uart::{RxSync, Uart1};
    /// fn arm<S: RxSync>(port: Uart1) {
    ///     let _rx = port.into_rx::<S>(383, 60_000, 0x1000..0x1100, 8);
    /// }
    /// ```
    #[must_use]
    pub unsafe fn into_rx<S: RxSync>(
        mut self,
        divider: u16,
        timeout: u32,
        ring: Range<u32>,
        watermark: u32,
    ) -> Rx<S> {
        self.write(Register::Baud, u32::from(divider));
        self.write(Register::Timeout, timeout);
        let mut rx = Rx {
            port: self,
            ring,
            watermark,
            sync: PhantomData,
        };
        rx.restart();
        rx
    }
}

impl<S: RxSync> Rx<S> {
    fn stop(&mut self) {
        self.port.write(Register::Control, STOP);
        S::csync();
    }

    /// Discard the backlog and rewind the same permanently reserved ring.
    pub fn restart(&mut self) {
        self.stop();
        // RXSADR rewinds the cursor. Set both bounds before resetting
        // the counter and clearing stale events. Enable reception last.
        self.port.write(Register::Start, self.ring.start);
        self.port.write(Register::End, self.ring.end);
        self.port.write(Register::Threshold, self.watermark);
        self.port
            .write(Register::Control, CLEAR_RX_TIMEOUT | RDC | DMA);
        S::csync();
        self.port.write(Register::Control, ENABLED);
    }

    /// Latch and acknowledge a pending threshold or timeout event.
    /// Polling RDC without an event can leave the last byte unreported.
    #[must_use]
    pub fn capture(&mut self) -> Option<Batch> {
        const PENDING: u32 = RX_PENDING | TIMEOUT_PENDING;
        if self.port.read(Register::Control) & PENDING == 0 {
            return None;
        }
        S::with_interrupts_masked(|| {
            let flags = self.port.read(Register::Control);
            if flags & PENDING == 0 {
                return None;
            }
            self.port.write(Register::Control, ENABLED | RDC);
            S::csync();
            self.port
                .write(Register::Control, ENABLED | CLEAR_RX_TIMEOUT);
            let word = self.port.read(Register::Count);
            #[allow(
                clippy::cast_possible_truncation,
                reason = "HRXCNT occupies the low half of the bus word."
            )]
            Some(Batch {
                bytes: word as u16,
                watermark: flags & RX_PENDING != 0,
            })
        })
    }
}

impl<S: RxSync> Drop for Rx<S> {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

//! Digital pins for the WL82 GPIO banks.
//!
//! A bank splits once into 16 logical lines. The board decides which lines
//! are bonded out and safe to use, selects their electrical configuration,
//! and serializes updates to the common output latch. Splitting a bank
//! never touches hardware. In particular it preserves bootloader settings.
//!
//! The SDK's [GPIO numbering] assigns 16 indices to each port. The
//! 32-bit register width does not imply that there are 32 pins.
//!
//! [GPIO numbering]: https://github.com/msr002/fw-AC79_AIoT_SDK/blob/e30b1ee375d1f2993fc23bf92c8b99006a6e5f9d/include_lib/driver/cpu/wl82/asm/gpio.h

use core::{convert::Infallible, marker::PhantomData};
use embedded_hal::digital::{ErrorType, InputPin, OutputPin, PinState, StatefulOutputPin};
use wl82_pac as pac;

/// Board policy for updates to a whole port register.
///
/// Run the closure once, excluding other writers for the entire read and
/// write. Restore the previous interrupt mask, including in nested calls.
/// A local mask suffices only if other cores and DMA never write the bank.
pub trait InterruptMask {
    /// Execute one read-modify-write under the board's interrupt mask.
    fn with(update: impl FnOnce());
}

mod private {
    pub trait Sealed {}
}

/// One of the eight GPIO banks in the PAC. Only these banks use this layout.
pub trait Bank: private::Sealed {
    #[doc(hidden)]
    const BASE: *const u8;
}

macro_rules! banks {
    ($($port:ident),+) => {$(
        impl private::Sealed for pac::$port {}
        impl Bank for pac::$port {
            const BASE: *const u8 = Self::ptr();
        }
    )+};
}
banks!(Pa, Pb, Pc, Pd, Pe, Pf, Pg, Ph);

// Copy only the backend for disjoint lines. No pin has a public constructor.
// The device embeds neither a register pointer nor an interrupt callback.
#[derive(Clone, Copy, Debug)]
struct Backend {
    #[cfg(not(target_arch = "pi32v2"))]
    model: Option<Model>,
}

#[cfg(not(target_arch = "pi32v2"))]
#[derive(Clone, Copy, Debug)]
struct Model {
    read: fn(usize) -> u32,
    write: fn(usize, u32),
}

impl Backend {
    #[inline]
    fn read(self, address: *const u8) -> u32 {
        #[cfg(not(target_arch = "pi32v2"))]
        if let Some(model) = self.model {
            return (model.read)(address.addr());
        }
        // SAFETY: Only IN and OUT of a consumed GPIO bank reach this
        // helper. Both are aligned, readable 32-bit registers.
        unsafe { address.cast::<u32>().read_volatile() }
    }

    #[inline]
    fn update<M: InterruptMask>(self, address: *const u8, change: impl FnOnce(u32) -> u32) {
        M::with(|| {
            let next = change(self.read(address));
            #[cfg(not(target_arch = "pi32v2"))]
            if let Some(model) = self.model {
                return (model.write)(address.addr(), next);
            }
            // SAFETY: The sealed bank's first register is the aligned,
            // writable 32-bit OUT latch. The pin supplies a one-bit change
            // and the board serializes access across the entire update.
            unsafe { address.cast_mut().cast::<u32>().write_volatile(next) };
        });
    }

    // Use one masked update for both constant and runtime levels. Sharing
    // this path across pins keeps consecutive clock edges out of line on
    // the FM-1's pi32v2 firmware build.
    fn modify<M: InterruptMask>(self, address: *const u8, clear: u32, set: u32) {
        self.update::<M>(address, |bits| (bits & !clear) | set);
    }

    fn level<M: InterruptMask>(self, address: *const u8, mask: u32, high: bool) {
        if high {
            self.modify::<M>(address, 0, mask);
        } else {
            self.modify::<M>(address, mask, 0);
        }
    }
}

/// An exclusive line with no assigned digital role. Dropping a line
/// leaves it reserved until reset. Pins stay on the core that split the bank.
/// All pins keep the interrupt mask policy chosen when splitting the bank.
///
/// ```compile_fail,E0308
/// use core::marker::PhantomData;
/// use wl82_hal::gpio::{InterruptMask, Output};
/// use wl82_pac::Pa;
///
/// struct Mask<T>(PhantomData<T>);
/// impl<T> InterruptMask for Mask<T> {
///     fn with(_: impl FnOnce()) { unreachable!() }
/// }
/// fn change(pin: Output<Pa, 0, Mask<fn(&())>>) -> Output<Pa, 0, Mask<fn(&'static ())>> {
///     pin
/// }
/// ```
///
/// ```compile_fail,E0277
/// fn require_send<T: Send>() {}
/// fn check<M: wl82_hal::gpio::InterruptMask + Send>() {
///     require_send::<wl82_hal::gpio::Pin<wl82_pac::Pa, 1, M>>();
/// }
/// ```
///
/// ```compile_fail,E0277
/// fn require_sync<T: Sync>() {}
/// fn check<M: wl82_hal::gpio::InterruptMask + Sync>() {
///     require_sync::<wl82_hal::gpio::Pin<wl82_pac::Pa, 1, M>>();
/// }
/// ```
#[derive(Debug)]
pub struct Pin<B, const N: u8, M> {
    backend: Backend,
    // The raw pointer keeps the pin CPU-local and makes M invariant.
    // Subtyping must not switch the mask policy on a split pin.
    _local: PhantomData<(*mut M, B, M)>,
}

impl<B, const N: u8, M> Pin<B, N, M> {
    /// This line's bit in each register of its bank. Combine masks when
    /// the board must change several lines in a single register update.
    #[must_use]
    pub const fn mask(&self) -> u32 {
        1 << N
    }

    /// Read a line already configured as a digital input. No change to
    /// the mux, direction, digital input buffer, or pulls.
    #[must_use]
    pub fn into_existing_input(self) -> Input<B, N, M> {
        Input(self)
    }

    /// Take over an already configured output without a transition.
    /// The board must establish the idle level before enabling the driver.
    #[must_use]
    pub fn into_existing_output(self) -> Output<B, N, M> {
        Output(self)
    }
}

macro_rules! pins {
    ($($name:ident: $n:literal),+) => {
        /// Independently movable pins from one port. Moving a pin assigns
        /// its role exactly once, even if the resulting driver is dropped.
        ///
        /// ```compile_fail,E0382
        /// use wl82_hal::gpio::{InterruptMask, Pins};
        /// fn duplicate<M: InterruptMask>(pins: Pins<wl82_pac::Pa, M>) {
        ///     let data = pins.p4.into_existing_output();
        ///     let again = pins.p4.into_existing_input();
        /// }
        /// ```
        #[derive(Debug)]
        pub struct Pins<B, M> {
            $(
                #[doc = concat!("Logical line ", stringify!($n), ".")]
                pub $name: Pin<B, $n, M>,
            )+
        }

        impl<B: Bank, M: InterruptMask> Pins<B, M> {
            fn split(backend: Backend) -> Self {
                Self {
                    $($name: Pin { backend, _local: PhantomData },)+
                }
            }
        }
    }
}
pins!(
    p0: 0, p1: 1, p2: 2, p3: 3, p4: 4, p5: 5, p6: 6, p7: 7,
    p8: 8, p9: 9, p10: 10, p11: 11, p12: 12, p13: 13, p14: 14, p15: 15
);

impl<B: Bank, M: InterruptMask> Pins<B, M> {
    /// Consume a PAC bank without reading or writing its registers.
    ///
    /// ```compile_fail,E0382
    /// use wl82_hal::gpio::{InterruptMask, Pins};
    /// fn duplicate<M: InterruptMask>(port: wl82_pac::Pc) {
    ///     let first = Pins::<_, M>::new(port);
    ///     let second = Pins::<_, M>::new(port);
    /// }
    /// ```
    #[must_use]
    pub fn new(_bank: B) -> Self {
        Self::split(Backend {
            #[cfg(not(target_arch = "pi32v2"))]
            model: None,
        })
    }

    /// Split a host model instead of a PAC bank. Callbacks receive a
    /// register's absolute byte address and access a single 32-bit word.
    #[cfg(not(target_arch = "pi32v2"))]
    #[must_use]
    pub fn simulated(read: fn(usize) -> u32, write: fn(usize, u32)) -> Self {
        Self::split(Backend {
            model: Some(Model { read, write }),
        })
    }
}

/// Digital input. Samples IN, including when the output latch differs.
///
/// ```compile_fail,E0599
/// use embedded_hal::digital::OutputPin;
/// use wl82_hal::gpio::{Input, InterruptMask};
/// fn drive<M: InterruptMask>(mut pin: Input<wl82_pac::Pb, 5, M>) {
///     pin.set_high().unwrap();
/// }
/// ```
#[derive(Debug)]
pub struct Input<B, const N: u8, M>(Pin<B, N, M>);

impl<B: Bank, const N: u8, M> Input<B, N, M> {
    /// Sample the physical input without changing the port.
    #[must_use]
    pub fn level(&self) -> PinState {
        let bits = self.0.backend.read(B::BASE.wrapping_add(4));
        (bits & self.0.mask() != 0).into()
    }
}

impl<B, const N: u8, M> ErrorType for Input<B, N, M> {
    type Error = Infallible;
}

impl<B: Bank, const N: u8, M> InputPin for Input<B, N, M> {
    fn is_high(&mut self) -> Result<bool, Infallible> {
        Ok(self.level() == PinState::High)
    }
    fn is_low(&mut self) -> Result<bool, Infallible> {
        Ok(self.level() == PinState::Low)
    }
}

/// Digital output. Readback reports OUT, independent of the physical input.
#[derive(Debug)]
pub struct Output<B, const N: u8, M>(Pin<B, N, M>);

impl<B, const N: u8, M> ErrorType for Output<B, N, M> {
    type Error = Infallible;
}

impl<B: Bank, const N: u8, M: InterruptMask> OutputPin for Output<B, N, M> {
    #[inline]
    fn set_low(&mut self) -> Result<(), Infallible> {
        self.0.backend.modify::<M>(B::BASE, self.0.mask(), 0);
        Ok(())
    }

    #[inline]
    fn set_high(&mut self) -> Result<(), Infallible> {
        self.0.backend.modify::<M>(B::BASE, 0, self.0.mask());
        Ok(())
    }

    fn set_state(&mut self, state: PinState) -> Result<(), Infallible> {
        self.0
            .backend
            .level::<M>(B::BASE, self.0.mask(), state.into());
        Ok(())
    }
}

impl<B: Bank, const N: u8, M: InterruptMask> StatefulOutputPin for Output<B, N, M> {
    fn is_set_high(&mut self) -> Result<bool, Infallible> {
        Ok(self.0.backend.read(B::BASE) & self.0.mask() != 0)
    }

    fn is_set_low(&mut self) -> Result<bool, Infallible> {
        Ok(!self.is_set_high()?)
    }

    fn toggle(&mut self) -> Result<(), Infallible> {
        self.0
            .backend
            .update::<M>(B::BASE, |bits| bits ^ self.0.mask());
        Ok(())
    }
}

#[cfg(target_arch = "pi32v2")]
const _: () = assert!(size_of::<Backend>() == 0);

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

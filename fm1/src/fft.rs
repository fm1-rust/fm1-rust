//! The AC791N integer FFT engine. Enable the `fft` feature.
//!
//! Both CPUs share one FFT and vector engine. Claim it once at startup
//! with [`Board::take_fft`]. The handle can move to a worker. Only the
//! owner can launch a job or borrow the words, and timeout permanently
//! reserves the storage for any outstanding transfer.
//!
//! Complex values occupy two signed words, real part first. The forward
//! transform is unscaled. The inverse divides by the largest power of two
//! at most the transform length. Leave headroom for intermediate sums.
//! The [FM-1 measurements] report signed 29-bit outputs and wrapping on
//! overflow. The hardware does not report clipping.
//!
//! The [recorded runs] use separate buffers. The SDK also specifies
//! in-place operation, which the `fft-smoke` example checks on the board.
//! Two schedules await scaling measurements. See [`Plan::complex`] and
//! [`Plan::real`] for the excluded directions.
//!
//! ```no_run
//! use fm1::fft::{Error, Plan, Storage};
//!
//! fn analyze(board: &fm1::Board) -> Result<i32, Error> {
//!     // The spectrum includes DC and Nyquist, so 128 real samples need
//!     // 65 complex output slots. A single impulse gives equal real bins.
//!     static STORAGE: Storage<130> = Storage::new();
//!     let mut fft = board.take_fft(&STORAGE)?;
//!     let plan = Plan::real(128, false).expect("supported length");
//!     fft.words()?[0] = 1 << 16;
//!     fft.run(plan, 10_000)?;
//!     Ok(fft.words()?[0])
//! }
//! ```
//!
//! [FM-1 measurements]: https://github.com/joakimeriksson/fm1-emu/blob/80943d68cb508865701e057a755be468e51d8837/crates/fm1-soc/src/hwdsp.rs#L1-L20
//! [recorded runs]: https://github.com/joakimeriksson/fm1-emu/blob/80943d68cb508865701e057a755be468e51d8837/tests/hwdsp/fm1.txt

mod plan;
pub use plan::Plan;

#[cfg(feature = "fft-probe")]
pub mod probe;

#[cfg(test)]
mod tests;

#[cfg(not(test))]
use crate::registers::{read, write};
use crate::{Board, registers};
use core::{
    cell::UnsafeCell,
    fmt,
    sync::atomic::{AtomicBool, Ordering},
};
#[cfg(test)]
use tests::{read, write};

// The SDK's hwfft_exec_once publishes one internal SRAM descriptor
// through CADR, starts with pending-clear set, and polls CON bit 7.
// https://github.com/GizClaw/fw-AC791N_SDK/blob/eb04f1966cf2b7cbb72cbb54db906bcb293b5a4a/apps/common/jl_math/jl_fft.c#L674-L698
const CON: usize = 0x01ee_0400;
const CADR: usize = 0x01ee_0404;
const ENABLE: u32 = 1;
const CLEAR: u32 = 1 << 6;
const DONE: u32 = 1 << 7;
const START: u32 = (1 << 8) | CLEAR | ENABLE;

/// Failure to claim the FFT engine or complete a transform.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Error {
    /// The FFT and vector engine is already reserved for this boot.
    Claimed,
    /// The descriptor or data lies outside ordinary internal SRAM.
    OutsideSram,
    /// The in-place buffer lacks room for all input and output words.
    TooSmall,
    /// No completion polls were requested. Nothing was launched.
    ZeroBudget,
    /// The engine was active or its previous completion would not clear.
    Busy,
    /// The poll budget expired. Storage remains reserved until reset.
    Timeout,
    /// An earlier job timed out or changed a diagnostic guard. Reset the device.
    Poisoned,
}

/// Static in-place FFT storage, including a four-word DMA descriptor.
///
/// Reserve [`Plan::words`] words for the largest transform you will use.
/// Both the descriptor and the data start on 16-byte boundaries. Place
/// the entire object in ordinary SRAM, outside any reclaimed cache ways.
#[repr(C, align(16))]
pub struct Storage<const WORDS: usize> {
    descriptor: UnsafeCell<[u32; 4]>,
    data: UnsafeCell<[i32; WORDS]>,
}

// SAFETY: The cells are private. Shared references expose only layout
// information. The only route to their contents is through the unique
// Fft handle, which cannot be reclaimed after drop, forget, or timeout.
// Borrowing data and submitting DMA both require exclusive handle access.
unsafe impl<const WORDS: usize> Sync for Storage<WORDS> {}

impl<const WORDS: usize> Storage<WORDS> {
    /// Allocate a zeroed descriptor and sample buffer in a `static`.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            descriptor: UnsafeCell::new([0; 4]),
            data: UnsafeCell::new([0; WORDS]),
        }
    }
}

impl<const WORDS: usize> Default for Storage<WORDS> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const WORDS: usize> fmt::Debug for Storage<WORDS> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Formatting is valid even while the engine owns both cells.
        f.debug_struct("Storage")
            .field("words", &WORDS)
            .finish_non_exhaustive()
    }
}

/// The sole owner of the FFT and vector engine and its DMA storage.
///
/// ```compile_fail,E0499
/// fn launch(fft: &mut fm1::fft::Fft<130>, plan: fm1::fft::Plan) {
///     let words = fft.words().unwrap();
///     fft.run(plan, 1000).unwrap();
///     words[0] = 0;
/// }
/// ```
#[derive(Debug)]
pub struct Fft<const WORDS: usize> {
    storage: &'static Storage<WORDS>,
    poisoned: bool,
}

static CLAIMED: AtomicBool = AtomicBool::new(false);

// The BSP linker script reserves the top 16 KiB of SRAM for retained
// data. Check the entire allocation, including alignment and padding.
fn inside_sram(address: usize, bytes: usize) -> bool {
    address >= 0x01c0_0000 && bytes <= 0x01c7_c000usize.saturating_sub(address)
}

impl Board {
    /// Claim the FFT and vector engine for the rest of this boot.
    /// The claim survives dropping the handle. This never waits for a job.
    ///
    /// # Errors
    ///
    /// Returns [`Error::OutsideSram`] for unsuitable storage, or
    /// [`Error::Claimed`] if an earlier claim succeeded.
    pub fn take_fft<const WORDS: usize>(
        &self,
        storage: &'static Storage<WORDS>,
    ) -> Result<Fft<WORDS>, Error> {
        if cfg!(fm1)
            && !inside_sram(
                core::ptr::from_ref(storage).addr(),
                size_of::<Storage<WORDS>>(),
            )
        {
            return Err(Error::OutsideSram);
        }
        // This flag enforces uniqueness. It never publishes data or
        // transitions back to false, even if the caller loses the handle.
        if CLAIMED.swap(true, Ordering::Relaxed) {
            return Err(Error::Claimed);
        }
        Ok(Fft {
            storage,
            poisoned: false,
        })
    }
}

impl<const WORDS: usize> Fft<WORDS> {
    /// Borrow all sample words for filling or reading between jobs.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Poisoned`] after a diagnostic guard failure or a
    /// timeout, even if the transfer has since completed.
    pub fn words(&mut self) -> Result<&mut [i32], Error> {
        if self.poisoned {
            return Err(Error::Poisoned);
        }
        // SAFETY: Storage::new initializes every i32. All DMA bit patterns
        // are valid i32 values. The exclusive handle borrow precludes any
        // other slice or launch, and run clears the poison flag only after
        // observing a fresh completion and synchronizing the CPU.
        Ok(unsafe { &mut *self.storage.data.get() })
    }

    /// Run one in-place transform. The budget counts completion register
    /// reads, not cycles. A real forward transform maps N samples to
    /// N/2 + 1 complex bins. A real inverse ignores imaginary DC and
    /// Nyquist and writes N samples. Complex jobs read and write N pairs.
    ///
    /// # Errors
    ///
    /// [`Error::Poisoned`] requires a reset after an earlier timeout
    /// or a diagnostic guard failure.
    /// [`Error::TooSmall`], [`Error::ZeroBudget`], and [`Error::Busy`]
    /// leave the data unchanged. [`Error::Timeout`] permanently blocks
    /// all further access with [`Error::Poisoned`].
    pub fn run(&mut self, plan: Plan, poll_budget: u32) -> Result<(), Error> {
        self.run_inner::<0>(plan, poll_budget)
    }

    // Only the board diagnostic reserves guard words around the payload.
    // Four i32 words preserve the 16-byte alignment of the data field.
    fn run_inner<const GUARD: usize>(&mut self, plan: Plan, poll_budget: u32) -> Result<(), Error> {
        const { assert!(GUARD.is_multiple_of(4)) };
        if self.poisoned {
            return Err(Error::Poisoned);
        }
        if plan.words() > WORDS.saturating_sub(GUARD).saturating_sub(GUARD) {
            return Err(Error::TooSmall);
        }
        if poll_budget == 0 {
            return Err(Error::ZeroBudget);
        }

        // Never redirect an active job. A completion retained from boot
        // must clear before the next DONE can return ownership to the CPU.
        if read(CON) & ENABLE != 0 {
            return Err(Error::Busy);
        }
        write(CON, CLEAR);
        if read(CON) & (ENABLE | DONE) != 0 {
            return Err(Error::Busy);
        }

        // The measured real inverse subtracts each endpoint's imaginary
        // part from the opposite endpoint. Both are zero for a real signal.
        if plan.is_real() && plan.is_inverse() {
            let data = &mut self.words()?[GUARD..];
            data[1] = 0;
            data[plan.len()..][1] = 0;
        }

        // Bit 0 of the checked plan selects identical input and output.
        // The four-word descriptor and the largest DMA footprint both fit
        // in the permanently reserved allocation checked at claim time.
        let data = self.storage.data.get().cast::<i32>().wrapping_add(GUARD);
        let address = registers::bus_address(data);
        let descriptor = self.storage.descriptor.get();
        // SAFETY: This exclusive owner has no outstanding job. The cell
        // is an aligned four-word array and never escapes as a reference.
        unsafe { descriptor.write([plan.control(), address, address, 0]) };
        self.poisoned = true;
        #[cfg(fm1)]
        {
            unsafe extern "C" {
                fn fm1_dma_publish(bytes: *const u8, len: u32);
            }
            // SAFETY: The entire static allocation fits in 32-bit SRAM.
            // The opaque BSP shim publishes its address to the compiler
            // and issues CSYNC before the peripheral sees the descriptor.
            unsafe {
                fm1_dma_publish(
                    core::ptr::from_ref(self.storage).cast(),
                    size_of::<Storage<WORDS>>() as u32,
                )
            };
        }
        registers::ssync();
        write(CADR, registers::bus_address(descriptor));
        registers::csync();
        registers::ssync();
        write(CON, START);

        // The FM-1 clears ENABLE on completion. Acknowledge DONE with
        // ENABLE low, so the acknowledgement cannot launch another job.
        for _ in 0..poll_budget {
            if read(CON) & (ENABLE | DONE) == DONE {
                write(CON, CLEAR);
                registers::ssync();
                self.poisoned = false;
                return Ok(());
            }
        }
        Err(Error::Timeout)
    }
}

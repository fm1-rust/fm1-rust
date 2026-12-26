//! WL82 AES-128 forward block encryption. Prepare one key per operation
//! and borrow the engine until all blocks using that key are complete.
//!
//! The board supplies an idle, clocked peripheral and a free-running
//! timebase. The FM-1 block diagnostic verified the port order, the
//! completion and acknowledgement sequence, and one read per result word.
//! No DMA, interrupts, shared lock, or allocation is needed.
//!
//! A timeout leaves the state of the peripheral uncertain. Further calls
//! fail without accessing it. Dropping either handle does not erase the
//! hardware key or return the PAC claim. Reset and key erasure semantics
//! have not been verified.

use core::{marker::PhantomData, num::NonZeroU32};
use wl82_pac as pac;

const KEY_DONE: u32 = 1 << 5;
const ENC_DONE: u32 = 1 << 2;
const DEC_DONE: u32 = 1 << 3;
const MAX_POLLS: usize = 16_384;

/// An unsuccessful operation makes this engine unavailable until reset.
/// Status words are snapshots of CON, never key or block data.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Error {
    /// A completion was pending before the next transaction.
    Stale(u32),
    /// Key preparation exceeded the deadline or poll limit.
    KeyTimeout(u32),
    /// Block encryption exceeded the deadline or poll limit.
    BlockTimeout(u32),
    /// A previous operation failed or was interrupted.
    Faulted,
}

#[derive(Debug)]
enum Backend {
    Hardware(pac::Aes),
    #[cfg(not(target_arch = "pi32v2"))]
    Model {
        read: fn(usize) -> u32,
        write: fn(usize, u32),
    },
}

#[derive(Clone, Copy)]
enum Port {
    Control,
    Key,
    Input,
}

impl Backend {
    fn control(&self) -> u32 {
        match self {
            Self::Hardware(aes) => aes.con().read().bits(),
            #[cfg(not(target_arch = "pi32v2"))]
            Self::Model { read, .. } => read(pac::Aes::ptr().addr()),
        }
    }

    fn write(&mut self, port: Port, word: u32) {
        match self {
            Self::Hardware(aes) => {
                // SAFETY: The unique PAC owner uses aligned 32-bit stores
                // only to the three writable ports. The private caller
                // writes a full key or input before starting its command.
                // No command here accesses application memory.
                unsafe {
                    match port {
                        Port::Control => aes.con().write_with_zero(|w| w.bits(word)),
                        Port::Key => aes.key().write_with_zero(|w| w.bits(word)),
                        Port::Input => aes.datin().write_with_zero(|w| w.bits(word)),
                    };
                }
            }
            #[cfg(not(target_arch = "pi32v2"))]
            Self::Model { write, .. } => {
                let offset = match port {
                    Port::Control => 0,
                    Port::Key => 8,
                    Port::Input => 4,
                };
                write(pac::Aes::ptr().addr().wrapping_add(offset), word);
            }
        }
    }

    // ENCRES3 contains the first four bytes in conventional AES order.
    // Read each result word exactly once, after acknowledging completion.
    fn result(&self) -> [u32; 4] {
        match self {
            Self::Hardware(aes) => [
                aes.encres3().read().bits(),
                aes.encres2().read().bits(),
                aes.encres1().read().bits(),
                aes.encres0().read().bits(),
            ],
            #[cfg(not(target_arch = "pi32v2"))]
            Self::Model { read, .. } => {
                [24, 20, 16, 12].map(|offset| read(pac::Aes::ptr().addr().wrapping_add(offset)))
            }
        }
    }
}

/// CPU-local encryption engine. Each prepared key borrows it exclusively.
///
/// ```compile_fail,E0277
/// fn require_send<T: Send>() {}
/// require_send::<wl82_hal::aes::Aes128>();
/// ```
#[derive(Debug)]
pub struct Aes128 {
    bus: Backend,
    now: fn() -> u32,
    timeout_ticks: NonZeroU32,
    faulted: bool,
    _local: PhantomData<*mut ()>,
}

/// One prepared AES-128 key. The driver retains no software key schedule.
///
/// ```compile_fail,E0499
/// fn change_key(aes: &mut wl82_hal::aes::Aes128) {
///     let mut first = aes.prepare(&[1; 16]).unwrap();
///     let second = aes.prepare(&[2; 16]).unwrap();
///     let _ = first.encrypt(&[0; 16]);
/// }
/// ```
#[derive(Debug)]
pub struct Prepared<'a>(&'a mut Aes128);

impl Aes128 {
    /// Take the peripheral without touching its registers. Supply a
    /// wrapping, increasing tick counter and a per-command timeout in
    /// those units. Keep both clocks running. Each poll must return.
    /// The extra 16,384-poll limit bounds a stopped timebase.
    #[must_use]
    pub fn new(aes: pac::Aes, now: fn() -> u32, timeout_ticks: NonZeroU32) -> Self {
        Self::with_backend(Backend::Hardware(aes), now, timeout_ticks)
    }

    /// Run the same driver against a host model of 32-bit register
    /// accesses at absolute byte addresses. Absent on the WL82.
    #[cfg(not(target_arch = "pi32v2"))]
    #[must_use]
    pub fn simulated(
        read: fn(usize) -> u32,
        write: fn(usize, u32),
        now: fn() -> u32,
        timeout_ticks: NonZeroU32,
    ) -> Self {
        Self::with_backend(Backend::Model { read, write }, now, timeout_ticks)
    }

    fn with_backend(bus: Backend, now: fn() -> u32, timeout_ticks: NonZeroU32) -> Self {
        Self {
            bus,
            now,
            timeout_ticks,
            faulted: false,
            _local: PhantomData,
        }
    }

    /// Load a conventional 16-byte AES key and wait for preparation.
    ///
    /// # Errors
    /// Returns an error on stale status, timeout, or a prior fault.
    pub fn prepare(&mut self, key: &[u8; 16]) -> Result<Prepared<'_>, Error> {
        self.load(Port::Key, key)?;
        // Select 128 bits separately from starting key preparation, as
        // in the stock register sequence documented in the PAC.
        self.bus
            .write(Port::Control, self.bus.control() & !(1 << 6));
        self.command(1 << 4, KEY_DONE, 1 << 13, Error::KeyTimeout)?;
        self.faulted = false;
        Ok(Prepared(self))
    }

    fn load(&mut self, port: Port, bytes: &[u8; 16]) -> Result<(), Error> {
        if self.faulted {
            return Err(Error::Faulted);
        }
        // Keep the engine quarantined until the entire operation succeeds,
        // including if the caller's clock panics after a partial write.
        self.faulted = true;
        let status = self.bus.control();
        if status & (KEY_DONE | ENC_DONE | DEC_DONE) != 0 {
            return Err(Error::Stale(status));
        }
        // The four words stream through one port, most significant first.
        // Conversion from bytes imposes no alignment requirement on callers.
        for &word in bytes.as_chunks::<4>().0 {
            self.bus.write(port, u32::from_be_bytes(word));
        }
        Ok(())
    }

    fn command(
        &mut self,
        start: u32,
        done: u32,
        ack: u32,
        timeout: fn(u32) -> Error,
    ) -> Result<(), Error> {
        let con = self.bus.control();
        let begin = (self.now)();
        self.bus.write(Port::Control, con | start);
        let mut status = 0;
        for _ in 0..MAX_POLLS {
            status = self.bus.control();
            if (self.now)().wrapping_sub(begin) >= self.timeout_ticks.get() {
                break;
            }
            if status & done != 0 {
                self.bus.write(Port::Control, self.bus.control() | ack);
                return Ok(());
            }
        }
        Err(timeout(status))
    }
}

impl Prepared<'_> {
    /// Encrypt one 16-byte block with the current key, in AES byte order.
    ///
    /// # Errors
    /// On stale status, timeout, or a prior fault, returns no output.
    /// A failed handle and its parent both stay faulted until reset.
    pub fn encrypt(&mut self, input: &[u8; 16]) -> Result<[u8; 16], Error> {
        let engine = &mut *self.0;
        engine.load(Port::Input, input)?;
        engine.command(1, ENC_DONE, 1 << 12, Error::BlockTimeout)?;
        let mut output = [0; 16];
        for (dst, word) in output
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(engine.bus.result())
        {
            *dst = word.to_be_bytes();
        }
        engine.faulted = false;
        Ok(output)
    }
}

#[cfg(test)]
mod tests;

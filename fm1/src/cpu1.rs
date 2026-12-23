//! CPU1 boot and shutdown for a fixed, statically linked SRAM worker.
//!
//! The `cpu1-probe` feature builds the native bootstrap. Using it requires
//! one application definition of `fm1_cpu1_probe_word` with the C ABI.
//! See the CPU1 boot probe example for a one-shot entry and the watchdog
//! example for a worker that stays live. No borrowed data crosses this API.

#[cfg(any(fm1, kani))]
mod boot;
#[cfg(any(fm1, kani))]
mod limits;

#[cfg(fm1)]
#[link(name = "fm1_cpu1_probe", kind = "static")]
unsafe extern "C" {
    fn fm1_cpu1_audio_ready(reply: u32);
    fn fm1_cpu1_publish_and_park(reply: u32) -> !;
}

/// Native boot protocol status. The discriminants match the diagnostic LEDs and logs.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u32)]
#[non_exhaustive]
pub enum BootStatus {
    /// CPU0 stopped polling without observing a reply. CPU1 may still have run.
    Timeout = 0,
    /// The execution context and challenge response were verified.
    Passed = 1,
    /// The reported execution context did not match the linked stacks.
    WrongContext = 2,
    /// The computed response was wrong or changed.
    WrongReply = 3,
    /// A hardware exception, stack fault, or worker failure was observed.
    Fault = 4,
    /// Host build without CPU1.
    Unavailable = 5,
    /// Cache RAM is claimed or its original mapping could not be restored.
    CacheRamInUse = 6,
}

/// Compute the ROM worker's response to the BSP challenge.
#[inline(always)]
#[must_use]
pub const fn response(challenge: u32) -> u32 {
    challenge.rotate_left(7) ^ 0x000a_c791
}

/// Run the one-shot probe. CPU1 is held again before returning.
///
/// # Safety
/// On the FM-1 call once on CPU0 after the probe reset prefix held CPU1
/// and the CRT initialized RAM, with interrupts masked and before TIMER4
/// or board startup. Do not combine with [`start`] or [`start_with_timers`].
/// The SRAM entry must have signature `extern "C" fn(u32) -> u32`,
/// return [`response`], fit the reserved stacks, and access only storage
/// assigned to the probe.
#[must_use]
pub unsafe fn probe() -> BootStatus {
    #[cfg(fm1)]
    // SAFETY: the caller establishes the exclusive one-shot boot context.
    return unsafe { boot::run(0) };
    #[cfg(not(fm1))]
    BootStatus::Unavailable
}

/// Release the linked persistent worker. Only [`BootStatus::Passed`] leaves it running.
///
/// For a worker that must start after board setup, use [`start_with_timers`].
///
/// # Safety
/// Meet the same startup conditions as [`probe`]. The nonreturning C ABI
/// entry must take the original `u32` challenge and call [`ready`] once.
/// The worker must keep interrupts masked, fit its linked stacks, obey
/// the board's flash and cache restrictions, and use a synchronized handoff
/// for all shared data. No warm restart is supported.
///
/// CPU0 can hold the worker at any instruction during startup, even after
/// [`ready`] returns. The worker must tolerate this without leaving CPU0
/// waiting for a lock or a cleanup action. Keep worker storage reserved
/// until reset. A failed launch or shutdown does not return ownership of
/// buffers or locks held by CPU1.
#[must_use]
pub unsafe fn start() -> BootStatus {
    #[cfg(fm1)]
    // SAFETY: the caller supplies the persistent worker and early boot contract.
    return unsafe { boot::run(1) };
    #[cfg(not(fm1))]
    BootStatus::Unavailable
}

/// Release the persistent worker during CPU0 initialization after [`crate::Board::take`].
///
/// The board already runs TIMER4 at 24 MHz. Borrow the timers for the
/// handshake, then move them into the application as usual. The counter
/// keeps running even if the handshake fails.
///
/// Finish radio calibration first. Start the worker before streaming audio.
/// An outstanding cache RAM claim, including a failed rollback, returns
/// [`BootStatus::CacheRamInUse`] without releasing CPU1.
///
/// # Safety
/// On the FM-1, call once on CPU0 with interrupts masked since reset.
/// The probe reset prefix must have held CPU1 before the CRT initialized
/// RAM. CPU1 must remain held until this call. Keep TIMER4 running.
/// Retain exclusive access to the debug registers, exception vector, and
/// SOFT6 boot slot. No flash transaction may be active.
///
/// Meet the worker, stack, storage, and synchronization requirements of
/// [`start`]. The worker must tolerate a hold at any instruction during
/// startup. Never combine launch paths or retry, even after a failure.
#[must_use]
pub unsafe fn start_with_timers(_timers: &crate::time::Timers) -> BootStatus {
    // Keep the cache claim until CPU1 is held again or LIVE_REPLY protects
    // the running worker. Borrowing the handle proves the board started
    // TIMER4. Both launch paths read its count register directly.
    let Some(_cache) = crate::cache_ram::CacheRamPort::take() else {
        return BootStatus::CacheRamInUse;
    };
    #[cfg(fm1)]
    // SAFETY: The caller supplies the masked boot context and worker.
    // The board owns TIMER4 and the cache claim excludes a RAM mapping.
    return unsafe { boot::launch(boot::Mode::BoardWorker) };
    #[cfg(not(fm1))]
    BootStatus::Unavailable
}

/// Acknowledge startup from the fixed worker entry.
///
/// This sends a reply to CPU0. CPU0 can still time out or reject the
/// launch. For work that depends on successful startup, wait for a
/// separate command that CPU0 publishes after [`BootStatus::Passed`].
///
/// # Safety
/// Call exactly once on CPU1 after the BSP has verified the execution
/// context. Pass the original challenge and remain in the worker afterwards.
#[inline(always)]
pub unsafe fn ready(challenge: u32) {
    #[cfg(fm1)]
    // SAFETY: the caller owns the worker's single readiness publication.
    unsafe {
        fm1_cpu1_audio_ready(response(challenge))
    };
    #[cfg(not(fm1))]
    let _ = challenge;
}

/// Publish a terminal worker failure and park CPU1 until CPU0 holds it.
///
/// Use this on the worker's panic path. After startup, CPU0 observes the
/// changed reply through [`healthy`]. On a host this spins indefinitely.
///
/// # Safety
/// Call only from the BSP's CPU1 worker with interrupts masked. Leave any
/// objects owned by the worker reserved until reset. The caller must be able
/// to stop here without leaving CPU0 waiting for a lock or a flash operation.
#[inline(always)]
pub unsafe fn fault_and_park() -> ! {
    #[cfg(fm1)]
    // SAFETY: the fixed worker is the sole writer of the reply. This SRAM
    // entry uses the same publication barrier and park loop as exceptions.
    unsafe {
        fm1_cpu1_publish_and_park(BootStatus::Fault as u32)
    }
    #[cfg(not(fm1))]
    loop {
        core::hint::spin_loop();
    }
}

/// Check the live reply and hardware fault state from CPU0. This does not
/// detect stalled application code. Returns false off CPU0 and on hosts.
#[must_use]
pub fn healthy() -> bool {
    #[cfg(fm1)]
    return crate::cpu0::on_cpu0() && boot::healthy();
    #[cfg(not(fm1))]
    false
}

/// Permanently hold the peer and restore the exception vector.
///
/// # Safety
/// CPU0 must own shutdown and be outside boot and flash transactions.
/// The worker must tolerate being stopped at any instruction. Never reclaim
/// objects, locks, or buffers still owned by CPU1.
pub unsafe fn stop() {
    #[cfg(fm1)]
    // SAFETY: caller owns terminal shutdown and retains the worker's storage.
    unsafe {
        boot::stop()
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn challenge_and_host_status() {
        assert_eq!(response(0x0123_4567), 0x91a8_7411);
        // SAFETY: The host has no worker, register accesses, or boot state.
        unsafe {
            assert_eq!(probe(), BootStatus::Unavailable);
            assert_eq!(start(), BootStatus::Unavailable);
            stop();
        }
        assert!(!healthy());
    }
}

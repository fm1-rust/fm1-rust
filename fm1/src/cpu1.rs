//! CPU1 boot and shutdown for a fixed, statically linked SRAM worker.
//!
//! The `cpu1-probe` feature builds the native bootstrap. Using it requires
//! one application definition of `fm1_cpu1_probe_word` with the C ABI.
//! See the CPU1 boot probe example for a one-shot entry and the watchdog
//! example for a worker that stays live. No borrowed data crosses this API.

#[cfg(fm1)]
#[link(name = "fm1_cpu1_probe", kind = "static")]
unsafe extern "C" {
    fn fm1_cpu1_probe_run(persistent: u32) -> u32;
    fn fm1_cpu1_probe_healthy() -> u32;
    fn fm1_cpu1_probe_stop();
    fn fm1_cpu1_audio_ready(reply: u32);
    fn fm1_cpu1_publish_and_park(reply: u32) -> !;
}

/// Native boot protocol status. The discriminants match the diagnostic LEDs and logs.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u32)]
#[non_exhaustive]
pub enum BootStatus {
    /// The peer did not reply before the deadline.
    Timeout = 0,
    /// The execution context and challenge response were verified.
    Passed = 1,
    /// The reported execution context did not match the linked stacks.
    WrongContext = 2,
    /// The computed response was wrong or changed.
    WrongReply = 3,
    /// A hardware exception, stack fault, or worker failure was observed.
    Fault = 4,
    /// Host build or unknown native status.
    Unavailable = 5,
}

#[cfg(any(fm1, test))]
fn status(code: u32) -> BootStatus {
    match code {
        0 => BootStatus::Timeout,
        1 => BootStatus::Passed,
        2 => BootStatus::WrongContext,
        3 => BootStatus::WrongReply,
        4 => BootStatus::Fault,
        _ => BootStatus::Unavailable,
    }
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
/// or board startup. Do not combine with [`start`]. The SRAM entry must
/// have signature `extern "C" fn(u32) -> u32`, return [`response`], fit
/// the reserved stacks, and access only storage assigned to the probe.
#[must_use]
pub unsafe fn probe() -> BootStatus {
    #[cfg(fm1)]
    // SAFETY: the caller establishes the exclusive one-shot boot context.
    return status(unsafe { fm1_cpu1_probe_run(0) });
    #[cfg(not(fm1))]
    BootStatus::Unavailable
}

/// Release the linked persistent worker. Only [`BootStatus::Passed`] leaves it running.
///
/// # Safety
/// Meet the same startup conditions as [`probe`], using a nonreturning
/// `extern "C" fn(u32) -> !` entry that calls [`ready`] once instead of
/// returning the response. The worker must keep interrupts masked, fit its
/// linked stacks, obey the board's flash and cache restrictions, and use a
/// synchronized handoff for all shared data. Its storage must remain reserved
/// even on failed startup or shutdown. No warm restart is supported.
#[must_use]
pub unsafe fn start() -> BootStatus {
    #[cfg(fm1)]
    // SAFETY: the caller supplies the persistent worker and early boot contract.
    return status(unsafe { fm1_cpu1_probe_run(1) });
    #[cfg(not(fm1))]
    BootStatus::Unavailable
}

/// Acknowledge startup from the fixed worker entry.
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
    // SAFETY: CPU0 only reads the BSP-owned status through the native probe.
    return crate::cpu0::on_cpu0() && unsafe { fm1_cpu1_probe_healthy() != 0 };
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
        fm1_cpu1_probe_stop()
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_status_and_challenge_words() {
        assert_eq!(response(0x0123_4567), 0x91a8_7411);
        for code in 0..=4 {
            assert_eq!(status(code) as u32, code);
        }
        assert_eq!(status(u32::MAX), BootStatus::Unavailable);
        assert!(!healthy());
    }
}

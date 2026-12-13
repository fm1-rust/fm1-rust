//! Optional stack watermark measurements for the current core.
//!
//! Include `fm1-stack-watermark.x` after the final stack layout to enable
//! startup paint. The linker must reserve the whole range of each stack
//! exclusively. A custom CPU0 layout must define `__fm1_cpu0_stack_floor`.
//! This measures writes, not the lowest stack pointer. Skipped slots and
//! matching data can overestimate the margin. Keep hardware bounds enabled.

/// Contiguous bytes of startup paint remaining at each stack's lower end.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Watermarks {
    /// User stack on the executing core.
    pub user_free: u32,
    /// Supervisor stack on the executing core.
    pub supervisor_free: u32,
}

/// Scan the executing core's stacks. Returns `None` on a host.
///
/// Requires `fm1-stack-watermark.x` at final link. The scan is linear in
/// the remaining paint. Sample outside the audio deadline. Interrupts can
/// change the supervisor stack between samples.
#[must_use]
pub fn watermarks() -> Option<Watermarks> {
    #[cfg(fm1)]
    {
        unsafe extern "C" {
            // Assembly selects only this core's linker-bounded stack ranges.
            safe fn fm1_user_stack_free() -> u32;
            safe fn fm1_supervisor_stack_free() -> u32;
        }
        Some(Watermarks {
            user_free: fm1_user_stack_free(),
            supervisor_free: fm1_supervisor_stack_free(),
        })
    }
    #[cfg(not(fm1))]
    None
}

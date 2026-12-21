//! USB0 owns its endpoint arenas for the lifetime of this firmware. A separate
//! WL82 copy engine transfers fixed-size payloads and guards through private staging.
use super::{controller as hw, controller::Endpoint};
use crate::{
    dma::{Budget, Decision},
    registers::{bus_address, read, write},
    time::{Timers, cycles},
};
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering, compiler_fence};

const CON: usize = 0x41300;
const TASK_ADDRESS: usize = 0x41304;
const DONE: u32 = 1 << 7;
const ERROR: u32 = 1 << 5;
// Payload copies always cover a full packet and its wire CRC.
pub(super) const BLOCK: usize = 68;
const GUARD_BYTES: usize = size_of_val(&hw::RX_GUARD);
#[cfg(feature = "usb-audio-capture")]
const STAGE_BYTES: usize = super::capture::MAX_BYTES;
#[cfg(not(feature = "usb-audio-capture"))]
const STAGE_BYTES: usize = BLOCK;
const _: () = assert!(STAGE_BYTES >= BLOCK);
const GUARD: [u8; BLOCK] = {
    let mut g = [0; BLOCK];
    let mut i = 0;
    let mut byte = 0u8;
    while i < BLOCK {
        g[i] = byte ^ 0xa5;
        byte = byte.wrapping_add(29);
        i += 1;
    }
    g
};

#[repr(C, align(32))]
struct Aligned<T>(T);
// USB0 is never given either private address. Both outlive a failed job.
static mut STAGE: Aligned<[u8; STAGE_BYTES]> = Aligned([0; STAGE_BYTES]);
static mut TASK: Aligned<[u32; 8]> = Aligned([0; 8]);
static FAULT: FaultLatch = FaultLatch::new();
static SEEDED: AtomicBool = AtomicBool::new(false);

/// Reason USB0's copy engine was quarantined.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum CopyFaultKind {
    /// The engine reported a bus error.
    BusError,
    /// Clearing the previous completion failed.
    CompletionStuck,
    /// No completion before the deadline.
    Timeout,
    /// The startup calibration pattern did not round trip.
    Calibration,
    /// A byte in the EP0 receive guard changed.
    ControlGuard,
    /// A byte in the EP1 OUT receive guard changed.
    OutGuard,
}

impl CopyFaultKind {
    const ALL: [Self; 6] = [
        Self::BusError,
        Self::CompletionStuck,
        Self::Timeout,
        Self::Calibration,
        Self::ControlGuard,
        Self::OutGuard,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::BusError => "copy bus error",
            Self::CompletionStuck => "copy completion stuck",
            Self::Timeout => "copy timeout",
            Self::Calibration => "copy calibration",
            Self::ControlGuard => "EP0 copy guard",
            Self::OutGuard => "EP1 copy guard",
        }
    }
}

/// The first terminal USB copy fault since startup.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CopyFault {
    /// Failure observed by the driver.
    pub kind: CopyFaultKind,
    /// Original CON register for engine failures, calibration pattern for
    /// calibration failures, or the first changed byte offset for a guard.
    pub value: u32,
}

impl core::fmt::Display for CopyFault {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "USB0 {} {:#x}", self.kind.label(), self.value)
    }
}

// Claim before detaching, then publish both fields after the bus fence.
// A panic handler may inspect the snapshot without borrowing the device.
struct FaultLatch {
    poisoned: AtomicBool,
    kind: AtomicU32,
    value: AtomicU32,
}

impl FaultLatch {
    const fn new() -> Self {
        Self {
            poisoned: AtomicBool::new(false),
            kind: AtomicU32::new(u32::MAX),
            value: AtomicU32::new(0),
        }
    }

    fn report(&self, fault: CopyFault, detach: impl FnOnce()) {
        let first = !self.poisoned.swap(true, Ordering::AcqRel);
        detach();
        if first {
            self.value.store(fault.value, Ordering::Relaxed);
            self.kind.store(fault.kind as u32, Ordering::Release);
        }
    }

    fn get(&self) -> Option<CopyFault> {
        let index = self.kind.load(Ordering::Acquire);
        let kind = *CopyFaultKind::ALL.get(index as usize)?;
        Some(CopyFault {
            kind,
            value: self.value.load(Ordering::Relaxed),
        })
    }
}

/// Read the first terminal fault, published after USB detach and before panic.
/// This never clears quarantine. The record is lost on reset.
#[must_use]
pub fn copy_fault() -> Option<CopyFault> {
    FAULT.get()
}

/// One observation of the copy engine after USB detach.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CopyStatus {
    /// Unmodified DMA CON register for diagnostics.
    pub control: u32,
    /// DONE was set with no ERROR and the receive barrier has executed.
    /// The storage stays quarantined until reset.
    pub completed: bool,
}

impl CopyStatus {
    fn observe(control: u32) -> Self {
        let completed = control & (DONE | ERROR) == DONE;
        if completed {
            acquire_copy();
        }
        Self { control, completed }
    }
}

fn acquire_copy() {
    hw::sync_rx();
    compiler_fence(Ordering::SeqCst);
}

/// Sample the live DMA CON register on CPU0 after a reported copy fault.
/// A late completion can change it. Sampling never clears the register
/// or restarts the engine. Preserve the DMA contract through any reset.
#[must_use]
pub fn copy_fault_status() -> Option<CopyStatus> {
    if !crate::cpu0::on_cpu0() {
        return None;
    }
    copy_fault()?;
    Some(CopyStatus::observe(read(CON)))
}

#[derive(Clone, Copy)]
enum Area {
    Endpoint(Endpoint),
    #[cfg(feature = "usb-audio-capture")]
    Capture,
    ControlGuard,
    OutGuard,
}
impl Area {
    fn count(self) -> u32 {
        let n = match self {
            Self::Endpoint(_) => BLOCK,
            #[cfg(feature = "usb-audio-capture")]
            Self::Capture => super::capture::MAX_BYTES,
            Self::ControlGuard | Self::OutGuard => GUARD_BYTES,
        };
        u32::try_from(n).expect("fixed hardware bounds")
    }
    fn ptr(self) -> *mut u8 {
        match self {
            Self::Endpoint(e) => e.address(),
            #[cfg(feature = "usb-audio-capture")]
            Self::Capture => hw::capture_address(),
            // Both arena pointers have allocation-wide provenance. The layout
            // reserves 16 accessible bytes from offset 2048 in both normal
            // and stress builds. The mode latch excludes direct users.
            Self::ControlGuard => Endpoint::Control.address().wrapping_add(hw::RX_DMA_BYTES),
            Self::OutGuard => Endpoint::Out.address().wrapping_add(hw::RX_DMA_BYTES),
        }
    }
}

#[derive(Debug)]
pub(super) struct Engine(());
impl Engine {
    /// # Safety
    /// The owner must supply the engine exclusivity, bounded USB and copy
    /// accesses, ordering and retirement required by into_midi_with_dma_copy.
    pub(super) unsafe fn new() -> Self {
        Self(())
    }

    // A panic may be caught, and a safe caller may drop or forget the device.
    // Check the sticky fault before touching either private DMA allocation.
    fn idle(&mut self) {
        if FAULT.poisoned.load(Ordering::Acquire) {
            quarantined();
        }
        let status = read(CON);
        if status & ERROR != 0 {
            fault(CopyFaultKind::BusError, status);
        }
        if status & DONE != 0 {
            write(CON, (status & !2) | 0x40);
            hw::sync_tx();
            let cleared = read(CON);
            if cleared & (ERROR | DONE) != 0 {
                fault(CopyFaultKind::CompletionStuck, cleared);
            }
        }
    }

    // The private caller checked idle() before touching STAGE. Both addresses
    // are selected here from dedicated permanent allocations. Each supports a
    // complete transfer for its area, even for a zero-length reply. No USB or MIDI data
    // can contribute a descriptor word.
    fn copy(&mut self, area: Area, to_device: bool) {
        let device = bus_address(area.ptr());
        let stage = bus_address(&raw mut STAGE);
        let (src, dst) = if to_device {
            (stage, device)
        } else {
            (device, stage)
        };
        let desc = [area.count(), src, 0, dst, 0, 0, 0, 0];
        // SAFETY: the constructor establishes one idle engine at entry; each
        // successful previous job retired before returning. TASK is exclusively
        // owned at this point, aligned and large enough for all eight words.
        unsafe { (&raw mut TASK).cast::<[u32; 8]>().write_volatile(desc) };
        compiler_fence(Ordering::SeqCst);
        hw::sync_tx();
        write(TASK_ADDRESS, bus_address(&raw const TASK));
        write(CON, read(CON) | 0x103);
        hw::sync_tx();
        let budget = Budget::new(cycles(), Timers::CRYSTAL_HZ / 500);
        loop {
            // Keep the exact word that decided the outcome. A second read
            // for diagnostics could report a later completion instead.
            let mut control = 0;
            let decision = budget.poll(cycles(), || {
                control = read(CON);
                if control & ERROR != 0 {
                    return Err(CopyFaultKind::BusError);
                }
                Ok(control & DONE != 0)
            });
            match decision {
                Err(kind) => fault(kind, control),
                Ok(Decision::Complete) => break,
                Ok(Decision::Expired) => fault(CopyFaultKind::Timeout, control),
                Ok(Decision::Pending) => {}
            }
        }
        acquire_copy();
    }

    fn store(&mut self, area: Area, data: [u8; BLOCK]) {
        self.idle();
        // SAFETY: private STAGE is initialized and CPU-owned between jobs.
        // No USB register points to it. We publish only after this store.
        unsafe { (&raw mut STAGE).cast::<[u8; BLOCK]>().write_volatile(data) };
        self.copy(area, true);
    }
    fn load(&mut self, area: Area) -> [u8; BLOCK] {
        self.idle();
        self.copy(area, false);
        // SAFETY: fresh DONE and SSYNC retire this fixed-size job under the
        // constructor's contract. No other task or endpoint can touch STAGE.
        // Every possible copied bit pattern is a valid initialized byte.
        unsafe { (&raw const STAGE).cast::<[u8; BLOCK]>().read_volatile() }
    }

    pub(super) fn start(&mut self) {
        for pattern in [0x3c, 0xa5] {
            let data = GUARD.map(|byte| byte ^ pattern);
            // The IN arena is device-only even during reactivation. USB0 may
            // still fetch there; its accesses are read-only and bounded.
            let calibration = Area::Endpoint(Endpoint::In);
            self.store(calibration, data);
            self.idle();
            // SAFETY: the preceding job retired and STAGE is private. A stale
            // result cannot pass the comparison against this inverted pattern.
            unsafe {
                (&raw mut STAGE)
                    .cast::<[u8; BLOCK]>()
                    .write_volatile(data.map(|b| !b))
            };
            if self.load(calibration) != data {
                fault(CopyFaultKind::Calibration, pattern.into());
            }
        }
        if !SEEDED.load(Ordering::Relaxed) {
            for guard in [Area::ControlGuard, Area::OutGuard] {
                self.store(guard, GUARD);
            }
            SEEDED.store(true, Ordering::Relaxed);
        }
        self.guards();
    }
    pub(super) fn guards(&mut self) {
        for (area, why) in [
            (Area::ControlGuard, CopyFaultKind::ControlGuard),
            (Area::OutGuard, CopyFaultKind::OutGuard),
        ] {
            let got = self.load(area);
            if let Some(i) = GUARD[..GUARD_BYTES]
                .iter()
                .zip(got)
                .position(|(&a, b)| a != b)
            {
                fault(why, u32::try_from(i).expect("16-byte guard"));
            }
        }
    }
    pub(super) fn publish(&mut self, ep: Endpoint, bytes: &[u8]) {
        let mut packet = [0; BLOCK];
        packet[..bytes.len()].copy_from_slice(bytes);
        self.store(Area::Endpoint(ep), packet);
    }

    #[cfg(feature = "usb-audio-capture")]
    pub(super) fn publish_capture(&mut self, bytes: &[u8; super::capture::MAX_BYTES]) {
        self.idle();
        // SAFETY: STAGE is private, aligned and sized for the entire audio
        // packet. The preceding job has retired before the CPU writes here.
        unsafe {
            (&raw mut STAGE)
                .cast::<[u8; super::capture::MAX_BYTES]>()
                .write_volatile(*bytes)
        };
        self.copy(Area::Capture, true);
    }

    // A USB writer may overwrite a packet during the bus copy. Treat the
    // private bytes as untrusted. CRC detects some tears and is never used
    // to prove ownership. Try once more if the trailer did not match.
    pub(super) fn packet(&mut self, ep: Endpoint, count: usize) -> ([u8; BLOCK], bool) {
        debug_assert!(count <= hw::MAX_PACKET);
        let data = self.load(Area::Endpoint(ep));
        if valid_crc(&data, count) {
            return (data, true);
        }
        let data = self.load(Area::Endpoint(ep));
        let valid = valid_crc(&data, count);
        (data, valid)
    }
}
fn valid_crc(data: &[u8; BLOCK], count: usize) -> bool {
    data.split_at_checked(count)
        .is_some_and(|(payload, trailer)| {
            trailer.starts_with(&crate::checksum::USB.checksum(payload).to_le_bytes())
        })
}
#[cold]
#[allow(
    clippy::panic,
    reason = "Release no storage to Rust after an uncertain DMA completion."
)]
fn fault(kind: CopyFaultKind, value: u32) -> ! {
    let report = CopyFault { kind, value };
    FAULT.report(report, detach);
    panic!("{report}");
}
fn detach() {
    hw::detach();
    hw::sync_tx();
}
#[cold]
#[allow(
    clippy::panic,
    reason = "An earlier uncertain DMA completion is terminal."
)]
fn quarantined() -> ! {
    detach();
    panic!("USB0 copy engine quarantined 0x0");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn late_completion_requires_done_without_error() {
        for (flags, completed) in [
            (0, false),
            (ERROR, false),
            (DONE | ERROR, false),
            (DONE, true),
        ] {
            let control = flags | 0x103;
            assert_eq!(
                CopyStatus::observe(control),
                CopyStatus { control, completed }
            );
        }
        assert_eq!(copy_fault_status(), None);
    }

    #[test]
    fn first_fault_survives_reentry_and_is_visible_only_after_detach() {
        for kind in CopyFaultKind::ALL {
            let latch = FaultLatch::new();
            let first = CopyFault {
                kind,
                value: u32::MAX,
            };
            latch.report(first, || {
                assert!(latch.poisoned.load(Ordering::Acquire));
                assert_eq!(latch.get(), None);
                latch.report(
                    CopyFault {
                        kind: CopyFaultKind::Timeout,
                        value: 0,
                    },
                    || {},
                );
            });
            assert_eq!(latch.get(), Some(first));
            latch.report(CopyFault { kind, value: 1 }, || {});
            assert_eq!(latch.get(), Some(first));
        }
    }

    #[test]
    fn a_torn_setup_fails_the_wire_crc_check() {
        // Fresh SETUP from the black FM-1 EPH3 run, token e33a.
        let mut packet = [0u8; BLOCK];
        packet[..10].copy_from_slice(&[0x40, 0x7d, 0xc4, 0x5b, 0x3a, 0xe3, 0, 0, 0x9e, 0xa4]);
        assert!(valid_crc(&packet, 8));
        packet[8..10].fill(0xa5);
        assert!(!valid_crc(&packet, 8));
        // A legal empty USB data packet has a zero wire CRC.
        assert!(valid_crc(&[0; BLOCK], 0));
        // A short or missing trailer must fail without indexing past the block.
        for count in [BLOCK - 1, BLOCK, usize::MAX] {
            assert!(!valid_crc(&packet, count));
        }
    }
}

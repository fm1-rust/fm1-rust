//! CPU0 records one stack trial per software reset. The linker reserves the
//! journal, sample, and arena outside Rust allocations and below the mailbox.
//! Only trial.S runs on the disposable stack. Retained data never supplies
//! an unchecked address, length, or branch target.

use core::{
    marker::PhantomData,
    mem::{MaybeUninit, offset_of},
    ptr, slice,
};
use fm1::cpu1::BootStatus;

pub(super) const N: u32 = 13;
pub(super) const TOTAL: u32 = 4 * N;
const MAGIC: u32 = 0x5354_4b36;
const READY: u32 = 0x917c_43ac;
const ARMED: u32 = 0x43be_908f;
const JOURNAL: usize = 0x01c7_c000;
const SAMPLE: usize = 0x01c7_d600;
const ARENA: u32 = 0x01c7_d800;
const FLOOR: u32 = 0x01c7_f200;
const TOP: u32 = 0x01c7_f300;
const ARENA_END: u32 = 0x01c7_f800;
const WRITTEN: u32 = 0x1357_9bdf;
const RETURNED: u32 = 1;
const VECTOR: u32 = 2;
const EVIDENCE: u32 = 0;
const MISSED: u32 = 1;
const LOST: u32 = 2;

// trial.S starts 16 bytes above the floor, subtracts a split frame, then
// pushes r12 through r4. This is the lowest address reached by any trial.
const LOW: u32 = FLOOR + 16 - (4096 + 2316) - 9 * 4;

#[derive(Clone, Copy)]
#[repr(usize)]
enum Header {
    Magic,
    Complement,
    Sequence,
    Inverse,
    Stage,
    InverseStage,
    Transport,
    Handler,
}

// The field order matches the byte offsets in runtime/stack-test/trial.S.
#[repr(C)]
#[derive(Default)]
struct Sample {
    id: u32,
    bank: u32,
    phase: u32,
    end: u32,
    core: u32,
    msg: u32,
    reti: u32,
    usp: u32,
    ssp: u32,
    sp: u32,
    marks: u32,
    con: u32,
    sh: u32,
    sl: u32,
    uh: u32,
    ul: u32,
    pc: u32,
    value: u32,
}

#[repr(C)]
struct Row {
    sample: Sample,
    inside: u32,
    outside: u32,
    first: u32,
    last: u32,
    transport: u32,
    handler: u32,
    status: u32,
    hash: u32,
}

const ROWS: usize = JOURNAL + 8 * 4;
const SAMPLE_SPACE: usize = ARENA as usize - SAMPLE;
const _: () = {
    assert!(size_of::<Sample>() == 18 * 4 && offset_of!(Sample, pc) == 64);
    assert!(size_of::<Row>() == 26 * 4 && offset_of!(Row, hash) == 100);
    assert!(size_of::<[Row; TOTAL as usize]>() <= SAMPLE - ROWS);
    assert!(size_of::<Sample>() <= SAMPLE_SPACE);
    assert!(ARENA + 16 <= LOW && TOP + 4 <= ARENA_END - 16);
};

impl Row {
    fn checksum(&self) -> u32 {
        // SAFETY: This local snapshot contains 26 initialized u32 fields
        // without padding (sizes above). Borrow the first 100 bytes, excluding
        // the trailing checksum, only for the duration of this calculation.
        let bytes = unsafe {
            slice::from_raw_parts(ptr::from_ref(self).cast::<u8>(), offset_of!(Row, hash))
        };
        // FNV-1a, 32 bits, over the original little-endian journal format.
        bytes.iter().fold(2_166_136_261, |h, &b| {
            (h ^ u32::from(b)).wrapping_mul(16_777_619)
        })
    }

    fn address(seq: u32) -> *mut Self {
        assert!(seq < TOTAL);
        ptr::without_provenance_mut::<Self>(ROWS).wrapping_add(seq as usize)
    }
}

// SAFETY: The probe archive supplies the CPU1 reset prefix and the aligned
// fault record. The BSP exports the boot and debug entries with this C ABI.
#[link(name = "fm1_cpu1_probe", kind = "static")]
unsafe extern "C" {
    safe fn fm1_csync();
    fn fm1_cli();
    fn fm1_cpu1_debug_access(enabled: u32);
    fn fm1_cpu1_probe_run(persistent: u32) -> BootStatus;
    static mut fm1_cpu1_stack_fault: [MaybeUninit<u32>; 8];
}

// SAFETY: trial.S defines the vector labels and both non-returning entries.
#[link(name = "fm1_stack_test", kind = "static")]
unsafe extern "C" {
    fn fm1_stack_test_irq();
    fn fm1_stack_test_vector();
    fn fm1_stack_test_dispatch() -> !;
    fn fm1_stack_test_reset() -> !;
}

fn paint(addr: u32) -> u32 {
    0xa55a_c33c ^ addr
}

// Exclusive, CPU0-local ownership of the retained SRAM. The peer is held
// whenever Rust accesses the sample or arena.
pub(super) struct Survey(PhantomData<*mut ()>);

impl Survey {
    /// # Safety
    /// Call once on CPU0 after the probe reset prefix holds CPU1. Reserve
    /// JOURNAL..ARENA_END exclusively for this survey through reset. The
    /// only peer allowed to run is the assembly trial launched by run().
    pub(super) unsafe fn claim() -> Self {
        Self(PhantomData)
    }

    fn get(&self, field: Header) -> u32 {
        let word = ptr::without_provenance::<u32>(JOURNAL).wrapping_add(field as usize);
        // SAFETY: Header selects one of eight aligned retained SRAM words
        // owned by this survey. All bit patterns are valid, even at cold boot.
        unsafe { word.read_volatile() }
    }

    fn set(&mut self, field: Header, value: u32) {
        let word = ptr::without_provenance_mut::<u32>(JOURNAL).wrapping_add(field as usize);
        // SAFETY: Same eight writable words as get(), exclusively held on CPU0.
        unsafe { word.write_volatile(value) };
    }

    fn stage(&mut self, seq: u32, state: u32) {
        // Invalidate before changing the cursor. Publish only after all
        // three check words have reached retained RAM.
        self.set(Header::Stage, 0);
        fm1_csync();
        self.set(Header::Sequence, seq);
        self.set(Header::Inverse, !seq);
        self.set(Header::InverseStage, !state);
        fm1_csync();
        self.set(Header::Stage, state);
        fm1_csync();
    }

    pub(super) fn begin(&mut self) {
        self.set(Header::Magic, 0);
        fm1_csync();
        self.set(Header::Complement, !MAGIC);
        self.stage(0, READY);
        self.set(Header::Magic, MAGIC);
        fm1_csync();
    }

    pub(super) fn next(&mut self) -> u32 {
        let seq = self.get(Header::Sequence);
        let stage = self.get(Header::Stage);
        if self.get(Header::Magic) == MAGIC
            && self.get(Header::Complement) == !MAGIC
            && self.get(Header::Inverse) == !seq
            && self.get(Header::InverseStage) == !stage
        {
            match stage {
                READY if seq <= TOTAL => return seq,
                ARMED if seq < TOTAL => {
                    // A watchdog reset still consumes one row.
                    self.finish(seq);
                    let next = seq.wrapping_add(1);
                    self.stage(next, READY);
                    return next;
                }
                _ => {}
            }
        }
        TOTAL + 1
    }

    fn sample(&self) -> Sample {
        // SAFETY: The held peer cannot change this aligned 72-byte slot.
        // It lies wholly in reserved SRAM. Every field accepts arbitrary bits.
        unsafe { ptr::without_provenance::<Sample>(SAMPLE).read_volatile() }
    }

    fn finish(&mut self, seq: u32) {
        let mut row = Row {
            sample: self.sample(),
            inside: 0,
            outside: 0,
            first: u32::MAX,
            last: 0,
            transport: self.get(Header::Transport),
            handler: self.get(Header::Handler),
            status: EVIDENCE,
            hash: 0,
        };
        // A mixed vector or pending cause on ordinary completion makes
        // delivery ambiguous. Preserve the raw registers and changed words.
        let s = &row.sample;
        if s.id != seq % N
            || s.bank != seq / N
            || s.core != seq / (2 * N)
            || s.phase != 1
            || !matches!((s.end, s.msg), (RETURNED, 0) | (VECTOR, 8))
            || (seq >= 2 * N && s.end == VECTOR && row.handler != 1)
        {
            row.status = MISSED;
        }

        // The outer four words at either end are retention witnesses beyond
        // every trial footprint. Each counter is bounded by 2048 words.
        for addr in (ARENA..ARENA_END).step_by(4) {
            // SAFETY: All aligned words in this retained arena are readable
            // on CPU0. No Rust stack enters it, and the peer is held.
            if unsafe { ptr::without_provenance::<u32>(addr as usize).read_volatile() }
                == paint(addr)
            {
                continue;
            }
            if !(ARENA + 16..ARENA_END - 16).contains(&addr) {
                row.status = LOST;
            }
            if (FLOOR..TOP).contains(&addr) {
                row.inside = row.inside.wrapping_add(1);
            } else {
                row.outside = row.outside.wrapping_add(1);
            }
            row.first = row.first.min(addr);
            row.last = addr;
        }

        // Both controls must land at the exact addresses with the expected
        // payload. An empty arena cannot pass for a suppressed store.
        if row.status == EVIDENCE && s.id <= 1 {
            let (lo, end, words) = if s.id == 0 {
                (LOW, LOW + 9 * 4, 9)
            } else {
                (FLOOR, FLOOR + 4, 1)
            };
            if s.end != RETURNED
                || row.first != lo
                || row.last != end.wrapping_sub(4)
                || row.inside.wrapping_add(row.outside) != words
                || (lo..end).step_by(4).any(|addr| {
                    // SAFETY: Both fixed subranges are inside the same arena.
                    unsafe {
                        ptr::without_provenance::<u32>(addr as usize).read_volatile() != WRITTEN
                    }
                })
            {
                row.status = MISSED;
            }
        }

        row.hash = row.checksum();
        // SAFETY: address() checks the index into 52 aligned, disjoint row
        // slots. CPU0 exclusively owns the journal until the next reset.
        unsafe { Row::address(seq).write_volatile(row) };
        fm1_csync();
    }

    /// Return a single verified snapshot in panel field order.
    pub(super) fn read(&self, seq: u32) -> [u32; 22] {
        if seq >= TOTAL || self.get(Header::Sequence) != TOTAL {
            return [u32::MAX; 22];
        }
        // SAFETY: As in finish(), with CPU1 held on the results screen.
        // All 26 words of a row may contain arbitrary retained bits.
        let row = unsafe { Row::address(seq).read_volatile() };
        if row.hash != row.checksum() {
            return [u32::MAX; 22];
        }
        let s = row.sample;
        [
            row.status,
            s.end,
            s.msg,
            row.outside,
            row.inside,
            row.first,
            row.last,
            s.reti,
            s.usp,
            s.ssp,
            s.marks,
            s.pc,
            s.con,
            s.sh,
            s.sl,
            s.uh,
            s.ul,
            s.sp,
            row.transport,
            s.value,
            row.handler,
            s.phase,
        ]
    }

    /// # Safety
    /// CPU0 must own both timers, the debug registers, the interrupt table,
    /// the boot mailbox, and the linked stacks through reset. Arm the watchdog
    /// before entering. This consumes the running board for one trial.
    pub(super) unsafe fn run(mut self, seq: u32) -> ! {
        // SAFETY: Terminal handoff on CPU0. No subsequent board calls or
        // callbacks use TIMER4/5. The TIMER5 control register accepts a
        // word write to stop and acknowledge the panel tick.
        unsafe {
            fm1_cli();
            fm1_csync();
            ptr::without_provenance_mut::<u32>(0x10900).write_volatile(0x4000);
            if seq >= TOTAL {
                fm1_stack_test_reset();
            }
        }
        for addr in (ARENA..ARENA_END).step_by(4) {
            // SAFETY: Each aligned word belongs to the reserved trial arena.
            unsafe {
                ptr::without_provenance_mut::<u32>(addr as usize).write_volatile(paint(addr))
            };
        }
        let initial = Sample {
            id: seq % N,
            bank: seq / N,
            core: u32::MAX,
            ..Sample::default()
        };
        // SAFETY: As in sample(), with the peer still held before dispatch.
        unsafe { ptr::without_provenance_mut::<Sample>(SAMPLE).write_volatile(initial) };
        self.set(Header::Transport, u32::MAX);
        self.set(Header::Handler, 0);
        fm1_csync();
        self.stage(seq, ARMED);

        // SAFETY: Interrupts are now masked and CPU1 is held. CPU0 owns
        // the two vectors and the debug protection registers until reset.
        unsafe { install_vectors() };
        if seq < 2 * N {
            // SAFETY: The sample selects CPU0 and the linked assembly
            // never returns from its disposable trial stack.
            unsafe { fm1_stack_test_dispatch() }
        }

        // SAFETY: CPU0 owns TIMER4, vectors, and debug state with interrupts
        // masked and the peer held. The zero argument requires a verified
        // hold on every return. Rust never accesses the trial RAM in flight.
        let status = unsafe { fm1_cpu1_probe_run(0) };
        self.set(Header::Transport, status as u32);
        let s = self.sample();
        if s.end == VECTOR && status == BootStatus::Fault {
            let record = (&raw const fm1_cpu1_stack_fault).cast::<u32>();
            // SAFETY: The one-shot probe clears word 7 before launch.
            // cpu1_stack.S commits 1 after initializing all payload words.
            // The probe has held CPU1, and the 32-byte record stays reserved.
            let matches = unsafe {
                record.wrapping_add(7).read_volatile() == 1
                    && record.read_volatile() == s.msg
                    && record.wrapping_add(1).read_volatile() == s.reti
                    && record.wrapping_add(2).read_volatile() == s.usp
                    && record.wrapping_add(3).read_volatile() == s.ssp
                    && record.wrapping_add(4).read_volatile() == s.sp
            };
            if matches {
                self.set(Header::Handler, 1);
            }
        }
        fm1_csync();
        // SAFETY: Both CPU0's reset mailbox and watchdog remain reserved.
        unsafe { fm1_stack_test_reset() }
    }
}

/// # Safety
/// CPU0 owns debug state and both vectors with interrupts masked and CPU1 held.
unsafe fn install_vectors() {
    let access = ptr::without_provenance::<u32>(0x01ee_e240);
    let protect = ptr::without_provenance_mut::<u32>(0x01ee_e348);
    let exception = ptr::without_provenance_mut::<u32>(0x01c7_fe04);
    let soft0 = ptr::without_provenance_mut::<u32>(0x01c7_ffe0);
    let vector = fm1_stack_test_vector as *const () as u32;
    let irq = fm1_stack_test_irq as *const () as u32;

    // SAFETY: The AC791N debug access and write-limit registers are aligned
    // words. Unlock writes to vectors 1 and 120 only while installing the
    // fixed assembly handlers in reserved vector RAM. Restore both protection
    // settings before handing control to the trial.
    unsafe {
        let old = access.read_volatile() & 1;
        fm1_cpu1_debug_access(1);
        let saved = protect.read_volatile();
        protect.write_volatile(saved & !4);
        fm1_csync();
        exception.write_volatile(vector);
        soft0.write_volatile(irq);
        fm1_csync();
        protect.write_volatile(saved);
        fm1_csync();
        fm1_cpu1_debug_access(old);
        if exception.read_volatile() != vector || soft0.read_volatile() != irq {
            fm1_stack_test_reset();
        }
    }
}

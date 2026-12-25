//! Exercise the actual SRAM worker. CPU1 may push registers on entry but
//! must not reload pointers or return addresses from unreliable SRAM.
use crate::{
    Elf, Result,
    machine::{Memory, Region},
    symbol,
};
use fm1_core::{Bus, Cpu};

const JOBS: u32 = 512;
const DELAYED: u32 = 64;
// Allow time for a full render so an early resume after a stale release
// can publish completion before we sample the mailbox again.
const STEP_LIMIT: usize = 4096;

pub fn check(elf: &Elf<'_>) -> Result<()> {
    // Locate the example's private Rust static without exporting another ABI.
    let (symbols, names) = elf.symbol_table()?.ok_or("missing ELF symbols")?;
    let mut matches = symbols.iter().filter(|s| {
        s.st_size == 576
            && names
                .get(s.st_name as usize)
                .is_ok_and(|n| n.contains("MAILBOX"))
    });
    let request: u32 = matches
        .next()
        .ok_or("missing audio MAILBOX")?
        .st_value
        .try_into()?;
    assert!(matches.next().is_none(), "ambiguous audio MAILBOX");
    assert!(request.is_multiple_of(32));
    assert!(symbol(elf, "__bss_start")? <= request && request + 576 <= symbol(elf, "__bss_end")?);

    let code = symbol(elf, "__data_start")?..symbol(elf, "__data_end")?;
    assert!(code.start >= 0x01c0_0000 && code.end <= 0x01c7_c000);
    let mut mem = Memory::with_code(elf, u64::from(code.start)..u64::from(code.end))?;
    let ready = symbol(elf, "fm1_cpu1_response")?;
    let stack = symbol(elf, "__fm1_paint_usp1")?..symbol(elf, "fm1_cpu1_ustack_top")?;
    assert!(!stack.is_empty(), "missing CPU1 user stack");
    println!("Checking linked CPU1 audio worker with a write-only stack at {stack:#x?}");
    for (start, size) in [(ready, 4), (request, 576), (stack.start, stack.len())] {
        mem.data.push(Region {
            start,
            data: vec![0; size],
            writable: true,
        });
    }
    // CPU0 can hold the worker at any instruction, even inside an atomic
    // helper. No path may strand the shared hardware lock. Before job 1
    // CPU0 can still reject startup and TIMER4 is unavailable to CPU1.
    mem.forbid_hw_lock = true;
    mem.read_only = request..request + 576;
    let mut cpu = Cpu::new(symbol(elf, "fm1_cpu1_probe_word")?);
    cpu.core_id = 1;
    cpu.sp = stack.end;
    mem.write_only = stack;
    let challenge = 0x7910_0000_u32;
    cpu.regs[0] = challenge;
    wait_for(
        &mut cpu,
        &mut mem,
        ready,
        challenge.rotate_left(7) ^ 0xac791,
    )?;

    let done = request + 32;
    let held = done + 4;
    let pcm = request + 64;
    let mut previous = [0; 128];
    // Leave CPU1 polling an empty slot before submitting the first job.
    spin(&mut cpu, &mut mem)?;
    assert_eq!(mem.read32(done), 0);
    mem.read_only = 0..0;

    // Advance TIMER4 across rollover while job 64 is held. The worker
    // must sample the counter on both sides of the pause.
    let timer = mem.data.len();
    mem.data.push(Region {
        start: 0x10804,
        data: 0xffff_fff0_u32.to_le_bytes().to_vec(),
        writable: false,
    });
    for job in 1..=JOBS {
        let gate = if job == DELAYED { job } else { 0 };
        mem.write32(request + 4, gate);
        mem.write32(request + 8, !job ^ gate);
        mem.write32(request, job);
        if gate != 0 {
            wait_for(&mut cpu, &mut mem, held, job)?;
            mem.write32(request + 12, job - 1);
            spin(&mut cpu, &mut mem)?;
            assert_eq!(mem.read32(done), job - 1);
            for (i, &old) in previous.iter().enumerate() {
                let word = mem.read32(pcm + 4 * i as u32);
                assert_eq!(word != old, i < 64, "unexpected change at held frame {i}");
            }
            mem.data[timer].data.copy_from_slice(&16_u32.to_le_bytes());
            mem.write32(request + 12, job);
        }
        wait_for(&mut cpu, &mut mem, done, job)?;
        // A done flag alone cannot establish that PCM reached its destination.
        // Each frame carries a job tag, so no word may retain its old value.
        let mut digest = job;
        for (i, old) in previous.iter_mut().enumerate() {
            let word = mem.read32(pcm + 4 * i as u32);
            assert_ne!(word, *old, "stale PCM in job {job}, frame {i}");
            *old = word;
            digest = digest.rotate_left(5).wrapping_add(word);
        }
        assert_eq!(mem.read32(done + 8), digest, "checksum for job {job}");
        let ticks = if job == DELAYED { 32 } else { 0 };
        assert_eq!(mem.read32(done + 12), ticks, "TIMER4 delta for job {job}");
    }
    // Retain the previous check word, then correct it after the fault.
    // A parked worker must never pick up the corrected request.
    mem.write32(request, JOBS + 1);
    wait_for(&mut cpu, &mut mem, ready, 4)?;
    mem.write32(request + 8, !(JOBS + 1));
    spin(&mut cpu, &mut mem)?;
    assert_eq!(mem.read32(ready), 4);
    assert_eq!(mem.read32(done), JOBS);
    println!(
        "CPU1 audio passed {JOBS} jobs, stale release, TIMER4 rollover, and fault parking without stack reads"
    );
    Ok(())
}

fn spin(cpu: &mut Cpu, mem: &mut Memory) -> Result<()> {
    for _ in 0..STEP_LIMIT {
        step(cpu, mem)?;
    }
    Ok(())
}

fn step(cpu: &mut Cpu, mem: &mut Memory) -> Result<()> {
    cpu.step(mem)
        .map_err(|e| format!("CPU1 at {:#x}: {e:?}", cpu.pc))?;
    assert!(!cpu.ie, "CPU1 enabled interrupts at {:#x}", cpu.pc);
    Ok(())
}

fn wait_for(cpu: &mut Cpu, mem: &mut Memory, address: u32, expected: u32) -> Result<()> {
    for _ in 0..STEP_LIMIT {
        step(cpu, mem)?;
        if mem.read32(address) == expected {
            return Ok(());
        }
    }
    Err(format!("CPU1 did not publish {expected:#x} at {address:#x}").into())
}

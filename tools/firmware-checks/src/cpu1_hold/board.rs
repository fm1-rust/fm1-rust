//! Run both cores from the linked CPU1 board fixture. Schedule the late
//! reply at a mailbox read so the race survives code generation changes.
use super::{
    C1_CON, HOLD, RUN,
    boot::{BOOT_PC, DBG_MSG, EXCEPTION, RELEASE_TICK, T4_CNT, T4_CON, T4_PRD},
    step,
};
use crate::{
    Elf, Result,
    machine::{Memory, Region},
    symbol,
};
use elf::abi::PT_LOAD;
use fm1_core::{Bus, Cpu};

// BootStatus values reported by the fixture.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Case {
    Timeout = 0,
    Passed = 1,
    Fault = 4,
    CacheRamInUse = 6,
}

pub fn check(elf: &Elf<'_>) -> Result<()> {
    for case in [
        Case::Passed,
        Case::Timeout,
        Case::Fault,
        Case::CacheRamInUse,
    ] {
        run(elf, case)?;
    }
    println!(
        "CPU1 board launch: timer preservation, late reply, late fault and cache conflict passed"
    );
    Ok(())
}

fn until(cpu: &mut Cpu, mem: &mut Memory, done: impl Fn(&Cpu, &mut Memory) -> bool) -> Result<()> {
    for _ in 0..150_000 {
        if done(cpu, mem) {
            return Ok(());
        }
        step(cpu, mem)?;
        assert!(!cpu.ie, "CPU{} enabled interrupts", cpu.core_id);
    }
    Err(format!("CPU{} stalled at {:#x}", cpu.core_id, cpu.pc).into())
}

fn start_board(elf: &Elf<'_>, case: Case, status: u32) -> Result<(Cpu, Memory)> {
    let main = symbol(elf, "main")?;
    let claim = symbol(elf, "fm1_test_claim_cache")?;
    let mut cpu = Cpu::new(elf.ehdr.e_entry.try_into()?);
    let mut mem = Memory::with_code(elf, 0x01c0_0000..0x020d_4000)?;
    // The CRT copies the worker from flash to SRAM and clears the BSS.
    for segment in elf.segments().ok_or("missing ELF segments")? {
        if segment.p_type == PT_LOAD && segment.p_filesz != 0 {
            mem.data.push(Region {
                start: segment.p_paddr.try_into()?,
                data: elf.segment_data(&segment)?.to_vec(),
                writable: false,
            });
        }
    }
    for (start, size, fill) in [
        (0x01c0_0000, 0x7c000, 0xa5),
        (EXCEPTION, 4, 0x55),
        (BOOT_PC, 4, 0xaa),
        (0x10000, 0x50000, 0),
        (0x01ee_e000, 0x2000, 0),
    ] {
        mem.data.push(Region {
            start,
            data: vec![fill; size],
            writable: true,
        });
    }
    mem.write32(C1_CON, RUN);
    until(&mut cpu, &mut mem, |c, _| c.pc == main)?;
    assert_eq!(mem.read32(C1_CON), HOLD);
    // Instruction fetches use the ELF. Verify the CRT actually copied
    // the executable SRAM bytes before letting the peer run them.
    let code = symbol(elf, "__data_start")?..symbol(elf, "__data_end")?;
    for addr in code.step_by(4) {
        assert_eq!(
            mem.read32(addr),
            mem.code_word(addr),
            "CRT copy at {addr:#x}"
        );
    }
    mem.write32(claim, u32::from(case == Case::CacheRamInUse));

    // Advance the board's supply settling delays. At the fixture's launch
    // marker forbid every TIMER4 write, including a stop followed by restore.
    until(&mut cpu, &mut mem, |_, m| {
        if m.read32(status) == u32::MAX {
            return true;
        }
        let next = m.read32(T4_CNT).wrapping_add(24);
        m.write32(T4_CNT, next);
        false
    })?;
    assert_eq!(mem.read32(T4_CON), 0x4009);
    assert_eq!(mem.read32(T4_PRD), u32::MAX);
    mem.write32(T4_CNT, RELEASE_TICK);
    mem.read_only = T4_CON..T4_PRD + 4;
    Ok((cpu, mem))
}

fn expire_after_empty_poll(elf: &Elf<'_>, cpu: &mut Cpu, mem: &mut Memory) -> Result<()> {
    // Poll at elapsed ticks 0 and 479,999, on opposite sides of wrap.
    // At 480,000 let CPU1 run before CPU0 samples the timer again.
    let poll = symbol(elf, "fm1_cpu1_reply")?;
    for elapsed in [479_999, 480_000] {
        until(cpu, mem, |c, _| c.pc == poll)?;
        let resume = cpu.rets;
        until(cpu, mem, |c, _| c.pc == resume)?;
        assert_eq!(cpu.regs[0], 0);
        mem.read_only = 0..0;
        mem.write32(T4_CNT, RELEASE_TICK.wrapping_add(elapsed));
        mem.read_only = T4_CON..T4_PRD + 4;
    }
    Ok(())
}

fn run(elf: &Elf<'_>, case: Case) -> Result<()> {
    let status = symbol(elf, "fm1_test_launch_status")?;
    let phase = symbol(elf, "fm1_test_worker_phase")?;
    let live = symbol(elf, "fm1_cpu1_live_reply")?;
    let (mut cpu, mut mem) = start_board(elf, case, status)?;
    if case == Case::CacheRamInUse {
        until(&mut cpu, &mut mem, |_, m| {
            assert_eq!(m.read32(C1_CON), HOLD, "cache claim must prevent release");
            m.read32(status) != u32::MAX
        })?;
        assert_eq!(mem.read32(phase), 0);
    } else {
        until(&mut cpu, &mut mem, |_, m| m.read32(C1_CON) == RUN)?;
        let mut peer = Cpu::new(mem.read32(BOOT_PC));
        peer.core_id = 1;
        peer.user = false; // ROM enters CPU1 in supervisor mode.
        if case == Case::Timeout {
            expire_after_empty_poll(elf, &mut cpu, &mut mem)?;
        }
        assert_eq!(mem.read32(C1_CON), RUN);
        until(&mut peer, &mut mem, |_, m| m.read32(phase) == 1)?;
        // Give the worker time to try the gate while CPU0 is still deciding.
        for _ in 0..64 {
            step(&mut peer, &mut mem)?;
            assert!(!peer.ie);
            assert_eq!(mem.read32(phase), 1, "work started before Passed");
        }
        if case == Case::Fault {
            // Exercise the shutdown path after LIVE_REPLY was published.
            until(&mut cpu, &mut mem, |_, m| m.read32(live) != 0)?;
            mem.write32(DBG_MSG, 1);
        }
        until(&mut cpu, &mut mem, |_, m| m.read32(status) != u32::MAX)?;
        if case == Case::Passed {
            until(&mut peer, &mut mem, |_, m| m.read32(phase) == 2)?;
        } else {
            assert_eq!(mem.read32(phase), 1);
        }
    }
    assert_eq!(mem.read32(status), case as u32, "{case:?}");
    assert_eq!(mem.read32(BOOT_PC), 0xaaaa_aaaa);
    if case == Case::Passed {
        assert_eq!(mem.read32(C1_CON), RUN);
        let reply = mem.read32(symbol(elf, "fm1_cpu1_response")?);
        assert_ne!(reply, 0);
        assert_eq!(mem.read32(live), reply);
        assert_eq!(
            mem.read32(EXCEPTION),
            symbol(elf, "__fm1_cpu1_boot_exception")?
        );
    } else {
        assert_eq!(mem.read32(C1_CON), HOLD);
        assert_eq!(mem.read32(live), 0);
        assert_eq!(mem.read32(EXCEPTION), 0x5555_5555);
    }
    Ok(())
}

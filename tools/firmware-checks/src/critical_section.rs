//! Exercise the linked RTICX critical-section shims on both core IDs.
use crate::{
    Elf, Result,
    machine::{Memory, RETURN, STACK},
    symbol,
};
use fm1_core::Cpu;

const GLOBAL_ENABLE: u32 = 1 << 9;

pub fn check(elf: &Elf<'_>) -> Result<()> {
    let save = symbol(elf, "__rticx_irq_save")?;
    let restore = symbol(elf, "__rticx_irq_restore")?;
    let mut mem = Memory::new(elf)?;

    // Vary the global and nesting gates independently. An inner release
    // must leave IRQs masked even when the outer acquisition found them on.
    for gates in [0, 0x100, 0x200, 0x300] {
        // The interpreter caches CNUM when decoding the instruction.
        let new_cpu = |id| {
            let mut cpu = Cpu::new(save);
            cpu.core_id = id;
            cpu.sp = STACK;
            cpu.ie = gates & GLOBAL_ENABLE != 0;
            cpu.sreg_store[0] = gates;
            cpu
        };

        let mut cpu = new_cpu(0);
        run(&mut cpu, &mut mem, save)?;
        let outer = cpu.regs[0];
        assert_eq!(outer, gates);
        assert!(!cpu.ie);

        run(&mut cpu, &mut mem, save)?;
        assert_eq!(cpu.regs[0], gates & !GLOBAL_ENABLE);
        assert!(!cpu.ie);
        run(&mut cpu, &mut mem, restore)?;
        assert!(!cpu.ie);
        assert_eq!(cpu.sreg_store[0], gates & !GLOBAL_ENABLE);

        cpu.regs[0] = outer;
        run(&mut cpu, &mut mem, restore)?;
        assert_eq!(cpu.ie, gates & GLOBAL_ENABLE != 0);
        assert_eq!(cpu.sreg_store[0], gates);

        let mut cpu1 = new_cpu(1);
        run(&mut cpu1, &mut mem, save)?;
        assert!(!cpu1.ie);
    }
    Ok(())
}

fn run(cpu: &mut Cpu, mem: &mut Memory, entry: u32) -> Result<()> {
    cpu.pc = entry;
    cpu.rets = RETURN;
    for _ in 0..16 {
        let pc = cpu.pc;
        cpu.step(mem)
            .map_err(|e| format!("critical section at {pc:#x}: {e:?}"))?;
        assert_eq!((cpu.rets, cpu.sp), (RETURN, STACK));
        if cpu.pc == RETURN {
            assert_eq!(cpu.core_id, 0, "CPU1 entered the critical section");
            return Ok(());
        }
        // Require the park loop itself. A timeout or a fault is a failure.
        if cpu.pc == pc {
            assert_eq!(cpu.core_id, 1, "CPU0 parked");
            return Ok(());
        }
    }
    Err(format!("critical-section shim at {entry:#x} exceeded instruction budget").into())
}

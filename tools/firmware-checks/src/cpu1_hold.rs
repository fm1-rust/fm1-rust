//! Exercise the linked CPU0 hold before the CRT and during worker startup.
pub mod board;
mod boot;

use crate::{
    Elf, Result,
    machine::{Memory, Region, STACK},
    symbol,
};
use fm1_core::{Bus, Cpu};

const C1_CON: u32 = 0x01ee_e004;
const DBG_WR_EN: u32 = 0x01ee_e240;
const DBG_MSG_CLR: u32 = 0x01ee_e248;
const DBG_EN: u32 = 0x01ee_e340;
const BUS_CAUSES: u32 = 0x003f_0030;
const HOLD: u32 = 1 << 1;
const RUN: u32 = 1 << 3;

pub fn check(elf: &Elf<'_>, monitored: bool) -> Result<()> {
    for access in [0, 1] {
        for stuck in [0, RUN, HOLD] {
            run(elf, access, stuck)?;
        }
    }
    println!("CPU1 hold: reset, stuck RUN, and stuck HOLD passed");
    boot::check(elf, monitored)
}

fn step(cpu: &mut Cpu, mem: &mut Memory) -> Result<()> {
    let enabled = mem.read32(DBG_WR_EN);
    cpu.step(mem)
        .map_err(|e| format!("PC {:#x}: {e:?}", cpu.pc))?;
    // The hardware key toggles access instead of storing the key.
    if mem.read32(DBG_WR_EN) == 0xe7 {
        mem.write32(DBG_WR_EN, enabled ^ 1);
    }
    Ok(())
}

fn run(elf: &Elf<'_>, access: u32, stuck: u32) -> Result<()> {
    let crt = symbol(elf, "_start")?;
    let mut cpu = Cpu::new(elf.ehdr.e_entry.try_into()?);
    let mut mem = Memory::new(elf)?;
    // Map only the CPU0 stacks and four MMIO words. Access to the live
    // reply or any other .bss or .data object before CRT startup must fail.
    mem.data.push(Region {
        start: STACK,
        data: vec![0; 0x4000],
        writable: true,
    });
    for (start, value) in [
        (C1_CON, RUN),
        (DBG_WR_EN, access),
        (DBG_EN, u32::MAX),
        (DBG_MSG_CLR, 0),
    ] {
        mem.data.push(Region {
            start,
            data: value.to_le_bytes().to_vec(),
            writable: true,
        });
    }

    let mut changes = Vec::new();
    for _ in 0..4096 {
        if cpu.pc == crt {
            break;
        }
        let previous = mem.read32(C1_CON);
        step(&mut cpu, &mut mem)?;
        let control = mem.read32(C1_CON);
        if control != previous {
            assert!(!cpu.ie);
            assert_eq!(mem.read32(DBG_WR_EN), 1);
            assert_eq!(mem.read32(DBG_EN), !BUS_CAUSES);
            assert_eq!(mem.read32(DBG_MSG_CLR), 0);
            changes.push(control);
            // A stuck bit retains its original value on every write.
            mem.write32(C1_CON, (control & !stuck) | (RUN & stuck));
        }
    }
    // The second write must clear RUN from a fresh read of C1_CON.
    assert_eq!(changes, [RUN | HOLD, HOLD & !stuck]);
    assert_eq!(mem.read32(DBG_MSG_CLR), BUS_CAUSES);
    assert_eq!(mem.read32(DBG_EN), u32::MAX);
    assert_eq!(mem.read32(DBG_WR_EN), access);
    assert_eq!(
        cpu.pc == crt,
        stuck == 0,
        "CRT entry requires a confirmed hold"
    );
    Ok(())
}

//! Run from reset, then reenter main with the PAC still claimed.
use crate::{
    Elf, Result,
    machine::{Memory, Region},
    symbol,
};
use elf::abi;
use fm1_core::{Bus, Cpu};

const RAM: u32 = 0x01c0_0000;
const TIMER4_CNT: u32 = 0x10804;
const TIMER5_VECTOR: u32 = 0x01c7_fe00 + 4 * 63;

pub fn check(elf: &Elf<'_>) -> Result<()> {
    let main = symbol(elf, "main")?;
    let failed = symbol(elf, "fm1_board_claim_failed")?;
    let halted = symbol(elf, "fm1_board_claim_halted")?;
    let mut cpu = Cpu::new(elf.ehdr.e_entry.try_into()?);
    let mut mem = Memory::new(elf)?;
    let data_start = symbol(elf, "__data_start")?;
    let data_end = symbol(elf, "__data_end")?;
    let load = symbol(elf, "__data_load")?;
    let bss = symbol(elf, "__bss_start")?..symbol(elf, "__bss_end")?;
    // The CRT uses these same symbols. Check them against the sections
    // before trusting the ranges, including blink's empty .data.
    let data = elf
        .section_header_by_name(".data")?
        .ok_or("missing .data")?;
    let zero = elf.section_header_by_name(".bss")?.ok_or("missing .bss")?;
    for (name, section, range) in [
        (".data", &data, data_start..data_end),
        (".bss", &zero, bss.clone()),
    ] {
        assert_eq!(
            u64::from(range.start),
            section.sh_addr,
            "wrong {name} start"
        );
        assert_eq!(
            u64::from(range.end),
            section.sh_addr + section.sh_size,
            "wrong {name} end"
        );
    }
    if data.sh_size != 0 {
        // fm1-cli places file bytes in flash at the PT_LOAD physical
        // address. The section can begin partway through the segment.
        let segment = elf
            .segments()
            .ok_or("missing ELF segments")?
            .iter()
            .find(|p| {
                p.p_type == abi::PT_LOAD
                    && p.p_offset <= data.sh_offset
                    && data.sh_offset + data.sh_size <= p.p_offset + p.p_filesz
                    && p.p_vaddr + (data.sh_offset - p.p_offset) == data.sh_addr
            })
            .ok_or("missing load segment for .data")?;
        let flash = segment.p_paddr + (data.sh_offset - segment.p_offset);
        assert_eq!(u64::from(load), flash, "wrong .data load address");
        let (bytes, _) = elf.section_data(&data)?;
        mem.data.push(Region {
            start: flash.try_into()?,
            data: bytes.to_vec(),
            writable: false,
        });
    }
    // Poison application RAM so the first claim depends on the CRT clear.
    // Keep the retained vector separate from the stacks and statics.
    for (start, len, fill) in [
        (RAM, 0x7c000, 0xa5),
        (TIMER5_VECTOR, 4, 0xa5),
        (0x10000, 0x50000, 0),
        (0x01ee_f000, 0x1000, 0),
    ] {
        mem.data.push(Region {
            start,
            data: vec![fill; len],
            writable: true,
        });
    }

    let mut entry = None;
    for _ in 0..150_000 {
        if cpu.pc == main {
            assert!(!cpu.ie);
            for addr in bss.clone().step_by(4) {
                assert_eq!(mem.read32(addr), 0, "uncleared .bss at {addr:#x}");
            }
            for addr in (data_start..data_end).step_by(4) {
                let expected = mem.read32(load + (addr - data_start));
                assert_eq!(mem.read32(addr), expected, "uncopied .data at {addr:#x}");
            }
            entry = cpu.plain_state();
        }
        // Advance TIMER4 through the supply settling delays, as in the
        // loader identity fixture. No interrupt is delivered here.
        let count = mem.read32(TIMER4_CNT);
        mem.write32(TIMER4_CNT, count.wrapping_add(24));
        cpu.step(&mut mem)
            .map_err(|e| format!("startup at {:#x}: {e:?}", cpu.pc))?;
        if cpu.ie {
            break;
        }
    }
    // TIMER5 is source 63. Eight sources share each ICFG word, so its
    // priority occupies the high nibble of word 7 at 0x01ee_f100 + 28.
    assert!(cpu.irq_ready(3), "TIMER5 not enabled at {:#x}", cpu.pc);
    assert_eq!(mem.read32(TIMER5_VECTOR), symbol(elf, "fm1_timer5_isr")?);
    assert_eq!(mem.read32(0x01ee_f11c), 3 << 28);

    // Rewind only the CPU. Replaying the CRT would clear the PAC's real
    // claim. Unmap MMIO and the vector so even a read or same-value write
    // during the repeated entry fails the check.
    cpu.set_plain_state(&entry.ok_or("missing main entry")?);
    mem.data.retain(|r| r.start == RAM);
    let mut saw_failure = false;
    for _ in 0..128 {
        let pc = cpu.pc;
        saw_failure |= pc == failed;
        cpu.step(&mut mem)
            .map_err(|e| format!("repeated entry at {pc:#x}: {e:?}"))?;
        assert!(!cpu.ie, "repeated entry enabled interrupts at {pc:#x}");
        // A panic handler or another spin loop must not count as a halt.
        if pc == halted {
            assert!(saw_failure);
            assert_eq!(cpu.pc, halted);
            println!("board claim: startup and repeated entry passed");
            return Ok(());
        }
    }
    Err(format!("repeated entry failed to halt at {:#x}", cpu.pc).into())
}

use crate::{
    Elf, Result,
    machine::{Memory, RETURN, Region, STACK},
    symbol,
};
use elf::abi;
use fm1_core::Cpu;

pub fn image(elf: &Elf<'_>) -> Result<()> {
    let ram = 0x01c4_0000..0x01c7_c000;
    let copied = symbol(elf, "__fm1_storage_ram_start")?..symbol(elf, "__fm1_storage_ram_end")?;
    let data = symbol(elf, "__data_start")?..symbol(elf, "__data_end")?;
    assert!(
        ram.start <= data.start
            && data.start <= copied.start
            && copied.end <= data.end
            && data.end <= ram.end
    );
    for name in ["transfer", "park_cpu1"] {
        assert!(
            copied.contains(&symbol(elf, name)?),
            "{name} outside flash-off code"
        );
    }
    let bss = symbol(elf, "__bss_start")?..symbol(elf, "__bss_end")?;
    assert!(ram.start <= bss.start && bss.start < bss.end && bss.end <= ram.end);
    let request = symbol(elf, "park_request")?;
    let ack = symbol(elf, "park_ack")?;
    let peer = symbol(elf, "fm1_cpu1_live_reply")?;
    assert_ne!(request, ack);
    for (word, alignment) in [(request, 32), (ack, 32), (peer, 4)] {
        assert!(word.is_multiple_of(alignment) && bss.contains(&word) && word + 4 <= bss.end);
    }
    assert_eq!(symbol(elf, "__fm1_storage_start")?, 0xd8000);
    assert!(
        elf.segments()
            .ok_or("missing program headers")?
            .iter()
            .any(|p| p.p_type == abi::PT_LOAD
                && p.p_flags & abi::PF_X != 0
                && p.p_vaddr <= u64::from(copied.start)
                && u64::from(copied.end) <= p.p_vaddr + p.p_filesz
                && 0x0200_0000 <= p.p_paddr
                && p.p_paddr + p.p_filesz <= 0x020d_4000)
    );
    let (symbols, names) = elf.symbol_table()?.ok_or("missing symbol table")?;
    let sections = elf.section_headers().ok_or("missing section headers")?;
    let symtab = sections
        .iter()
        .position(|s| s.sh_type == abi::SHT_SYMTAB)
        .ok_or("missing symbol table")?;
    let mut checked = 0;
    for section in sections.iter().filter(|s| s.sh_type == abi::SHT_RELA) {
        assert_eq!(
            section.sh_link as usize, symtab,
            "unexpected relocation symbol table"
        );
        assert_eq!(section.sh_entsize, 12, "expected ELF32 RELA entries");
        assert!(
            section.sh_size.is_multiple_of(12),
            "truncated ELF32 relocation"
        );
        for rel in elf.section_data_as_relas(&section)? {
            if !copied.contains(&u32::try_from(rel.r_offset)?) {
                continue;
            }
            let sym = symbols.get(rel.r_sym as usize)?;
            let dest = u32::try_from(
                sym.st_value
                    .checked_add_signed(rel.r_addend)
                    .ok_or("relocation overflow")?,
            )?;
            // MOV_ABS32 may load one of the three shared words. A branch must stay in SRAM code.
            assert!(
                copied.contains(&dest) || rel.r_type == 5 && [request, ack, peer].contains(&dest),
                "flash-off relocation at {:#x} to {} ({dest:#x})",
                rel.r_offset,
                names.get(sym.st_name as usize)?
            );
            checked += 1;
        }
    }
    assert!(
        checked > 0,
        "missing flash-off relocations; link with --emit-relocs"
    );
    Ok(())
}

pub fn checkpoint(elf: &Elf<'_>) -> Result<()> {
    let entry = symbol(elf, "fm1_storage_cpu1_checkpoint")?;
    let parked = symbol(elf, "park_cpu1")?;
    let request = symbol(elf, "park_request")?;
    let token = 0x5041_524bu32;
    for (core, stack, word, destination) in [
        (1, STACK, 0, RETURN),
        (1, STACK, 0x0020_0000, RETURN),
        (1, STACK, token ^ 0x0020_0000, RETURN),
        (0, STACK, token, RETURN),
        (1, 0x01bf_fffc, token, RETURN),
        (1, 0x01c8_0000, token, RETURN),
        (1, STACK, token, parked),
    ] {
        let mut mem = Memory::new(elf)?;
        mem.word_reads_only = true;
        mem.data.push(Region {
            start: request,
            data: word.to_le_bytes().to_vec(),
            writable: false,
        });
        let mut cpu = Cpu::new(entry);
        cpu.core_id = core;
        cpu.rets = RETURN;
        cpu.sp = stack;
        let saved: [u32; 12] = core::array::from_fn(|i| i as u32 + 4);
        cpu.regs[4..].copy_from_slice(&saved);
        for _ in 0..64 {
            let op = mem.code_word(cpu.pc) as u16;
            cpu.step(&mut mem)
                .map_err(|e| format!("checkpoint at {:#x}: {e:?}", cpu.pc))?;
            assert_eq!((cpu.rets, cpu.sp), (RETURN, stack));
            if [RETURN, parked].contains(&cpu.pc) {
                assert_eq!(
                    cpu.pc, destination,
                    "core {core}, stack {stack:#x}, request {word:#x}"
                );
                assert_eq!(cpu.regs[4..], saved);
                // RTS on a fast return, GOTO rN on the tail transfer to SRAM.
                if destination == RETURN {
                    assert_eq!(op, 0x0080);
                } else {
                    assert_eq!(op & 0xfff0, 0x00d0);
                }
                break;
            }
        }
        assert_eq!(
            cpu.pc, destination,
            "checkpoint exceeded instruction budget"
        );
    }
    Ok(())
}

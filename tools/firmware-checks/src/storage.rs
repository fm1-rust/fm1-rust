use crate::{
    Elf, Result,
    machine::{Memory, RETURN, Region, STACK},
    symbol,
};
use elf::abi;
use fm1_core::{Bus, Cpu};
use std::collections::VecDeque;

mod transfer;

const REQUEST: u32 = 0x5041_524b;
const ACK: u32 = 0x4143_4b31;
const BIT21: u32 = 1 << 21;

pub fn image(elf: &Elf<'_>) -> Result<()> {
    let ram = 0x01c0_0000..0x01c7_c000;
    let copied = symbol(elf, "__fm1_storage_ram_start")?..symbol(elf, "__fm1_storage_ram_end")?;
    let data = symbol(elf, "__data_start")?..symbol(elf, "__data_end")?;
    assert!(
        ram.start <= data.start
            && data.start <= copied.start
            && copied.end <= data.end
            && data.end <= ram.end
    );
    for name in ["fm1_storage_ram_transfer", "fm1_storage_park_cpu1"] {
        assert!(
            copied.contains(&symbol(elf, name)?),
            "{name} outside flash-off code"
        );
    }
    let bss = symbol(elf, "__bss_start")?..symbol(elf, "__bss_end")?;
    assert!(ram.start <= bss.start && bss.start < bss.end && bss.end <= ram.end);
    let request = symbol(elf, "fm1_storage_park_request")?;
    let ack = symbol(elf, "fm1_storage_park_ack")?;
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
    transfer::check(elf)
}

pub fn checkpoint(elf: &Elf<'_>) -> Result<()> {
    for gates in [0, 0x100, 0x200, 0x300] {
        // Keep an unrelated ICFG bit set across the interrupt mask and restore.
        for recheck in [0, REQUEST, REQUEST ^ BIT21, BIT21] {
            check_entry(elf, 0x4000 | gates, recheck)?;
        }
    }
    Ok(())
}

fn check_entry(elf: &Elf<'_>, icfg: u32, recheck: u32) -> Result<()> {
    let entry = symbol(elf, "fm1_storage_cpu1_checkpoint")?;
    let parked = symbol(elf, "fm1_storage_park_cpu1")?;
    let request = symbol(elf, "fm1_storage_park_request")?;
    for (core, stack, word, destination) in [
        (1, STACK, 0, RETURN),
        (1, STACK, BIT21, RETURN),
        (1, STACK, REQUEST ^ BIT21, RETURN),
        (0, STACK, REQUEST, RETURN),
        (1, 0x01bf_fffc, REQUEST, RETURN),
        (1, 0x01c8_0000, REQUEST, RETURN),
        (1, STACK, REQUEST, parked),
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
        cpu.sreg_store[0] = icfg;
        cpu.ie = icfg & 0x200 != 0;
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
        if destination == parked {
            check_park(elf, &mut cpu, request, icfg, recheck)?;
            assert_eq!(cpu.regs[4..], saved);
        }
        assert_eq!(cpu.sreg_store[0], icfg);
        assert_eq!(cpu.ie, icfg & 0x200 != 0);
    }
    Ok(())
}

#[derive(Debug, PartialEq)]
enum Event {
    Request(u32),
    Ack(u32),
    Ssync,
    Csync,
}

// No stack or XIP is mapped here. CPU1 can only load the request and
// store the acknowledgment, each as a single aligned word.
struct ParkBus {
    code: Memory,
    request: u32,
    ack: u32,
    events: VecDeque<Event>,
}

impl Bus for ParkBus {
    fn fetch32(&mut self, addr: u32) -> u32 {
        self.code.code_word(addr)
    }
    fn read32(&mut self, addr: u32) -> u32 {
        assert_eq!(addr, self.request, "unexpected park load at {addr:#x}");
        match self.events.pop_front() {
            Some(Event::Request(word)) => word,
            other => panic!("park request load, expected {other:?}"),
        }
    }
    fn write32(&mut self, addr: u32, value: u32) {
        assert_eq!(addr, self.ack, "unexpected park store at {addr:#x}");
        assert_eq!(self.events.pop_front(), Some(Event::Ack(value)));
    }
    fn read8(&mut self, addr: u32) -> u8 {
        panic!("byte load at {addr:#x}")
    }
    fn read16(&mut self, addr: u32) -> u16 {
        panic!("halfword load at {addr:#x}")
    }
    fn write8(&mut self, addr: u32, _: u8) {
        panic!("byte store at {addr:#x}")
    }
    fn write16(&mut self, addr: u32, _: u16) {
        panic!("halfword store at {addr:#x}")
    }
}

fn check_park(elf: &Elf<'_>, cpu: &mut Cpu, request: u32, icfg: u32, recheck: u32) -> Result<()> {
    use Event::*;
    let ram = symbol(elf, "__fm1_storage_ram_start")?..symbol(elf, "__fm1_storage_ram_end")?;
    let mut bus = ParkBus {
        code: Memory::with_code(elf, 0x01c0_0000..0x01c8_0000)?,
        request,
        ack: symbol(elf, "fm1_storage_park_ack")?,
        events: VecDeque::from([Ssync, Csync, Ack(ACK), Csync]),
    };
    // Neither a misread request nor a misread zero permits release.
    bus.events
        .extend([Request(REQUEST), Request(REQUEST ^ BIT21), Request(BIT21)]);
    bus.events.extend([Request(0), Ack(0), Csync]);
    if recheck != 0 {
        // CPU0 may have accepted the previous ACK for an immediate retry.
        // Even a corrupted nonzero recheck must keep CPU1 in SRAM.
        bus.events
            .extend([Request(recheck), Ack(ACK), Csync, Request(0), Ack(0), Csync]);
    }
    // Only the final idle recheck permits restoring ICFG and returning.
    bus.events.extend([Request(0), Csync]);
    for _ in 0..128 {
        let pc = cpu.pc;
        assert!(ram.contains(&pc), "park escaped SRAM at {pc:#x}");
        let op = bus.code.code_word(pc) as u16;
        match op {
            0x0022 => assert_eq!(bus.events.pop_front(), Some(Ssync)),
            0x0020 => assert_eq!(bus.events.pop_front(), Some(Csync)),
            _ => (),
        }
        // Interrupts must stay masked from SSYNC through the final request
        // load. The last CSYNC must run with the caller's ICFG restored.
        if bus.events.is_empty() {
            assert_eq!(cpu.sreg_store[0], icfg);
        } else if bus.events.front() != Some(&Ssync) && bus.events.len() > 1 {
            assert_eq!(cpu.sreg_store[0], icfg & !0x300);
            assert!(!cpu.ie);
        }
        cpu.step(&mut bus)
            .map_err(|e| format!("park_cpu1 at {pc:#x}: {e:?}"))?;
        assert_eq!((cpu.rets, cpu.sp), (RETURN, STACK));
        if cpu.pc == RETURN {
            assert!(bus.events.is_empty(), "early park return");
            assert_eq!(op, 0x0080, "park must return through RTS");
            return Ok(());
        }
    }
    Err("park_cpu1 exceeded instruction budget".into())
}

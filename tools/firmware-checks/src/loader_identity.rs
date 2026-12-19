//! Run the linked CRT and the safe loader-identity fixture from reset.
use crate::{
    Elf, Result,
    machine::{Memory, Region},
    symbol,
};
use elf::abi;
use fm1_core::Cpu;

const RAM: u32 = 0x01c0_0000;
const ID: u32 = 0x01c0_2040;
const PERIPHERALS: u32 = 0x10000;
const TIMER4_CNT: usize = (0x10804 - PERIPHERALS) as usize;
const OFFSET: usize = (ID - RAM) as usize;

pub fn check(elf: &Elf<'_>) -> Result<()> {
    let mut record = [0; 48];
    record[..16].copy_from_slice(b"AC79BLIDfm1\0\0\0\0\0");
    record[16..47].fill(b'x');
    run(elf, record, b'Y')?;
    run(elf, [0; 48], b'N')?;
    println!("loader identity: present and absent records passed");
    Ok(())
}

fn run(elf: &Elf<'_>, record: [u8; 48], expected: u8) -> Result<()> {
    let main = symbol(elf, "main")?;
    let snapshot = symbol(elf, "fm1_loader_id")?;
    let saved = (snapshot - RAM) as usize;
    let mut mem = Memory::new(elf)?;
    // Poison SRAM so a missing clear or a partial snapshot cannot pass.
    // Include the retained area for TIMER5's interrupt vector.
    let mut ram = vec![0xa5; 0x80000];
    ram[OFFSET..OFFSET + 48].copy_from_slice(&record);
    mem.data.push(Region {
        start: RAM,
        data: ram,
        writable: true,
    });
    // Model peripheral and interrupt registers as storage during Board init.
    for (start, size) in [(PERIPHERALS, 0x50000), (0x01ee_f000, 0x1000)] {
        mem.data.push(Region {
            start,
            data: vec![0; size],
            writable: true,
        });
    }
    for segment in elf.segments().ok_or("missing ELF segments")? {
        if segment.p_type == abi::PT_LOAD && segment.p_filesz != 0 {
            mem.data.push(Region {
                start: segment.p_paddr.try_into()?,
                data: elf.segment_data(&segment)?.to_vec(),
                writable: false,
            });
        }
    }

    let mut cpu = Cpu::new(elf.ehdr.e_entry.try_into()?);
    for _ in 0..150_000 {
        if cpu.pc == main {
            let ram = &mem.data[0].data;
            assert_eq!(ram[saved..saved + 48], record, "incomplete CRT snapshot");
            assert_eq!(ram[OFFSET..OFFSET + 48], [0; 48], "expected cleared BSS");
            // Only this fixture promises to write, but never read, these bytes.
            mem.write_only = ID..ID + 48;
            // Rust sees an immutable extern static. Even a store of the
            // same value to the snapshot is invalid once Rust runs.
            mem.read_only = snapshot..snapshot + 48;
        }
        // Board init waits on TIMER4 while the supplies settle. Run it fast
        // enough to finish those few milliseconds within the step budget.
        let count = &mut mem.data[1].data[TIMER4_CNT..TIMER4_CNT + 4];
        let next = u32::from_le_bytes(count.try_into()?).wrapping_add(24);
        count.copy_from_slice(&next.to_le_bytes());
        cpu.step(&mut mem)
            .map_err(|e| format!("PC {:#x}: {e:?}", cpu.pc))?;
        let slot = &mem.data[0].data[OFFSET..OFFSET + 48];
        if !mem.write_only.is_empty() && slot[47] != 0 {
            assert_eq!(&slot[..16], b"AC79BLIDmyapp\0\0\0");
            assert_eq!(slot[47], expected, "wrong bootloader identity");
            return Ok(());
        }
    }
    Err(format!("loader identity fixture timed out at {:#x}", cpu.pc).into())
}

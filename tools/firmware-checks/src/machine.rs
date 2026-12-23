use crate::{Elf, Result};
use elf::abi;
use fm1_core::Bus;

pub const STACK: u32 = 0x01c7_8000;
pub const RETURN: u32 = 0x0100_0000;

pub struct Region {
    pub start: u32,
    pub data: Vec<u8>,
    pub writable: bool,
}

/// Fetches come from linked executable segments. Every data access must fit
/// a declared region, including its width, alignment and write permission.
pub struct Memory {
    code: Vec<Region>,
    pub data: Vec<Region>,
    pub modeled_pc: Option<u32>,
    pub word_reads_only: bool,
    pub forbid_hw_lock: bool,
    pub write_only: std::ops::Range<u32>,
    pub read_only: std::ops::Range<u32>,
}

impl Memory {
    pub fn new(elf: &Elf<'_>) -> Result<Self> {
        // The checkpoint can only fetch from XIP until the tail jump.
        // The park check then switches to a separate SRAM-only bus.
        Self::with_code(elf, 0x0200_0000..0x020d_4000)
    }

    pub fn with_code(elf: &Elf<'_>, addresses: std::ops::Range<u64>) -> Result<Self> {
        let mut code = Vec::new();
        for segment in elf.segments().ok_or("missing ELF segments")? {
            if segment.p_type == abi::PT_LOAD
                && segment.p_flags & abi::PF_X != 0
                && addresses.contains(&segment.p_vaddr)
            {
                let mut data = elf.segment_data(&segment)?.to_vec();
                // The decoder fetches an eight-byte window at each instruction.
                data.extend([0; 8]);
                code.push(Region {
                    start: segment.p_vaddr.try_into()?,
                    data,
                    writable: false,
                });
            }
        }
        Ok(Self {
            code,
            data: Vec::new(),
            modeled_pc: None,
            word_reads_only: false,
            forbid_hw_lock: false,
            write_only: 0..0,
            read_only: 0..0,
        })
    }

    pub fn code_word(&self, address: u32) -> u32 {
        for r in &self.code {
            if let Some(i) = address.checked_sub(r.start)
                && let Some(bytes) = r.data.get(i as usize..).and_then(|b| b.get(..4))
            {
                return u32::from_le_bytes(bytes.try_into().unwrap());
            }
        }
        panic!("instruction fetch outside executable segments at {address:#x}")
    }

    fn access<const N: usize>(&mut self, address: u32, write: bool) -> &mut [u8; N] {
        assert!(
            !self.word_reads_only || (!write && N == 4),
            "checkpoint must only load the request word"
        );
        assert!(
            address.is_multiple_of(N as u32),
            "unaligned {N}-byte access at {address:#x}"
        );
        let (forbidden, op) = if write {
            (&self.read_only, "write")
        } else {
            (&self.write_only, "read")
        };
        if !forbidden.is_empty() {
            assert!(
                address >= forbidden.end || address + N as u32 <= forbidden.start,
                "unexpected {N}-byte {op} at {address:#x}"
            );
        }
        for r in &mut self.data {
            if let Some(i) = address.checked_sub(r.start)
                && let Some(bytes) = r.data.get_mut(i as usize..).and_then(|b| b.get_mut(..N))
            {
                assert!(
                    !write || r.writable,
                    "write to read-only data at {address:#x}"
                );
                return bytes.try_into().unwrap();
            }
        }
        panic!("out-of-bounds {N}-byte data access at {address:#x}")
    }
}

impl Bus for Memory {
    fn hw_lock(&mut self, core: u32, _set: bool) -> bool {
        assert!(
            !self.forbid_hw_lock,
            "CPU{core} used the shared hardware lock"
        );
        true
    }

    fn fetch32(&mut self, a: u32) -> u32 {
        // A modeled four-byte DSP operation has already written its registers.
        // Retire a four-byte identity operation through the normal PC/REP logic.
        if self.modeled_pc == Some(a) {
            0x0000_e435
        } else {
            self.code_word(a)
        }
    }
    fn read8(&mut self, a: u32) -> u8 {
        self.access::<1>(a, false)[0]
    }
    fn read16(&mut self, a: u32) -> u16 {
        u16::from_le_bytes(*self.access(a, false))
    }
    fn read32(&mut self, a: u32) -> u32 {
        u32::from_le_bytes(*self.access(a, false))
    }
    fn write8(&mut self, a: u32, v: u8) {
        *self.access(a, true) = [v];
    }
    fn write16(&mut self, a: u32, v: u16) {
        *self.access(a, true) = v.to_le_bytes();
    }
    fn write32(&mut self, a: u32, v: u32) {
        *self.access(a, true) = v.to_le_bytes();
    }
}

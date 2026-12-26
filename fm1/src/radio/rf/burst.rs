// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Section five runs entirely from SRAM with CPU0 interrupts masked.
//! Resolve the addresses and factory trims before entering that interval.

use super::super::tables::ble_rf_addr;
use super::{Bus, Trace, Trims, fields::Fields};

unsafe extern "C" {
    #[link_name = "fm1_irq_save"]
    fn save_interrupts() -> u32;
    #[link_name = "fm1_set_icfg"]
    fn restore_interrupts(saved: u32);
}

#[derive(Clone, Copy, Default)]
struct Write {
    address: u32,
    value: u32,
}

// Only commit the section if every instruction can be staged. On failure
// the caller still has its original slice and can interpret it normally.
fn prepare<'a>(
    mut code: &'a [u8],
    trims: &Trims,
    writes: &mut [Write],
) -> Option<(&'a [u8], usize, u32)> {
    let mut count = 0;
    let mut trimmed = 0;
    let mut fields = Fields::default();
    while let Some((&op, rest)) = code.split_first() {
        match op {
            0x90 => break,
            0x8b => {
                let (&[id, flags], tail) = rest.split_first_chunk()?;
                fields.push(id, flags)?;
                trimmed += 1;
                code = tail;
            }
            0..=0x7f => {
                let &address = ble_rf_addr.get(usize::from(op))?;
                // This register requires a live read to preserve bit 14.
                if address == 0x11900 {
                    return None;
                }
                let (&bytes, tail) = rest.split_first_chunk()?;
                let value = fields.apply(trims, u32::from_le_bytes(bytes), false)?;
                *writes.get_mut(count)? = Write { address, value };
                count += 1;
                fields = Fields::default();
                code = tail;
            }
            _ => return None,
        }
    }
    fields.is_empty().then_some((code, count, trimmed))
}

#[inline(never)]
pub(super) fn run<'a>(bus: &mut Bus<'_>, trims: &Trims, code: &'a [u8]) -> &'a [u8] {
    let mut writes = [Write::default(); 32];
    let Some((tail, count, trimmed)) = prepare(code, trims, &mut writes) else {
        return code;
    };
    let Some(batch) = writes.get(..count) else {
        return code;
    };
    bus.trace.operation(bus.stats.ops.wrapping_add(1));

    // Keep the call indirect so the compiler cannot move any of the loop
    // into flash. The trace and batch both live in SRAM.
    let run: fn(&mut Trace, &[Write]) = apply;
    // SAFETY: CPU0 owns the radio. The function pointer is initialized and
    // aligned. The loop only performs the prepared stores, and we restore
    // the exact interrupt state saved on entry before returning to V15.
    unsafe {
        let saved = save_interrupts();
        let apply = core::ptr::read_volatile(&raw const run);
        apply(bus.trace, batch);
        restore_interrupts(saved);
    }

    bus.stats.ops = bus.stats.ops.wrapping_add(count as u32 + trimmed);
    bus.stats.trims = bus.stats.trims.wrapping_add(trimmed);
    bus.stats.burst = count as u8;
    tail
}

#[cfg_attr(fm1, unsafe(link_section = ".data.fm1_rf_burst"))]
#[inline(never)]
fn apply(trace: &mut Trace, writes: &[Write]) {
    for (index, write) in writes.iter().enumerate() {
        trace.group(index as u32 + 1);
        trace.address(write.address);
        crate::registers::write(write.address as usize, write.value);
    }
}

#[test]
fn require_a_complete_section_before_writing() {
    let trims = Trims {
        x106: [3; 2],
        x107: [0; 7],
        x108: [0; 20],
        x187: [0; 68],
    };
    let mut writes = [Write::default(); 1];
    let code = [0x8b, 0, 0, 1, 1, 0, 0, 2, 0x90, 6];
    assert_eq!(
        prepare(&code, &trims, &mut writes),
        Some((&code[8..], 1, 1))
    );
    assert_eq!(writes[0].address, 0x11904);
    assert_eq!(writes[0].value, 0x0200_6001);
    for end in 1..8 {
        assert!(prepare(&code[..end], &trims, &mut writes).is_none());
    }
    assert!(prepare(&[0; 5], &trims, &mut writes).is_none());
    assert!(prepare(&[1; 10], &trims, &mut writes).is_none());
    assert!(prepare(&[0x8b, 0, 0, 0x90], &trims, &mut writes).is_none());
}

#[cfg(kani)]
mod proofs {
    use super::*;

    // Prove the bounds on the exact V15 fragment that the interpreter
    // sends to SRAM. Also pin its boundaries so an update cannot skip it.
    #[kani::proof]
    #[kani::unwind(24)]
    fn rf_section_five() {
        use super::super::super::tables::ble_rf_prog;
        let mut writes = [Write::default(); 32];
        assert_eq!(&ble_rf_prog[2162..2164], &[0x90, 5]);
        let (tail, count, trimmed) =
            prepare(&ble_rf_prog[2164..], &super::super::TRIMS, &mut writes)
                .expect("complete V15 section five");
        assert_eq!(tail.len(), ble_rf_prog.len() - 2259);
        assert_eq!(tail.first_chunk::<2>(), Some(&[0x90, 6]));
        assert_eq!((count, trimmed), (16, 5));
        for write in &writes[..count] {
            assert_eq!(write.address & 3, 0);
        }
    }
}

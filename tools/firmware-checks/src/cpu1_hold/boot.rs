//! Run CPU0's post-CRT bootstrap. Model the peer's reply at release so
//! failures use the real linked mailbox, hold sequence, and cleanup code.
use super::{C1_CON, DBG_EN, DBG_WR_EN, HOLD, RUN, step};
use crate::{
    Elf, Result,
    machine::{Memory, RETURN, Region, STACK},
    symbol,
};
use fm1_core::{Bus, Cpu};

const DIV: u32 = 0x10008;
pub(super) const T4_CON: u32 = 0x10800;
pub(super) const T4_CNT: u32 = 0x10804;
pub(super) const T4_PRD: u32 = 0x10808;
pub(super) const EXCEPTION: u32 = 0x01c7_fe04;
pub(super) const BOOT_PC: u32 = 0x01c7_fff8;
pub(super) const DBG_MSG: u32 = 0x01ee_e244;
const WRITE_LIMIT: u32 = 0x01ee_e348;
const PC_LIMIT: u32 = 0x01ee_e380;
const IRQ_CFG: u32 = 0x01ee_f300;
const IRQ_CLEAR: u32 = 0x01ee_f3a4;
pub(super) const RELEASE_TICK: u32 = 0xffff_f000;
const EMU_CON: u32 = 0x01ee_f2d0;
const EMU_MSG: u32 = EMU_CON + 4;
const BOUNDS: [u32; 4] = [EMU_CON + 8, EMU_CON + 12, EMU_CON + 16, EMU_CON + 20];
const SAVED: [u32; 4] = [0x4100, 0x4000, 0x2100, 0x2000];
const ACTIVE: [u32; 4] = [0x9100, 0x9000, 0x7100, 0x7000];

#[derive(Clone, Copy)]
struct Monitor {
    commit: u32,
    enabled: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Peer {
    Ready,
    Silent,
    FrozenTimer,
    WrongStack,
    WrongReply,
    FailedAfterPublication,
    StackCause,
}

pub(super) fn check(elf: &Elf<'_>, monitored: bool) -> Result<()> {
    if monitored {
        let commit = symbol(elf, "fm1_cpu1_stack_fault")? + 28;
        for enabled in [0, 8] {
            cases(elf, Some(Monitor { commit, enabled }))?;
        }
        println!("CPU1 stack: prior enable, bounds, and pending cause passed");
    } else {
        cases(elf, None)?;
        // Exercise the full fallback budget once, independent of TIMER4.
        run(elf, None, 0, true, Peer::FrozenTimer, 0)?;
    }
    println!(
        "CPU1 bootstrap: one-shot, persistent, timeout, bad context/reply, and late failure passed"
    );
    Ok(())
}

fn cases(elf: &Elf<'_>, monitor: Option<Monitor>) -> Result<()> {
    for access in [0, 1] {
        for persistent in [false, true] {
            run(elf, monitor, access, persistent, Peer::Ready, 1)?;
            run(elf, monitor, access, persistent, Peer::Silent, 0)?;
            run(elf, monitor, access, persistent, Peer::WrongStack, 2)?;
            run(elf, monitor, access, persistent, Peer::WrongReply, 3)?;
            if monitor.is_some() {
                run(elf, monitor, access, persistent, Peer::StackCause, 4)?;
            }
        }
        run(elf, monitor, access, true, Peer::FailedAfterPublication, 4)?;
    }
    Ok(())
}

fn memory(elf: &Elf<'_>, monitor: Option<Monitor>) -> Result<Memory> {
    let bss = symbol(elf, "__bss_start")?..symbol(elf, "__bss_end")?;
    let mut mem = Memory::new(elf)?;
    // The monitor selector and switch tables live in the XIP text section.
    let text = elf
        .section_header_by_name(".text")?
        .ok_or("missing .text")?;
    mem.data.push(Region {
        start: text.sh_addr.try_into()?,
        data: elf.section_data(&text)?.0.to_vec(),
        writable: false,
    });
    for (start, size, fill) in [
        (bss.start, bss.len(), 0),
        (symbol(elf, "fm1_cpu1_request")?, 64, 0xa5),
        (STACK, 0x4000, 0),
        (DIV, 4, 0),
        (T4_CON, 12, 0),
        (C1_CON, 4, 0),
        (DBG_WR_EN, 12, 0),
        (DBG_EN, 4, 0xff),
        (WRITE_LIMIT, 4, 0),
        (PC_LIMIT, 16, 0),
        (IRQ_CFG, 128, 0xff),
        (IRQ_CLEAR, 4, 0),
        (EXCEPTION, 4, 0),
        (BOOT_PC, 4, 0),
    ] {
        mem.data.push(Region {
            start,
            data: vec![fill; size],
            writable: true,
        });
    }
    if let Some(monitor) = monitor {
        // CPU0 may invalidate only the last word of the NOLOAD record.
        for (start, size) in [(monitor.commit, 4), (EMU_CON, 24)] {
            mem.data.push(Region {
                start,
                data: vec![0xff; size],
                writable: true,
            });
        }
        mem.write32(EMU_CON, 0x10 | monitor.enabled);
        mem.write32(EMU_MSG, 1);
        for (address, value) in BOUNDS.into_iter().zip(SAVED) {
            mem.write32(address, value);
        }
    }
    Ok(mem)
}

/// Check CPU0's launch state, then supply the requested peer behavior.
fn release(elf: &Elf<'_>, mem: &mut Memory, peer: Peer, monitor: Option<Monitor>) -> Result<u32> {
    assert_eq!(mem.read32(BOOT_PC), symbol(elf, "__fm1_cpu1_boot_entry")?);
    assert_eq!(
        mem.read32(EXCEPTION),
        symbol(elf, "__fm1_cpu1_boot_exception")?
    );
    assert_eq!(mem.read32(DIV) & 8, 8);
    assert_eq!(mem.read32(T4_CON), 0x4009);
    assert_eq!(mem.read32(T4_CNT), 0);
    assert_eq!(mem.read32(T4_PRD), u32::MAX);
    for high in [PC_LIMIT, PC_LIMIT + 8] {
        assert_eq!(mem.read32(high), u32::MAX);
        assert_eq!(mem.read32(high + 4), 0);
    }
    assert_eq!(mem.read32(IRQ_CLEAR), 0xff);
    assert!((0..32).all(|i| mem.read32(IRQ_CFG + 4 * i) == 0));

    // ROM may close the debug box. Restoration must reopen it.
    mem.write32(DBG_WR_EN, 0);
    // Cross TIMER4 rollover during the bounded wait for a silent peer.
    mem.write32(T4_CNT, RELEASE_TICK);
    if let Some(monitor) = monitor {
        assert_eq!(mem.read32(monitor.commit), 0, "stale stack record");
        // Model CPU1 arming the monitor. Preserve an unrelated control
        // change when CPU0 later restores only the original enable bit.
        mem.read_only = 0..0;
        mem.write32(EMU_CON, 0x28);
        mem.write32(EMU_MSG, 1 | (u32::from(peer == Peer::StackCause) << 3));
        for (address, value) in BOUNDS.into_iter().zip(ACTIVE) {
            mem.write32(address, value);
        }
    }

    let response = symbol(elf, "fm1_cpu1_response")?;
    assert_eq!(mem.read32(response), 0, "stale reply at release");
    let challenge = mem.read32(symbol(elf, "fm1_cpu1_request")?);
    assert_ne!(challenge, 0xa5a5_a5a5, "stale boot challenge");
    let expected = challenge.rotate_left(7) ^ 0xac791;
    assert_ne!(expected >> 31, 0);
    if !matches!(peer, Peer::Silent | Peer::FrozenTimer) {
        let user = symbol(elf, "__fm1_cpu1_boot_usp")?;
        let sp = user ^ (u32::from(peer == Peer::WrongStack) << 21);
        mem.write32(response + 4, 1);
        mem.write32(response + 8, user);
        mem.write32(response + 12, sp);
        mem.write32(response + 16, symbol(elf, "fm1_cpu1_sstack_top")?);
        mem.write32(response, expected ^ u32::from(peer == Peer::WrongReply));
    }
    Ok(expected)
}

fn run(
    elf: &Elf<'_>,
    monitor: Option<Monitor>,
    access: u32,
    persistent: bool,
    peer: Peer,
    status: u32,
) -> Result<()> {
    let response = symbol(elf, "fm1_cpu1_response")?;
    let live = symbol(elf, "fm1_cpu1_live_reply")?;
    let vector = symbol(elf, "__fm1_cpu1_boot_exception")?;
    let mut mem = memory(elf, monitor)?;
    // Distinct retained values catch swapped registers and partial restores.
    let saved = [
        (DIV, 0x13),
        (BOOT_PC, 0x1234),
        (WRITE_LIMIT, 0x0f),
        (DBG_WR_EN, access),
        (PC_LIMIT, 0x5000),
        (PC_LIMIT + 4, 0x4000),
        (PC_LIMIT + 8, 0x3000),
        (PC_LIMIT + 12, 0x2000),
    ];
    for (address, value) in saved {
        mem.write32(address, value);
    }
    mem.write32(T4_CNT, 0x1234);
    mem.write32(EXCEPTION, 0x5678);
    mem.write32(DBG_MSG, 0x100); // Retained cause from before this launch.
    mem.write32(C1_CON, HOLD);
    let mut cpu = Cpu::new(symbol(elf, "fm1_cpu1_probe_run")?);
    cpu.sp = symbol(elf, "__stack_top")?;
    cpu.rets = RETURN;
    cpu.regs[0] = u32::from(persistent);
    let mut changes = Vec::new();
    let mut expected = 0;
    let poll = symbol(elf, "fm1_cpu1_reply")?;
    let mut polls = 0;
    let budget = if peer == Peer::FrozenTimer {
        20_000_000
    } else {
        8192
    };
    for _ in 0..budget {
        if cpu.pc == poll {
            polls += 1;
        }
        let previous = mem.read32(C1_CON);
        // CPU0 may only change the bounds after hold, with the monitor off.
        if monitor.is_some() {
            mem.read_only = if previous != HOLD {
                EMU_CON..EMU_CON + 24
            } else if mem.read32(EMU_CON) & 8 != 0 {
                BOUNDS[0]..EMU_CON + 24
            } else {
                0..0
            };
        }
        let vectors = (mem.read32(EXCEPTION), mem.read32(BOOT_PC));
        step(&mut cpu, &mut mem)?;
        assert!(!cpu.ie, "interrupts enabled during bootstrap");
        if vectors != (mem.read32(EXCEPTION), mem.read32(BOOT_PC)) {
            assert_eq!(mem.read32(DBG_WR_EN), 1);
            assert_eq!(mem.read32(WRITE_LIMIT) & 4, 0, "protected vector write");
        }
        let control = mem.read32(C1_CON);
        if previous != control {
            changes.push(control);
        }
        if persistent && peer == Peer::WrongStack && previous != HOLD && control == HOLD {
            // Model a transient bit-21 misread. A good second sample cannot
            // turn a rejected launch into a successful, running worker.
            mem.write32(response + 12, symbol(elf, "__fm1_cpu1_boot_usp")?);
        }
        if previous != RUN && control == RUN {
            expected = release(elf, &mut mem, peer, monitor)?;
        }
        if control == RUN && peer == Peer::Silent {
            let count = mem.read32(T4_CNT);
            mem.write32(T4_CNT, count.wrapping_add(256));
        }
        if mem.read32(live) != 0 {
            assert!(persistent && matches!(peer, Peer::Ready | Peer::FailedAfterPublication));
            if peer == Peer::FailedAfterPublication {
                mem.write32(response, 4);
            }
        }
        if cpu.pc == RETURN {
            break;
        }
    }
    assert_eq!(cpu.pc, RETURN, "bootstrap exceeded budget for {peer:?}");
    assert_eq!(cpu.sp, symbol(elf, "__stack_top")?);
    assert_eq!(cpu.regs[0], status, "wrong boot status for {peer:?}");
    if peer == Peer::Silent {
        assert!(mem.read32(T4_CNT).wrapping_sub(RELEASE_TICK) >= 480_000);
    }
    if peer == Peer::FrozenTimer {
        assert_eq!(polls, 1_000_000);
    }
    let keep = persistent && peer == Peer::Ready;
    let states = [HOLD | RUN, RUN, HOLD | RUN, HOLD];
    assert_eq!(changes, states[..if keep { 2 } else { 4 }]);
    assert_eq!(mem.read32(live), if keep { expected } else { 0 });
    assert_eq!(mem.read32(EXCEPTION), if keep { vector } else { 0x5678 });
    assert_eq!(mem.read32(DBG_EN), u32::MAX);
    assert_eq!(mem.read32(T4_CON), 0x4000);
    if let Some(monitor) = monitor {
        let enabled = if keep { 8 } else { monitor.enabled };
        assert_eq!(mem.read32(EMU_CON), 0x20 | enabled);
        assert_eq!(
            BOUNDS.map(|a| mem.read32(a)),
            if keep { ACTIVE } else { SAVED }
        );
    }
    for (address, value) in saved {
        assert_eq!(mem.read32(address), value, "restore {address:#x}");
    }
    Ok(())
}

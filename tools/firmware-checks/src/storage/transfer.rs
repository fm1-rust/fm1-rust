//! Run the linked CPU0 transaction against a scripted peer and SPI NOR.
//! SRAM code, a small stack, and the exact page payload are the only memory
//! mapped. Peripheral accesses and synchronization must match in order.
use super::{ACK, REQUEST};
use crate::{
    Elf, Result,
    machine::{Memory, RETURN, Region, STACK},
    symbol,
};
use fm1_core::{Bus, Cpu};
use std::collections::VecDeque;

const PAGE: u32 = STACK + 0x100;
const PAYLOAD: [u8; 3] = [0x80, 0x00, 0xff];
const SFC: u32 = 0x40200;
const MUX: u32 = 0x5101c;
const OUT: u32 = 0x500c0;
const DIR: u32 = 0x500c8;
const SPI: u32 = 0x11c00;
const BAUD: u32 = 0x11c04;
const BUF: u32 = 0x11c08;
const TICKS: u32 = 0x10804;

#[derive(Debug, PartialEq)]
enum Event {
    Read(u32, u32),
    Write(u32, u32),
    Csync,
    Ssync,
}
use Event::*;

struct Flash {
    mem: Memory,
    ram: core::ops::Range<u32>,
    events: VecDeque<Event>,
    spi: u32,
}

impl Bus for Flash {
    fn fetch32(&mut self, addr: u32) -> u32 {
        // fm1-core scans up to eight instructions past a call when checking
        // flag use, even when reset never returns. Pad decoder lookahead
        // only. The step loop checks every executed PC against the real end.
        if (self.ram.end..self.ram.end + 64).contains(&addr) {
            return 0;
        }
        self.mem.code_word(addr)
    }
    fn read8(&mut self, addr: u32) -> u8 {
        self.mem.read8(addr)
    }
    fn read16(&mut self, addr: u32) -> u16 {
        self.mem.read16(addr)
    }
    fn read32(&mut self, addr: u32) -> u32 {
        if (STACK - 1024..STACK).contains(&addr) || self.ram.contains(&addr) {
            return self.mem.read32(addr);
        }
        match self.events.pop_front() {
            Some(Read(expected, value)) if expected == addr => value,
            event => panic!("CPU0 read {addr:#x}, expected {event:#x?}"),
        }
    }
    fn write8(&mut self, addr: u32, value: u8) {
        self.mem.write8(addr, value);
    }
    fn write16(&mut self, addr: u32, value: u16) {
        self.mem.write16(addr, value);
    }
    fn write32(&mut self, addr: u32, value: u32) {
        if (STACK - 1024..STACK).contains(&addr) {
            self.mem.write32(addr, value);
        } else {
            assert_eq!(self.events.pop_front(), Some(Write(addr, value)));
        }
    }
}

impl Flash {
    // One active-low PD0 pulse per command. SPI0 clears pending (bit 15)
    // by writing bit 14. Simulate one poll before each byte completes.
    fn command(&mut self, tx: &[u8], rx: &[u8]) {
        let q = &mut self.events;
        q.extend([Read(OUT, 0xa5), Write(OUT, 0xa4), Csync]);
        for (i, byte) in tx.iter().chain(rx).enumerate() {
            let receive = i >= tx.len();
            let control = if receive { 0x1029 } else { 0x0029 };
            let send = if receive { 255 } else { u32::from(*byte) };
            let done = control | 0x8000;
            q.extend([
                Read(SPI, self.spi),
                Write(SPI, control),
                Write(BUF, send),
                Csync,
                Read(SPI, control),
                Read(SPI, done),
            ]);
            if receive {
                q.push_back(Read(BUF, u32::from(*byte)));
            }
            self.spi = control & !8;
            q.extend([Read(SPI, done), Write(SPI, self.spi | 0xc000)]);
        }
        q.extend([Read(OUT, 0xa4), Write(OUT, 0xa5), Csync]);
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Case {
    Probe(u8),
    Held,
    ContinuousRead,
    ReadPage,
    Program,
    Erase,
    Rejected,
    StuckBusy,
    StuckSpi,
    NoAck,
    StaleAck,
}
use Case::*;

pub(super) fn check(elf: &Elf<'_>) -> Result<()> {
    // ABI operation, flash offset, status. The deliberately distinct
    // address bytes and odd payload length catch byte-order and width errors.
    for (case, op, address, result) in [
        (Probe(0x85), 0, 0, 0),
        (Probe(0xb3), 0, 0, 0),
        (Probe(0xff), 0, 0, 2),
        (Held, 0, 0, 0),
        (ContinuousRead, 0, 0, 2),
        (ReadPage, 1, 0xd_8123, 0),
        (Program, 2, 0xd_8123, 0),
        (Erase, 3, 0xd_9000, 0),
        (Rejected, 2, 0xd_8123, 3),
        (StuckBusy, 3, 0xd_9000, 0),
        (StuckSpi, 0, 0, 0),
        (NoAck, 0, 0, 1),
        (StaleAck, 0, 0, 1),
    ] {
        run(elf, case, op, address, result, &PAYLOAD)?;
    }
    // Compare both rendezvous policies on a full page. A stale or absent
    // acknowledgment must leave the NOR untouched under either policy.
    let page: Vec<_> = (0..=u8::MAX).collect();
    for (case, op) in [(ReadPage, 1), (Program, 2), (ReadPage, 5), (Program, 6)] {
        run(elf, case, op, 0xd_8f00, 0, &page)?;
        run(elf, NoAck, op, 0xd_8f00, 1, &page)?;
        run(elf, StaleAck, op, 0xd_8f00, 1, &page)?;
    }
    Ok(())
}

fn run(
    elf: &Elf<'_>,
    case: Case,
    op: u32,
    address: u32,
    result: u32,
    payload: &[u8],
) -> Result<()> {
    let mut mem = Memory::with_code(elf, 0x01c0_0000..0x01c8_0000)?;
    mem.data.push(Region {
        start: STACK - 1024,
        data: vec![0; 1024],
        writable: true,
    });
    let reading = matches!(op, 1 | 5);
    let len = if reading || matches!(op, 2 | 6) {
        u32::try_from(payload.len())?
    } else {
        0
    };
    if len != 0 {
        mem.data.push(Region {
            start: PAGE,
            data: if reading {
                payload.iter().map(|b| !b).collect()
            } else {
                payload.to_vec()
            },
            writable: reading,
        });
    }
    // LLVM can lower the peer dispatch to a table of branch offsets or
    // destinations. Only allow data reads from the copied SRAM code.
    let ram = symbol(elf, "__fm1_storage_ram_start")?..symbol(elf, "__fm1_storage_ram_end")?;
    mem.data.push(Region {
        start: ram.start,
        data: ram.clone().map(|addr| mem.code_word(addr) as u8).collect(),
        writable: false,
    });
    let mut bus = Flash {
        mem,
        ram,
        events: VecDeque::new(),
        spi: 0x1029,
    };
    let request = symbol(elf, "fm1_storage_park_request")?;
    let ack = symbol(elf, "fm1_storage_park_ack")?;
    let live = symbol(elf, "fm1_cpu1_live_reply")?;
    let reset = matches!(case, StuckBusy | StuckSpi);
    let q = &mut bus.events;
    // TIMER4 runs at 24 MHz. The two try operations wait 250 us, all
    // others wait 5 ms. A single deadline spans both waits and a wrap.
    let peer_ticks = if matches!(op, 5 | 6) { 6_000 } else { 120_000 };
    // Starting at MAX, the first tick after wrap has elapsed time 1.
    // Check the last permitted poll and the first expired one.
    let expired = peer_ticks - 1;
    q.push_back(Csync);
    if case == Held {
        q.extend([Read(live, 0), Read(0x01ee_e004, 2)]);
        transfer(&mut bus, case, address, payload);
    } else {
        // A peer outside the managed bootstrap still needs to acknowledge
        // if its hardware reports RUN with HOLD clear.
        if case == NoAck {
            q.extend([Read(live, 0), Read(0x01ee_e004, 8)]);
        } else {
            q.push_back(Read(live, 1));
        }
        q.extend([Read(TICKS, u32::MAX), Read(TICKS, 0)]);
        if case == StaleAck {
            q.extend([
                Read(ack, ACK),
                Read(TICKS, expired - 1),
                Read(ack, ACK),
                Read(TICKS, expired),
            ]);
        } else {
            q.extend([Read(ack, 0), Write(request, REQUEST), Csync, Read(TICKS, 1)]);
            if case == NoAck {
                q.extend([
                    Read(ack, 0),
                    Read(TICKS, expired - 1),
                    Read(ack, 0),
                    Read(TICKS, expired),
                ]);
            } else {
                q.extend([Read(ack, ACK), Ssync, Csync]);
                transfer(&mut bus, case, address, payload);
            }
            if !reset {
                bus.events.extend([Ssync, Csync, Write(request, 0), Csync]);
            }
        }
    }
    if !reset {
        bus.events.push_back(Csync);
    }
    let mut cpu = Cpu::new(symbol(elf, "fm1_storage_ram_transfer")?);
    cpu.sp = STACK;
    cpu.rets = RETURN;
    cpu.regs[..4].copy_from_slice(&[op, address, PAGE, len]);
    let icfg = if case == ReadPage { 0x4000 } else { 0x4300 };
    cpu.sreg_store[0] = icfg;
    cpu.ie = icfg & 0x200 != 0;
    // A missing SPI completion exercises the full 100,001 status reads.
    let budget = if case == StuckSpi { 1_000_000 } else { 20_000 };
    for _ in 0..budget {
        let pc = cpu.pc;
        assert!(bus.ram.contains(&pc), "{case:?} escaped SRAM at {pc:#x}");
        let remaining = bus.events.len();
        match bus.mem.code_word(pc) as u16 {
            0x0020 => assert_eq!(bus.events.pop_front(), Some(Csync)),
            0x0022 => assert_eq!(bus.events.pop_front(), Some(Ssync)),
            _ => (),
        }
        cpu.step(&mut bus)
            .map_err(|err| format!("{case:?} at {pc:#x}: {err:?}"))?;
        if remaining != bus.events.len() {
            if reset || !bus.events.is_empty() {
                assert_eq!(cpu.sreg_store[0], 0x4000);
                assert!(!cpu.ie);
            } else {
                assert_eq!(cpu.sreg_store[0], icfg);
            }
        }
        if cpu.pc == RETURN {
            assert!(!reset && bus.events.is_empty(), "early return in {case:?}");
            assert_eq!((cpu.regs[0], cpu.sp), (result, STACK), "{case:?}");
            assert_eq!(cpu.ie, icfg & 0x200 != 0);
            if case == ReadPage {
                assert_eq!(bus.mem.data[1].data, payload);
            }
            return Ok(());
        }
        if reset && bus.events.is_empty() && cpu.pc == pc {
            return Ok(());
        }
    }
    Err(format!("{case:?} exceeded instruction budget").into())
}

fn transfer(bus: &mut Flash, case: Case, address: u32, payload: &[u8]) {
    if case == ContinuousRead {
        bus.events.push_back(Read(SFC, 0x401));
        return;
    }
    // Retained register values must survive the temporary switch to SPI0.
    let sfc = 0x0098_03b5;
    bus.events.extend([
        Read(SFC, sfc),
        Read(0x4020c, 0x4000),
        Read(0x01ee_e008, 0x4000),
        Read(SFC, sfc),
        Read(MUX, 0x61),
        Read(SPI, 0x21),
        Read(BAUD, 7),
        Read(OUT, 0xa4),
        Read(DIR, 0x51),
        Read(OUT, 0xa4),
        Write(OUT, 0xa5),
        Read(DIR, 0x51),
        Write(DIR, 0x50),
        Csync,
        Write(SFC, 0),
        Write(MUX, 0x41),
        Write(SPI, 0),
        Write(BAUD, 3),
        Write(SPI, 0x5029),
        Csync,
    ]);
    let [_, hi, mid, lo] = address.to_be_bytes();
    match case {
        Probe(id) => bus.command(&[0x9f], &[id, 0x60, 0x14]),
        Held => bus.command(&[0x9f], &[0x85, 0x60, 0x14]),
        StuckSpi => {
            bus.events.extend([
                Read(OUT, 0xa5),
                Write(OUT, 0xa4),
                Csync,
                Read(SPI, 0x1029),
                Write(SPI, 0x29),
                Write(BUF, 0x9f),
                Csync,
            ]);
            bus.events.extend((0..=100_000).map(|_| Read(SPI, 0x29)));
            expect_reset(bus, 0xa4);
            return;
        }
        ReadPage => bus.command(&[3, hi, mid, lo], payload),
        Program | Erase | Rejected | StuckBusy => {
            bus.command(&[6], &[]);
            bus.command(&[5], &[if case == Rejected { 1 } else { 2 }]);
            match case {
                Program => {
                    let mut tx = vec![2, hi, mid, lo];
                    tx.extend_from_slice(payload);
                    bus.command(&tx, &[]);
                }
                Erase | StuckBusy => bus.command(&[0x20, 0x0d, 0x90, 0], &[]),
                _ => (),
            }
            // Even rejected writes require an idle status before WRDI and
            // restoration. A part still busy at 2 seconds forces a reset.
            bus.events.push_back(Read(TICKS, 0));
            bus.command(&[5], &[1]);
            if case == StuckBusy {
                bus.events.push_back(Read(TICKS, 48_000_000));
                expect_reset(bus, 0xa5);
                return;
            }
            // Even a brief rendezvous must wait for the NOR after issue.
            bus.events.push_back(Read(TICKS, 47_999_999));
            bus.command(&[5], &[0]);
            bus.command(&[4], &[]);
        }
        NoAck | StaleAck | ContinuousRead => unreachable!(),
    }
    bus.events.extend([
        Write(SPI, 0),
        Write(BAUD, 7),
        Write(MUX, 0x61),
        Write(SPI, 0x21),
        Csync,
        Write(SFC, sfc),
        Csync,
        Read(OUT, 0xa5),
        Write(OUT, 0xa4),
        Read(DIR, 0x50),
        Write(DIR, 0x51),
        Csync,
    ]);
}

fn expect_reset(bus: &mut Flash, out: u32) {
    // Deassert CS even after an incomplete byte. Neither restoring XIP
    // nor releasing the peer is permitted when NOR state is unknown.
    bus.events.extend([
        Read(OUT, out),
        Write(OUT, 0xa5),
        Csync,
        Read(TICKS, 0),
        Read(TICKS, 48_000_000),
        Read(0x10000, 1),
        Write(0x10000, 17),
        Csync,
    ]);
}

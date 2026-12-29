//! One-step induction over every aligned prefix, independent register
//! inputs, time across rollover, missed interrupt and late cancellation.
//! Derive expected events from the synthetic producer, not from Pump.
use super::super::*;
use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU16, Ordering::Relaxed};

static LATE: AtomicBool = AtomicBool::new(false);
static EDGE: AtomicBool = AtomicBool::new(false);
static STATUS: AtomicU8 = AtomicU8::new(0);
static COUNT_IN: AtomicU16 = AtomicU16::new(0);
static PREFIX: AtomicU8 = AtomicU8::new(0);
static FAILURE: AtomicU8 = AtomicU8::new(0);
static COPIED: AtomicBool = AtomicBool::new(false);
static RELEASED: AtomicBool = AtomicBool::new(false);
static REARM: AtomicBool = AtomicBool::new(false);
static RESET: AtomicBool = AtomicBool::new(false);
static POLLED: AtomicBool = AtomicBool::new(false);
fn rd_stub(reg: u8) -> Result<u8, Error> {
    assert!(!LATE.load(Relaxed));
    let [lo, hi] = COUNT_IN.load(Relaxed).to_le_bytes();
    Ok(match reg {
        INTR_RX | INTR_TX => {
            if EDGE.load(Relaxed) {
                EP1
            } else {
                0
            }
        }
        RXCSR | TXCSR => {
            POLLED.store(true, Relaxed);
            STATUS.load(Relaxed)
        }
        COUNT => lo,
        _ => {
            assert_eq!(reg, COUNT + 1);
            hi
        }
    })
}
fn wr_stub(reg: u8, x: u8) -> Result<(), Error> {
    assert!(!LATE.load(Relaxed));
    let fail = FAILURE.load(Relaxed);
    if reg == RXCSR && x == 0x10 {
        assert!(COPIED.load(Relaxed));
        if fail == 1 {
            return Err(Error::RegisterTimeout {
                register: reg,
                write: true,
            });
        }
        assert!(!RELEASED.swap(true, Relaxed));
    } else if (reg == RXCSR && x == 0x20) || (reg == TXCSR && x == 1) {
        if COPIED.load(Relaxed) {
            assert!(RELEASED.load(Relaxed));
        }
        assert!(!REARM.swap(true, Relaxed));
        if fail == 2 {
            return Err(Error::RegisterTimeout {
                register: reg,
                write: true,
            });
        }
    } else {
        assert_eq!((reg, x), (RX_ENABLE, 0));
    }
    Ok(())
}
fn store(start: usize, end: usize) -> Result<(), Error> {
    assert!(!LATE.load(Relaxed));
    assert_eq!(STATUS.load(Relaxed) & 0x6d, 1);
    assert_eq!(COUNT_IN.load(Relaxed), 64);
    assert_eq!(start, usize::from(PREFIX.load(Relaxed)) * 64);
    assert!(end == start + 64 && end <= 4096);
    assert!(!COPIED.swap(true, Relaxed));
    Ok(())
}
fn now() -> u32 {
    37
}
fn connected(_: usize) -> u32 {
    1 << 16
}
fn mask(a: usize, x: u32) {
    assert!(!LATE.load(Relaxed));
    assert_eq!((a, x), (CON0, SIEIE));
}
fn stop_bus() {
    assert!(!LATE.load(Relaxed));
    RESET.store(true, Relaxed);
}
fn active(step: Step, prefix: u8, age: u32) -> Pump {
    let mut p = Pump::EMPTY;
    p.phase = Phase::Armed;
    p.command.step = step;
    p.limit = 4096;
    p.used = usize::from(prefix) * 64;
    p.ticks = Timers::CRYSTAL_HZ / 2;
    p.start = now().wrapping_sub(age);
    p.retries = 15;
    PREFIX.store(prefix, Relaxed);
    p
}

#[kani::proof]
#[kani::stub(rd, rd_stub)]
#[kani::stub(wr, wr_stub)]
#[kani::stub(store_packet, store)]
#[kani::stub(cycles, now)]
#[kani::stub(read, connected)]
#[kani::stub(clear, mask)]
#[kani::stub(detach, stop_bus)]
fn irq_induction_every_data_prefix() {
    let k = kani::any::<u8>();
    kani::assume(k < 64);
    let age = kani::any::<u32>();
    let mut p = active(Step::Data, k, age);
    let irq = kani::any();
    let edge = kani::any();
    let n = kani::any::<u16>();
    let csr = kani::any::<u8>();
    let fail = kani::any::<u8>();
    let cancel = kani::any();
    let retries = kani::any::<u8>();
    kani::assume(retries <= 15);
    p.retries = retries;
    EDGE.store(edge, Relaxed);
    COUNT_IN.store(n, Relaxed);
    STATUS.store(csr, Relaxed);
    FAILURE.store(fail, Relaxed);
    if cancel {
        assert!(p.revoke().0);
        LATE.store(true, Relaxed);
    }
    assert!(p.service(irq).is_none());
    let inspected = !cancel
        && if irq {
            edge
        } else {
            age >= Timers::CRYSTAL_HZ / 125
        };
    let copy = inspected && csr & 0x6d == 1 && n == 64;
    let release = copy && fail != 1;
    let retry = inspected
        && csr & 0x40 == 0
        && csr & 12 != 0
        && retries != 0
        && age < Timers::CRYSTAL_HZ / 2;
    assert_eq!(POLLED.load(Relaxed), inspected);
    assert_eq!(COPIED.load(Relaxed), copy);
    assert_eq!(RELEASED.load(Relaxed), release);
    assert_eq!(REARM.load(Relaxed), release || retry);
    assert_eq!(p.used, (usize::from(k) + usize::from(release)) * 64);
    assert_eq!(p.command.step == Step::Csw, release && k == 63);
    assert_eq!(p.stats.irq_packets, u32::from(irq && release));
    assert_eq!(p.stats.assisted_packets, u32::from(!irq && release));
    assert!(!matches!(p.phase, Phase::Done(Ok(()))));
    assert_eq!(RESET.load(Relaxed), matches!(p.phase, Phase::Done(Err(_))));
    if release || retry {
        assert_eq!(p.phase == Phase::Armed, fail != 2);
        if retry {
            assert_eq!(p.start, now().wrapping_sub(age));
        }
    }
    if inspected && !release && !retry && (age >= Timers::CRYSTAL_HZ / 2 || csr & 0x4d == 1) {
        assert!(RESET.load(Relaxed));
    }
    kani::cover!(release && k == 31);
    kani::cover!(release && k == 63 && fail != 2);
    kani::cover!(release && k == 63 && fail == 2);
    kani::cover!(cancel && edge && k == 63);
    kani::cover!(retry && age > 37 && fail != 2);
    kani::cover!(inspected && !irq && !edge && release);
    kani::cover!(copy && !release);
    let used = p.used;
    assert_eq!(p.revoke().0, !cancel);
    LATE.store(true, Relaxed);
    assert!(p.service(true).is_none());
    assert!(p.service(false).is_none());
    assert_eq!(used, p.used);
}

// A silent peer must reach Done(Err) at the first independent tick on
// or after the deadline, assuming TIMER4 advances and no full wrap is
// missed. A NAK/error retry cannot extend the original deadline.
#[kani::proof]
#[kani::stub(rd, rd_stub)]
#[kani::stub(wr, wr_stub)]
#[kani::stub(store_packet, store)]
#[kani::stub(cycles, now)]
#[kani::stub(read, connected)]
#[kani::stub(clear, mask)]
#[kani::stub(detach, stop_bus)]
fn irq_watchdog_and_retries_preserve_deadline() {
    let phase = kani::any::<u8>();
    let tx = phase == 0;
    let status = phase == 1;
    let retry = kani::any();
    let csr = match (tx, retry) {
        (true, true) => 0x80,
        (true, false) => 1,
        (false, true) => 4,
        (false, false) => 0x20,
    };
    STATUS.store(csr, Relaxed);
    let age = kani::any::<u32>();
    let mut p = active(
        if tx {
            Step::Cbw
        } else if status {
            Step::Csw
        } else {
            Step::Data
        },
        if status { 64 } else { 0 },
        age,
    );
    let old = p.start;
    assert!(p.service(false).is_none());
    let expired = age >= Timers::CRYSTAL_HZ / 2;
    assert_eq!(p.start, old);
    assert_eq!(p.phase == Phase::Armed, !expired);
    assert_eq!(RESET.load(Relaxed), expired);
    assert_eq!(
        REARM.load(Relaxed),
        retry && !expired && age >= Timers::CRYSTAL_HZ / 125
    );
    assert!(!COPIED.load(Relaxed));
    if expired {
        assert!(matches!(
            p.phase,
            Phase::Done(Err(Error::PacketTimeout { .. }))
        ));
        LATE.store(true, Relaxed);
        assert!(p.service(true).is_none());
    }
    kani::cover!(expired && tx && retry);
    kani::cover!(expired && status && !retry);
    kani::cover!(expired && !tx && !status);
    kani::cover!(!expired && REARM.load(Relaxed));
}

#[kani::proof]
#[kani::unwind(33)]
fn irq_cbw_is_only_a_read_of_the_requested_extent() {
    let lba = kani::any::<u32>();
    let tag = kani::any::<u32>();
    let w = wrapper(lba, tag);
    assert_eq!(&w[0..4], b"USBC");
    assert_eq!(u32::from_le_bytes([w[4], w[5], w[6], w[7]]), tag);
    assert_eq!(u32::from_le_bytes([w[8], w[9], w[10], w[11]]), 4096);
    assert_eq!(w[12..17], [0x80, 0, 10, 0x28, 0]);
    assert_eq!(u32::from_be_bytes([w[17], w[18], w[19], w[20]]), lba);
    assert_eq!(w[21..24], [0, 0, 8]);
    assert_eq!(w[24..], [0; 7]);
    kani::cover!(lba == u32::MAX - 7);
}

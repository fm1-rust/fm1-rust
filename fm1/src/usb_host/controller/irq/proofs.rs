//! Model one serialized CPU0 service step followed by revocation and
//! late events. The endpoint and its read-to-clear cause can
//! disagree. Assume the existing hardware contract for a clean ready bit
//! and SSYNC. The model checks when a copy is authorized, not physical DMA.
#![expect(dead_code, reason = "Kani selects register stubs by name.")]

use super::*;
use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU16, Ordering::Relaxed};

static STATUS: AtomicU8 = AtomicU8::new(0);
static COUNT_IN: AtomicU16 = AtomicU16::new(0);
static CAUSE: AtomicBool = AtomicBool::new(false);
static COPIED: AtomicBool = AtomicBool::new(false);
static RELEASED: AtomicBool = AtomicBool::new(false);
static REQUESTED: AtomicBool = AtomicBool::new(false);
static LATE: AtomicBool = AtomicBool::new(false);
static FAILED_RELEASE: AtomicBool = AtomicBool::new(false);
static RESET: AtomicBool = AtomicBool::new(false);

fn status(reg: u8) -> Result<u8, Error> {
    assert!(!LATE.load(Relaxed));
    let [lo, hi] = COUNT_IN.load(Relaxed).to_le_bytes();
    Ok(match reg {
        INTR_RX => {
            if CAUSE.load(Relaxed) {
                EP1
            } else {
                0
            }
        }
        RXCSR => STATUS.load(Relaxed),
        COUNT => lo,
        _ => {
            assert_eq!(reg, COUNT + 1);
            hi
        }
    })
}

fn copy(start: usize, end: usize) -> Result<(), Error> {
    assert!(!LATE.load(Relaxed));
    assert!(start <= end && end <= BATCH);
    assert!(end.wrapping_sub(start) <= 64);
    assert_eq!(end.wrapping_sub(start), usize::from(COUNT_IN.load(Relaxed)));
    assert_eq!(STATUS.load(Relaxed) & 0x4d, 1);
    assert!(!COPIED.swap(true, Relaxed));
    Ok(())
}

fn command(reg: u8, value: u8) -> Result<(), Error> {
    assert!(!LATE.load(Relaxed));
    match (reg, value) {
        (RXCSR, 0x10) => {
            assert!(COPIED.load(Relaxed));
            if FAILED_RELEASE.load(Relaxed) {
                return Err(Error::RegisterTimeout {
                    register: reg,
                    write: true,
                });
            }
            assert!(!RELEASED.swap(true, Relaxed));
        }
        (RXCSR, 0x20) => {
            if COPIED.load(Relaxed) {
                assert!(RELEASED.load(Relaxed));
            }
            assert!(!REQUESTED.swap(true, Relaxed));
        }
        _ => assert_eq!((reg, value), (RX_ENABLE, 0)),
    }
    Ok(())
}

fn now() -> u32 {
    Timers::CRYSTAL_HZ
}
fn connected(_: usize) -> u32 {
    1 << 16
}
fn mask(addr: usize, bits: u32) {
    assert!(!LATE.load(Relaxed));
    assert_eq!((addr, bits), (CON0, SIEIE));
}
fn reset() {
    assert!(!LATE.load(Relaxed));
    RESET.store(true, Relaxed);
}

#[kani::proof]
#[kani::stub(rd, status)]
#[kani::stub(wr, command)]
#[kani::stub(store_packet, copy)]
#[kani::stub(cycles, now)]
#[kani::stub(read, connected)]
#[kani::stub(clear, mask)]
#[kani::stub(detach, reset)]
fn irq_step_and_late_vector() {
    let csr = kani::any::<u8>();
    let count = kani::any::<u16>();
    let edge = kani::any();
    let failed = kani::any();
    let irq = kani::any();
    let expired = kani::any();
    STATUS.store(csr, Relaxed);
    COUNT_IN.store(count, Relaxed);
    CAUSE.store(edge, Relaxed);
    FAILED_RELEASE.store(failed, Relaxed);
    let mut p = Pump::EMPTY;
    p.phase = Phase::Armed;
    p.ticks = Timers::CRYSTAL_HZ / 2;
    p.start = if expired {
        0
    } else {
        now().wrapping_sub(Timers::CRYSTAL_HZ / 10)
    };
    p.limit = 128;
    p.retries = if kani::any() { 0 } else { 15 };
    let retry = p.retries != 0;
    p.used = if kani::any() { 64 } else { 0 };
    let before = p.used;
    let cancel = kani::any();
    if cancel {
        assert!(p.revoke().0);
        LATE.store(true, Relaxed);
    }
    assert!(p.service(irq).is_none());
    let inspected = !cancel && (edge || !irq);
    let clean = inspected && csr & 0x4d == 1;
    let copied = clean && count <= 64;
    let released = copied && !failed;
    let rearm = released && before == 0 && count == 64;
    let reissue = inspected && csr & 0x40 == 0 && csr & 0x0c != 0 && retry && !expired;
    assert_eq!(COPIED.load(Relaxed), copied);
    assert_eq!(RELEASED.load(Relaxed), released);
    assert_eq!(REQUESTED.load(Relaxed), rearm || reissue);
    let expected = if released {
        before.wrapping_add(usize::from(count))
    } else {
        before
    };
    assert_eq!(p.used, expected);
    if clean && (!released || !rearm) {
        assert!(matches!(p.phase, Phase::Done(_)));
        assert_eq!(RESET.load(Relaxed), !released);
    }
    if inspected && csr == 0x20 && expired {
        assert!(RESET.load(Relaxed));
        assert!(matches!(
            p.phase,
            Phase::Done(Err(Error::PacketTimeout { .. }))
        ));
    }
    kani::cover!(rearm);
    kani::cover!(cancel && edge && csr == 1);
    kani::cover!(copied && failed);
    kani::cover!(!irq && !edge && released);
    assert_eq!(p.revoke().0, !cancel);
    LATE.store(true, Relaxed);
    assert!(p.service(true).is_none());
    assert!(p.service(false).is_none());
    assert_eq!(p.used, expected);
}

#[kani::proof]
fn irq_arbitrary_request_boundary() {
    let used = usize::from(kani::any::<u16>());
    let limit = usize::from(kani::any::<u16>());
    let n = usize::from(kani::any::<u16>());
    kani::assume(used < limit && limit <= BATCH);
    let room = limit.wrapping_sub(used);
    match advance(used, limit, n) {
        Err(_) => assert!(n > room || n > 64),
        Ok((next, more)) => {
            assert!(n <= 64 && used <= next && next <= limit);
            assert_eq!(next.wrapping_sub(used), n);
            assert_eq!(more, n == 64 && room > 64);
            kani::cover!(more);
            kani::cover!(!more && next == BATCH);
        }
    }
}

// Start just after a successful lend. Model the independent interrupt
// state returned by revoke, including an unclaimed completed batch.
static UNCLAIMED: AtomicBool = AtomicBool::new(false);

fn revoke() -> (bool, Option<Waker>) {
    (UNCLAIMED.load(Relaxed), None)
}

#[kani::proof]
#[kani::stub(stop, revoke)]
fn irq_loan_needs_both_guards_and_a_quiet_pump() {
    let mut owner = Owner {
        loan: Cell::new(Loan::Lent),
    };
    let forgotten_read = kani::any();
    let forgotten_scope = kani::any::<bool>();
    let active = kani::any();
    UNCLAIMED.store(active, Relaxed);
    let read = owner.read();
    if forgotten_read {
        core::mem::forget(read);
    } else {
        drop(read);
    }
    if !forgotten_scope {
        assert!(owner.leave().is_none());
    }
    let idle = owner.loan.get() == Loan::Idle;
    assert_eq!(idle, !forgotten_read && !forgotten_scope && !active);
    kani::cover!(idle);
    kani::cover!(forgotten_read && !active && !forgotten_scope && !idle);
    kani::cover!(forgotten_scope && !idle);
    // The fail-stop path itself is exercised by the native and Miri tests.
    core::mem::forget(owner);
}

// Track pointer identity before bus-width truncation. Check initial binding,
// EP1 configuration, SETUP and empty status OUT. At most eight setup bytes
// and four RX registers are visited. The native replay supplies RX data.
static ADDRESSES: AtomicU8 = AtomicU8::new(0);

fn identify<T>(ptr: *const T) -> u32 {
    assert_eq!(
        ptr.cast::<u8>(),
        (&raw const super::super::INPUT).cast::<u8>()
    );
    0x1000
}

fn publish(addr: usize, value: u32) {
    use crate::usb::{EP0_ADR, EP0_CNT, EP1_RX, RX_ADDRESSES};
    let n = ADDRESSES.fetch_add(1, Relaxed);
    let expected = match n {
        0 | 6 => EP0_ADR,
        1..=4 => RX_ADDRESSES[usize::from(n.wrapping_sub(1))],
        5 => EP1_RX,
        _ => EP0_CNT,
    };
    assert_eq!(addr, expected);
    if n < 7 {
        assert_eq!(value, 0x1000);
    } else {
        assert!(value == 0 || value == 8);
    }
}

fn configured(_: u8, _: u8) -> Result<(), Error> {
    Ok(())
}

#[kani::proof]
#[kani::unwind(10)]
#[kani::stub(crate::registers::write, publish)]
#[kani::stub(crate::registers::bus_address, identify)]
#[kani::stub(wr, configured)]
fn irq_attachment_never_publishes_the_stage() {
    let mut io = Controller::new(true);
    assert!(io.ep0 == super::super::Rx::Input);
    io.bind_rx();
    assert!(io.configure_input(1, 2).is_ok());
    let setup = kani::any::<bool>();
    let tx: &[u8] = if setup { &[0x80; 8] } else { &[] };
    assert!(super::super::transmit(Some(io.ep0), tx).is_ok());
    assert_eq!(ADDRESSES.load(Relaxed), 8);
    kani::cover!(setup);
    kani::cover!(!setup);
    core::mem::forget(io);
}

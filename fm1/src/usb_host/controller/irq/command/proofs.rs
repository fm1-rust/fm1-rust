//! Serialized pump steps. The SIE status, latch, packet lengths and
//! failing release are independent inputs. Stub MMIO and the copy.
//! No assertion here establishes physical retirement or buffer bounds.
#![expect(dead_code, reason = "Kani selects stubs by name")]
use super::*;
use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU16, Ordering::Relaxed};
static STATUS: AtomicU8 = AtomicU8::new(0);
static CAUSE: AtomicBool = AtomicBool::new(false);
static SENT: AtomicBool = AtomicBool::new(false);
static COUNT_IN: AtomicU16 = AtomicU16::new(0);
static STORED: AtomicBool = AtomicBool::new(false);
static FAIL: AtomicBool = AtomicBool::new(false);
static RELEASED: AtomicBool = AtomicBool::new(false);
fn read_tx(reg: u8) -> Result<u8, Error> {
    Ok(match reg {
        INTR_TX if CAUSE.load(Relaxed) => EP1,
        TXCSR => STATUS.load(Relaxed),
        _ => 0,
    })
}
fn read_rx(reg: u8) -> Result<u8, Error> {
    let [lo, hi] = COUNT_IN.load(Relaxed).to_le_bytes();
    Ok(match reg {
        INTR_RX => EP1,
        RXCSR => 1,
        COUNT => lo,
        _ => {
            assert_eq!(reg, COUNT + 1);
            hi
        }
    })
}
fn now() -> u32 {
    1
}
fn write(reg: u8, value: u8) -> Result<(), Error> {
    if reg == RXCSR && value == 0x20 {
        assert!(!SENT.swap(true, Relaxed));
    }
    if reg == RXCSR && value == 0x10 {
        assert!(STORED.load(Relaxed));
        if FAIL.load(Relaxed) {
            return Err(Error::RegisterTimeout {
                register: reg,
                write: true,
            });
        }
        assert!(!RELEASED.swap(true, Relaxed));
    }
    Ok(())
}
fn data(start: usize, end: usize) -> Result<(), Error> {
    assert!(end <= BATCH && start == BATCH - 64 && end == BATCH);
    assert!(!STORED.swap(true, Relaxed));
    Ok(())
}
fn status_copy(_arena: super::super::super::Rx, dst: &mut [u8], count: usize) -> Result<(), Error> {
    assert!(count == 13 && dst.len() == 13);
    assert!(!STORED.swap(true, Relaxed));
    Ok(())
}
#[kani::proof]
#[kani::stub(rd, read_tx)]
#[kani::stub(wr, write)]
#[kani::stub(cycles, now)]
fn irq_cbw_retires_before_data() {
    let mut p = Pump::EMPTY;
    p.command.step = Step::Cbw;
    p.retries = 15;
    p.ticks = 500;
    let csr = kani::any::<u8>();
    let edge = kani::any();
    let irq = kani::any();
    CAUSE.store(edge, Relaxed);
    STATUS.store(csr, Relaxed);
    let result = p.retire_cbw(irq);
    let ack = (edge || !irq) && csr & 0xa7 == 0;
    assert_eq!(SENT.load(Relaxed), ack);
    assert_eq!(p.command.step == Step::Data, ack);
    if ack {
        assert_eq!(result, Ok(Progress::Pending));
    }
    kani::cover!(ack && irq);
    kani::cover!(ack && !irq && !edge);
    kani::cover!(edge && csr == 2 && !ack);
}

#[kani::proof]
#[kani::stub(rd, read_rx)]
#[kani::stub(wr, write)]
#[kani::stub(cycles, now)]
#[kani::stub(store_packet, data)]
#[kani::stub(super::super::super::receive, status_copy)]
fn irq_last_data_and_status_are_distinct() {
    let mut p = Pump::EMPTY;
    let status: bool = kani::any();
    let fail = kani::any();
    let n = kani::any::<u16>();
    FAIL.store(fail, Relaxed);
    COUNT_IN.store(n, Relaxed);
    p.command.step = if status { Step::Csw } else { Step::Data };
    p.used = if status { BATCH } else { BATCH - 64 };
    p.limit = BATCH;
    let result = p.packet(true);
    let valid = n == if status { 13 } else { 64 };
    let retired = valid && !fail;
    assert_eq!(STORED.load(Relaxed), valid);
    assert_eq!(RELEASED.load(Relaxed), retired);
    assert_eq!(SENT.load(Relaxed), !status && retired);
    assert_eq!(p.command.step == Step::Received, status && retired);
    assert_eq!(result == Ok(Progress::Done), status && retired);
    assert_eq!(p.used == BATCH, status || retired);
    assert_eq!(result.is_err(), !retired);
    kani::cover!(status && retired);
    kani::cover!(!status && retired);
    kani::cover!(valid && fail);
    kani::cover!(status && n == 64 && result.is_err());
}

#[kani::proof]
#[kani::unwind(15)]
fn irq_status_must_match_before_publication() {
    let tag = kani::any::<u32>();
    let bytes = kani::any::<[u8; 13]>();
    let count = kani::any::<usize>();
    let mut c = Command::EMPTY;
    c.step = Step::Received;
    c.tag = tag;
    c.status = bytes;
    let ok = c.validate(tag, count).is_ok();
    let mut expected = [0u8; 13];
    expected[..4].copy_from_slice(b"USBS");
    expected[4..8].copy_from_slice(&tag.to_le_bytes());
    assert_eq!(ok, bytes == expected && count == 4096);
    kani::cover!(ok);
    kani::cover!(bytes == expected && count == 4095 && !ok);
}

mod addresses;
mod completion;
mod lifecycle;
mod packets;
#[cfg(feature = "usb-command-bench")]
mod recovery;

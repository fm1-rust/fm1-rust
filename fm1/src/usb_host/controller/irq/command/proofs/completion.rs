//! Serialize the actual registration and terminal service calls in either
//! order. The chip model is already at CSW. Either handler may win. All
//! additional interrupts after terminal success or failure must be inert.
use super::super::*;
use crate::usb_host::controller::Rx;
use core::sync::atomic::{AtomicBool, AtomicU8, Ordering::Relaxed};
use critical_section::RestoreState;

static LATE: AtomicBool = AtomicBool::new(false);
static FAIL: AtomicU8 = AtomicU8::new(0);
static COPIED: AtomicBool = AtomicBool::new(false);
static RELEASED: AtomicBool = AtomicBool::new(false);
static RESET: AtomicBool = AtomicBool::new(false);
fn enter() -> RestoreState {
    RestoreState::invalid()
}
fn leave(_: RestoreState) {}
fn read_status(reg: u8) -> Result<u8, Error> {
    assert!(!LATE.load(Relaxed));
    Ok(match reg {
        INTR_RX => EP1,
        RXCSR => 1,
        COUNT => 13,
        _ => {
            assert_eq!(reg, COUNT + 1);
            0
        }
    })
}
fn wr_status(reg: u8, value: u8) -> Result<(), Error> {
    assert!(!LATE.load(Relaxed) && COPIED.load(Relaxed));
    let fail = FAIL.load(Relaxed);
    if reg == RXCSR {
        assert_eq!(value, 0x10);
        if fail == 1 {
            return Err(Error::RegisterTimeout {
                register: reg,
                write: true,
            });
        }
        assert!(!RELEASED.swap(true, Relaxed));
    } else {
        assert_eq!((reg, value), (RX_ENABLE, 0));
        assert!(RELEASED.load(Relaxed));
        if fail == 2 {
            return Err(Error::RegisterTimeout {
                register: reg,
                write: true,
            });
        }
    }
    Ok(())
}
fn status_copy(src: Rx, buf: &mut [u8], count: usize) -> Result<(), Error> {
    assert!(src == Rx::Input && buf.len() == 13 && count == 13);
    assert!(!LATE.load(Relaxed) && !COPIED.swap(true, Relaxed));
    Ok(())
}
fn now() -> u32 {
    Timers::CRYSTAL_HZ / 10
}
fn mask(reg: usize, bits: u32) {
    assert!(!LATE.load(Relaxed));
    assert_eq!((reg, bits), (CON0, SIEIE));
}
fn reset() {
    assert!(!LATE.load(Relaxed));
    RESET.store(true, Relaxed);
}

#[kani::proof]
#[kani::stub(critical_section::acquire, enter)]
#[kani::stub(critical_section::release, leave)]
#[kani::stub(rd, read_status)]
#[kani::stub(wr, wr_status)]
#[kani::stub(super::super::super::super::receive, status_copy)]
#[kani::stub(cycles, now)]
#[kani::stub(clear, mask)]
#[kani::stub(detach, reset)]
fn irq_terminal_service_cannot_lose_or_duplicate_registration() {
    let register = kani::any::<bool>();
    let irq = kani::any::<bool>();
    let fail = kani::any::<u8>();
    kani::assume(fail <= 2);
    FAIL.store(fail, Relaxed);
    locked(|p| {
        p.command.step = Step::Csw;
        p.phase = Phase::Armed;
        p.used = BATCH;
        p.limit = BATCH;
        p.ticks = Timers::CRYSTAL_HZ / 2;
    });
    let mut future = core::pin::pin!(wait());
    let mut cx = core::task::Context::from_waker(Waker::noop());
    if register {
        assert!(future.as_mut().poll(&mut cx).is_pending());
    }
    let waiter = locked(|p| p.service(irq));
    assert_eq!(waiter.is_some(), register);
    assert!(COPIED.load(Relaxed));
    assert_eq!(RELEASED.load(Relaxed), fail != 1);
    assert_eq!(RESET.load(Relaxed), fail != 0);
    assert!(locked(|p| p.waiter.is_none()));
    LATE.store(true, Relaxed);
    assert!(locked(
        |p| p.service(!irq).is_none() && p.service(irq).is_none()
    ));
    let result = future.as_mut().poll(&mut cx);
    assert!(result.is_ready());
    assert_eq!(matches!(result, Poll::Ready(Ok(()))), fail == 0);
    kani::cover!(register && irq && fail == 0);
    kani::cover!(!register && !irq && fail == 0);
    kani::cover!(register && fail == 1);
    kani::cover!(!register && fail == 2);
}

// Split the symbolic rejection path from the only two copy lengths the
// command admits. A symbolic loop bound needlessly explores short replies
// already rejected by the two packet steps. No concurrent DMA is modeled.
#[kani::proof]
#[kani::unwind(68)]
fn irq_receive_never_trusts_an_oversized_length() {
    let capacity = if kani::any() { 13 } else { 64 };
    let n = usize::from(kani::any::<u16>());
    kani::assume(n > capacity);
    let mut out = [0xb7u8; 64];
    let result = super::super::super::super::receive(Rx::Input, &mut out[..capacity], n);
    assert_eq!(result, Err(Error::Protocol));
    assert_eq!(out, [0xb7; 64]);
    kani::cover!(n == 14 && capacity == 13);
    kani::cover!(n == 65 && capacity == 64);
    kani::cover!(n == 65535);
}

// Exercise the real volatile copy. INPUT starts zero. The destination
// and its immediate neighbors start poisoned. Check the whole footprint.
fn footprint<const N: usize>() {
    let mut out = [0xb7u8; 66];
    let mut expected = [0xb7u8; 66];
    expected[1..=N].fill(0);
    let result = super::super::super::super::receive(Rx::Input, &mut out[1..=N], N);
    assert!(result.is_ok());
    assert_eq!(out, expected);
    kani::cover!(out[N] == 0 && out[N + 1] == 0xb7);
}

#[kani::proof]
#[kani::unwind(68)]
fn irq_receive_csw_footprint() {
    footprint::<13>();
}

#[kani::proof]
#[kani::unwind(68)]
fn irq_receive_payload_footprint() {
    footprint::<64>();
}

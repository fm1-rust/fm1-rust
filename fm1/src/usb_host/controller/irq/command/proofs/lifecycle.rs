//! Poll the actual controller future and exercise the real wait, interrupt
//! revocation, Controller drop and owner marker. The CPU0 lock serializes
//! all steps, so the two critical-section hooks are paired inert stubs.
//! Only model operations on the permanent USB buffers through their effects.
//! An arbitrary retired prefix replaces earlier packet events, whose
//! induction step is checked separately in packets.rs.
use super::super::*;
use crate::usb_host::controller::Rx;
use core::sync::atomic::{AtomicBool, AtomicU8, Ordering::Relaxed};
use core::task::Context;
use critical_section::RestoreState;
extern crate alloc;
use alloc::boxed::Box;

static ABORT: AtomicBool = AtomicBool::new(false);
static BAD: AtomicU8 = AtomicU8::new(0);
static DRAIN: AtomicBool = AtomicBool::new(false);
static QUIET: AtomicBool = AtomicBool::new(false);
static SUBMITTED: AtomicBool = AtomicBool::new(false);
static SETUP: AtomicBool = AtomicBool::new(false);
static MASKED: AtomicBool = AtomicBool::new(false);
fn entry() -> RestoreState {
    RestoreState::invalid()
}
fn exit(_: RestoreState) {}
fn no_irq_after_stop() {
    assert!(!QUIET.load(Relaxed));
}
fn input(reg: u8) -> Result<u8, Error> {
    no_irq_after_stop();
    if BAD.load(Relaxed) == reg {
        return Err(Error::RegisterTimeout {
            register: reg,
            write: false,
        });
    }
    Ok(0)
}
fn output(reg: u8, v: u8) -> Result<(), Error> {
    no_irq_after_stop();
    if reg == TXCSR {
        assert!(SETUP.load(Relaxed));
        assert_eq!(v, 1);
        assert!(!SUBMITTED.swap(true, Relaxed));
    }
    if reg == RXCSR {
        assert!(SUBMITTED.load(Relaxed));
    }
    if BAD.load(Relaxed) == reg | 0x80 {
        return Err(Error::RegisterTimeout {
            register: reg,
            write: true,
        });
    }
    Ok(())
}
fn enable(addr: usize, v: u32) {
    no_irq_after_stop();
    assert_eq!((addr, v), (CON0, SIEIE));
}
fn disable(addr: usize, v: u32) {
    no_irq_after_stop();
    assert_eq!((addr, v), (CON0, SIEIE));
    MASKED.store(true, Relaxed);
}
fn reset() {
    ABORT.store(true, Relaxed);
}
fn publish(ep: Option<Rx>, src: &[u8]) -> Result<(), Error> {
    no_irq_after_stop();
    assert!(ep.is_none());
    assert_eq!(src.len(), 31);
    assert!(!SETUP.swap(true, Relaxed));
    Ok(())
}
fn copy(dst: &mut [u8]) {
    assert_eq!(dst.len(), 4096);
    assert!(!DRAIN.swap(true, Relaxed));
    assert!(locked(|p| p.phase == Phase::Done(Ok(()))
        && p.command.step == Step::Received
        && p.used == 4096));
    dst[0] = 0x7b;
}
fn time() -> u32 {
    0
}

#[kani::proof]
#[kani::unwind(16)]
#[kani::stub(critical_section::acquire, entry)]
#[kani::stub(critical_section::release, exit)]
#[kani::stub(rd, input)]
#[kani::stub(wr, output)]
#[kani::stub(transmit, publish)]
#[kani::stub(crate::registers::set, enable)]
#[kani::stub(clear, disable)]
#[kani::stub(detach, reset)]
#[kani::stub(drain, copy)]
#[kani::stub(cycles, time)]
fn irq_lifecycle_cancel_or_forget_any_prefix() {
    let mut owner = Owner::default();
    owner.enter();
    let mut dst = [[0x56u8; 512]; 8];
    let prefix = kani::any::<u8>();
    kani::assume(prefix <= 66);
    let abandoned = kani::any::<bool>();
    let read = owner.read();
    let mut job = Box::pin(async {
        let _loan = read;
        let mut io = Controller::new(true);
        io.command8(1, 7, 9, &mut dst).await
    });
    let mut cx = Context::from_waker(Waker::noop());
    assert!(job.as_mut().poll(&mut cx).is_pending());
    assert!(SUBMITTED.load(Relaxed));
    locked(|p| {
        assert!(p.phase == Phase::Armed && p.waiter.is_some());
        assert!(p.command.step == Step::Cbw && p.used == 0);
        if prefix > 0 {
            p.used = usize::from(prefix - 1).min(64) * 64;
            p.command.step = match prefix {
                65 => Step::Csw,
                66 => Step::Received,
                _ => Step::Data,
            };
            if prefix == 66 {
                p.phase = Phase::Done(Ok(()));
                p.waiter = None;
            }
        }
    });
    if abandoned {
        core::mem::forget(job);
    } else {
        drop(job);
    }
    // Safe code may already reuse the original destination here.
    dst[0][0] = 0xae;
    assert_eq!(locked(|p| p.phase == Phase::Idle), !abandoned);
    assert_eq!(ABORT.load(Relaxed), !abandoned);
    assert_eq!(owner.loan.get() == Loan::Reading, abandoned);
    let _retired = owner.leave();
    assert_eq!(owner.loan.get() == Loan::Idle, !abandoned);
    assert!(MASKED.load(Relaxed));
    assert!(locked(|p| p.phase == Phase::Idle && p.waiter.is_none()));
    QUIET.store(true, Relaxed);
    locked(|p| {
        assert!(p.service(true).is_none());
        assert!(p.service(false).is_none());
    });
    assert!(!DRAIN.load(Relaxed));
    assert_eq!(dst[0][0], 0xae);
    kani::cover!(abandoned && prefix == 0);
    kani::cover!(!abandoned && prefix == 33);
    kani::cover!(abandoned && prefix == 65);
    kani::cover!(!abandoned && prefix == 66);
    kani::cover!(abandoned && prefix == 66);
    // check_idle intentionally panics on the abandoned branch. The
    // fail-stop itself is exercised by catch_unwind in the host replay.
    core::mem::forget(owner);
}

#[kani::proof]
#[kani::unwind(16)]
#[kani::stub(critical_section::acquire, entry)]
#[kani::stub(critical_section::release, exit)]
#[kani::stub(rd, input)]
#[kani::stub(wr, output)]
#[kani::stub(transmit, publish)]
#[kani::stub(crate::registers::set, enable)]
#[kani::stub(clear, disable)]
#[kani::stub(detach, reset)]
#[kani::stub(drain, copy)]
#[kani::stub(cycles, time)]
fn irq_future_only_publishes_validated_data() {
    let mut io = Controller::new(true);
    let mut dst = [[0x56u8; 512]; 8];
    let mut cx = Context::from_waker(Waker::noop());
    let tag = kani::any::<u32>();
    let csw = kani::any::<[u8; 13]>();
    let used = kani::any::<usize>();
    let ok = kani::any::<bool>();
    let received = kani::any::<bool>();
    let mut expected = [0u8; 13];
    expected[..4].copy_from_slice(b"USBS");
    expected[4..8].copy_from_slice(&tag.to_le_bytes());
    let success = ok && received && used == 4096 && csw == expected;
    {
        let mut job = core::pin::pin!(io.command8(1, 5, tag, &mut dst));
        assert!(job.as_mut().poll(&mut cx).is_pending());
        assert!(!DRAIN.load(Relaxed));
        locked(|p| {
            p.used = used;
            p.phase = Phase::Done(if ok { Ok(()) } else { Err(Error::Transfer) });
            p.command.step = if received { Step::Received } else { Step::Csw };
            p.command.status = csw;
            p.waiter = None;
        });
        let result = job.as_mut().poll(&mut cx);
        assert!(result.is_ready());
        assert_eq!(matches!(result, Poll::Ready(Ok(()))), success);
    }
    assert_eq!(DRAIN.load(Relaxed), success);
    assert_eq!(dst[0][0], if success { 0x7b } else { 0x56 });
    assert_eq!(!io.busy, success);
    assert_eq!(locked(|p| p.phase == Phase::Idle), success);
    drop(io);
    assert!(ABORT.load(Relaxed));
    kani::cover!(success);
    kani::cover!(!ok && received && csw == expected && used == 4096);
    kani::cover!(ok && received && csw != expected && used == 4096);
    kani::cover!(ok && received && csw == expected && used == 4095);
}

#[kani::proof]
#[kani::unwind(16)]
#[kani::stub(critical_section::acquire, entry)]
#[kani::stub(critical_section::release, exit)]
#[kani::stub(rd, input)]
#[kani::stub(wr, output)]
#[kani::stub(transmit, publish)]
#[kani::stub(crate::registers::set, enable)]
#[kani::stub(clear, disable)]
#[kani::stub(detach, reset)]
#[kani::stub(drain, copy)]
#[kani::stub(cycles, time)]
fn irq_submit_faults_do_not_arm() {
    let mut io = Controller::new(true);
    let mut dst = [[0u8; 512]; 8];
    let reg = kani::any::<u8>();
    kani::assume(
        matches!(reg, INTR_TX | INTR_RX | TXCSR | RXCSR)
            || reg == TX_ENABLE | 0x80
            || reg == TXCSR | 0x80,
    );
    BAD.store(reg, Relaxed);
    let mut cx = Context::from_waker(Waker::noop());
    {
        let mut job = core::pin::pin!(io.command8(1, 5, 9, &mut dst));
        assert!(matches!(job.as_mut().poll(&mut cx), Poll::Ready(Err(_))));
    }
    assert!(ABORT.load(Relaxed));
    assert!(locked(|p| p.phase == Phase::Idle && p.waiter.is_none()));
    assert!(!DRAIN.load(Relaxed));
    QUIET.store(true, Relaxed);
    locked(|p| {
        assert!(p.service(true).is_none());
        assert!(p.service(false).is_none());
    });
    kani::cover!(SUBMITTED.load(Relaxed));
    kani::cover!(!SETUP.load(Relaxed));
}

// A task may reclaim the destination at any credited prefix, including
// after the CSW but before the owner repolls. Register effects and the
// two serialized lock operations use the same stubs as the lifecycle
// proofs. Earlier packets and terminal delivery are summarized separately.
#[cfg(feature = "usb-command-bench")]
#[kani::proof]
#[kani::unwind(16)]
#[kani::stub(critical_section::acquire, entry)]
#[kani::stub(critical_section::release, exit)]
#[kani::stub(rd, input)]
#[kani::stub(wr, output)]
#[kani::stub(transmit, publish)]
#[kani::stub(crate::registers::set, enable)]
#[kani::stub(clear, disable)]
#[kani::stub(detach, reset)]
#[kani::stub(drain, copy)]
#[kani::stub(cycles, time)]
fn irq_fd_discard_requires_valid_status() {
    use crate::usb_host::ProbeTarget;
    let mut io = Controller::new(true);
    let mut dst = [[0x56u8; 512]; 8];
    let tag = kani::any::<u32>();
    let n = kani::any::<u8>();
    kani::assume(n <= 66);
    let cancel = kani::any::<bool>();
    let status = kani::any::<[u8; 13]>();
    let ok = kani::any::<bool>();
    let mut expected = [0; 13];
    expected[..4].copy_from_slice(b"USBS");
    expected[4..8].copy_from_slice(&tag.to_le_bytes());
    let valid = ok && status == expected;
    let mut cx = Context::from_waker(Waker::noop());
    {
        let t = ProbeTarget::new(&mut dst);
        assert!(t.claim());
        let mut job = core::pin::pin!(io.command8(1, 7, tag, &t));
        assert!(job.as_mut().poll(&mut cx).is_pending());
        assert!(SUBMITTED.load(Relaxed));
        locked(|p| {
            assert!(p.phase == Phase::Armed);
            p.used = usize::from(n.saturating_sub(1).min(64)) * 64;
            p.command.step = match n {
                0 => Step::Cbw,
                65 => Step::Csw,
                66 => Step::Received,
                _ => Step::Data,
            };
            if n == 66 {
                p.command.status = status;
                p.phase = Phase::Done(if ok { Ok(()) } else { Err(Error::Transfer) });
                p.waiter = None;
            }
        });
        let mut mine = if cancel {
            let b = t.withdraw().unwrap();
            b[0][0] = 0xae;
            assert!(t.withdraw().is_none());
            Some(b)
        } else {
            None
        };
        assert!(!t.claim());
        assert!(!ABORT.load(Relaxed) && !DRAIN.load(Relaxed));
        if n < 66 {
            assert!(job.as_mut().poll(&mut cx).is_pending());
            assert!(!ABORT.load(Relaxed) && !DRAIN.load(Relaxed));
            locked(|p| {
                assert!(p.phase == Phase::Armed && p.waiter.is_some());
                p.used = 4096;
                p.command.step = Step::Received;
                p.command.status = status;
                p.phase = Phase::Done(if ok { Ok(()) } else { Err(Error::Transfer) });
                p.waiter = None;
            });
        }
        let result = job.as_mut().poll(&mut cx);
        assert!(result.is_ready());
        assert_eq!(matches!(result, Poll::Ready(Ok(()))), valid);
        assert_eq!(DRAIN.load(Relaxed), valid && !cancel);
        assert_eq!(t.withdraw().is_some(), !cancel && !valid);
        assert!(!t.claim());
        if let Some(buf) = mine.take() {
            assert_eq!(buf[0][0], 0xae);
        }
    }
    assert_eq!(
        dst[0][0],
        if cancel {
            0xae
        } else if valid {
            0x7b
        } else {
            0x56
        }
    );
    assert_eq!(!io.busy, valid);
    assert_eq!(locked(|p| p.phase == Phase::Idle), valid);
    assert!(!ABORT.load(Relaxed));
    drop(io);
    assert!(ABORT.load(Relaxed));
    kani::cover!(n == 0 && cancel && valid);
    kani::cover!(n == 1 && cancel && valid);
    kani::cover!(n == 1 && cancel && !ok);
    kani::cover!(n == 33 && cancel && valid);
    kani::cover!(n == 65 && cancel && valid);
    kani::cover!(n == 66 && cancel && valid);
    kani::cover!(n == 66 && cancel && ok && status != expected);
    kani::cover!(n == 66 && !cancel && valid);
}

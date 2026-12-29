//! The IRQ, timer and task are serialized on CPU0. Model one event at
//! a time. MMIO stubs implement only the observations named in each
//! harness. The independent producer owns the input until fresh retirement.
//! Use concrete 4096-byte loans and the production queue, service and futures.
#![expect(dead_code, reason = "Kani locates MMIO stubs by name")]
use super::*;
use crate::usb_host::controller::{TX_ENABLE, TXCSR};
use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering::Relaxed};
use critical_section::RestoreState;
extern crate alloc;
use alloc::boxed::Box;

fn victim() -> CachePage {
    CachePage::new(Box::leak(Box::new([[0x9c; 512]; 8])))
}

#[kani::proof]
fn irq_q_ranges_and_tags() {
    let a = kani::any::<u32>();
    let b = kani::any::<u32>();
    let tag = kani::any::<u32>();
    let after = crate::usb_host::embassy::reserve_tags(a, b, tag);
    let ok = a <= u32::MAX - 7 && b <= u32::MAX - 7 && tag <= u32::MAX - 2;
    assert_eq!(after.is_ok(), ok);
    if let Ok(n) = after {
        assert!(tag < tag + 1 && tag + 1 < n && n - tag == 2);
    }
    kani::cover!(ok && b == u32::MAX - 7 && tag == u32::MAX - 2);
    kani::cover!(!ok && tag == u32::MAX - 1);
    kani::cover!(!ok && b == u32::MAX - 6);
}

#[kani::proof]
fn irq_q_unique_reservation() {
    let mut p = Pump::EMPTY;
    let mut a = victim();
    let mut b = victim();
    let a_ptr = a.storage().unwrap().as_ptr();
    let b_ptr = b.storage().unwrap().as_ptr();
    assert_ne!(a_ptr, b_ptr);
    assert!(p.queue.reserve(&mut a, 10, 20).is_ok());
    assert!(a.storage().is_none());
    if kani::any() {
        p.queue.invalidate();
    }
    assert!(p.queue.reserve(&mut b, 2, 4).is_err());
    assert_eq!(b.storage().unwrap().as_ptr(), b_ptr);
    assert_eq!(p.queue.page.as_deref().unwrap().as_ptr(), a_ptr);
    kani::cover!(p.queue.leg == Leg::Off);
    kani::cover!(p.queue.leg == Leg::First);
}

static CACHED: AtomicBool = AtomicBool::new(false);
static MARK: AtomicU8 = AtomicU8::new(0);
fn stage(start: usize, end: usize) -> Result<(), Error> {
    assert_eq!(start, usize::from(MARK.load(Relaxed)) * 64);
    assert_eq!(end, start + 64);
    assert!(!CACHED.swap(true, Relaxed));
    Ok(())
}
fn first_packet(src: Rx, dst: &mut [u8], n: usize) -> Result<(), Error> {
    assert!(src == Rx::Input && n == 64 && dst.len() == 64);
    dst[0] = 0x74;
    dst[63] = 0x88;
    Ok(())
}

#[kani::proof]
#[kani::stub(store_packet, stage)]
#[kani::stub(receive, first_packet)]
fn irq_q_packet_footprint_and_isolation() {
    let mut q = Queue::EMPTY;
    let mut a = victim();
    let k = kani::any::<u8>();
    kani::assume(k < 64);
    let first = kani::any::<bool>();
    let start = usize::from(k) * 64;
    MARK.store(k, Relaxed);
    q.reserve(&mut a, 10, 20).unwrap();
    if !first {
        q.leg = Leg::Second;
    }
    if kani::any() {
        assert!(q.withdraw());
    }
    q.store(start, start + 64).unwrap();
    let dst = q.page.as_deref().unwrap().as_flattened();
    let witness = kani::any::<usize>();
    kani::assume(witness < 4096);
    let expected = if first && witness == start {
        0x74
    } else if first && witness == start + 63 {
        0x88
    } else {
        0x9c
    };
    assert_eq!(dst[witness], expected);
    assert_eq!(CACHED.load(Relaxed), !first);
    kani::cover!(first && k == 63 && witness == 4095);
    kani::cover!(!first && q.withdrawn && k == 0);
}

static FIRED: AtomicBool = AtomicBool::new(false);
static PACKED: AtomicBool = AtomicBool::new(false);
static TAG: AtomicU32 = AtomicU32::new(0);
static LBA: AtomicU32 = AtomicU32::new(0);
static RESET: AtomicBool = AtomicBool::new(false);
static RELEASED: AtomicBool = AtomicBool::new(false);
static MASKED: AtomicBool = AtomicBool::new(false);
static FAULT: AtomicU8 = AtomicU8::new(0);
fn enter() -> RestoreState {
    RestoreState::invalid()
}
fn exit(_: RestoreState) {}
fn now() -> u32 {
    Timers::CRYSTAL_HZ / 8
}
fn reset() {
    RESET.store(true, Relaxed);
}
fn mask(addr: usize, bits: u32) {
    assert_eq!((addr, bits), (CON0, SIEIE));
}
fn publish(arena: Option<Rx>, src: &[u8]) -> Result<(), Error> {
    assert!(arena.is_none());
    assert_eq!(src.len(), 31);
    assert_eq!(&src[..4], b"USBC");
    assert_eq!(src[4..8], TAG.load(Relaxed).to_le_bytes());
    assert_eq!(src[8..12], 4096u32.to_le_bytes());
    assert!(src[12] == 0x80 && src[13] == 0 && src[14] == 10 && src[15] == 0x28);
    assert_eq!(src[17..21], LBA.load(Relaxed).to_be_bytes());
    assert_eq!(src[22..24], [0, 8]);
    assert!(!PACKED.swap(true, Relaxed));
    Ok(())
}
fn idle(_: u8) -> Result<u8, Error> {
    Ok(0)
}
fn write(reg: u8, value: u8) -> Result<(), Error> {
    if reg == TXCSR {
        assert!(PACKED.load(Relaxed) && value == 1);
        assert!(!FIRED.swap(true, Relaxed));
    }
    Ok(())
}
fn expected(tag: u32) -> [u8; 13] {
    let mut s = [0; 13];
    s[..4].copy_from_slice(b"USBS");
    s[4..8].copy_from_slice(&tag.to_le_bytes());
    s
}

#[kani::proof]
#[kani::unwind(16)]
#[kani::stub(rd, idle)]
#[kani::stub(wr, write)]
#[kani::stub(cycles, now)]
#[kani::stub(crate::usb_host::controller::transmit, publish)]
#[kani::stub(crate::registers::set, mask)]
fn irq_q_boundary_only_clean_csw_may_chain() {
    let mut p = Pump::EMPTY;
    let mut page = victim();
    let a = kani::any::<u32>();
    let b = kani::any::<u32>();
    kani::assume(a <= u32::MAX - 2 && b <= u32::MAX - 7);
    let first = kani::any::<bool>();
    let tag = if first { a } else { a + 1 };
    let bytes = kani::any::<[u8; 13]>();
    let received = kani::any::<bool>();
    let used = kani::any::<usize>();
    let withdraw = kani::any::<bool>();
    let finished = kani::any::<u32>();
    p.queue.reserve(&mut page, tag, b).unwrap();
    if !first {
        p.queue.leg = Leg::Second;
    }
    if withdraw {
        assert!(p.queue.withdraw());
    }
    p.phase = Phase::Armed;
    p.limit = BATCH;
    p.used = used;
    p.command.tag = tag;
    p.command.status_end = finished;
    p.command.step = if received { Step::Received } else { Step::Csw };
    p.command.status = bytes;
    TAG.store(a + 1, Relaxed);
    LBA.store(b, Relaxed);
    let ok = received && used == 4096 && bytes == expected(tag);
    let issue = ok && first && !withdraw;
    let r = p.queue_boundary();
    assert_eq!(r.is_ok(), ok);
    assert_eq!(r == Ok(true), issue);
    assert_eq!(FIRED.load(Relaxed), issue);
    assert_eq!(PACKED.load(Relaxed), issue);
    if issue {
        assert!(p.phase == Phase::Armed && p.command.step == Step::Cbw && p.used == 0);
        assert!(p.queue.leg == Leg::Second && p.queue.tag == a + 1 && p.command.tag == a + 1);
        assert_eq!(p.queue.gap, now().wrapping_sub(finished));
    }
    if ok && first && withdraw {
        assert!(p.queue.leg == Leg::Skipped);
    }
    kani::cover!(issue && finished > now());
    kani::cover!(first && ok && withdraw);
    kani::cover!(!first && ok && withdraw);
    kani::cover!(!first && !ok && bytes == expected(a) && received && used == 4096);
    kani::cover!(first && received && bytes == expected(tag) && used == 4095);
}

// Failure 1=release, 2=RX mask, 3=old latch read, 4=busy RX, 5=TX
// enable, 6=ambiguous TxPktRdy. A failed write might have reached USB0.
fn access(reg: u8) -> Result<u8, Error> {
    if !MASKED.load(Relaxed) {
        return Ok(match reg {
            INTR_RX => EP1,
            RXCSR => 1,
            COUNT => 13,
            _ => {
                assert_eq!(reg, COUNT + 1);
                0
            }
        });
    }
    if FAULT.load(Relaxed) == 3 {
        return Err(Error::Transfer);
    }
    if FAULT.load(Relaxed) == 4 && reg == RXCSR {
        return Ok(1);
    }
    Ok(0)
}
fn retire(reg: u8, v: u8) -> Result<(), Error> {
    let fault = FAULT.load(Relaxed);
    if reg == RXCSR {
        assert!(v == 0x10 && !RELEASED.swap(true, Relaxed));
        if fault == 1 {
            return Err(Error::Transfer);
        }
    } else if reg == RX_ENABLE {
        assert!(v == 0 && RELEASED.load(Relaxed) && !MASKED.swap(true, Relaxed));
        if fault == 2 {
            return Err(Error::Transfer);
        }
    } else {
        assert!(RELEASED.load(Relaxed) && MASKED.load(Relaxed));
        if reg == TX_ENABLE {
            assert_eq!(v, EP1);
            if fault == 5 {
                return Err(Error::Transfer);
            }
        } else {
            assert_eq!(reg, TXCSR);
            write(reg, v)?;
            if fault == 6 {
                return Err(Error::RegisterTimeout {
                    register: reg,
                    write: true,
                });
            }
        }
    }
    Ok(())
}
fn status(src: Rx, dst: &mut [u8], n: usize) -> Result<(), Error> {
    assert!(src == Rx::Input && n == 13 && dst.len() == 13);
    dst.copy_from_slice(&expected(41));
    if FAULT.load(Relaxed) == 7 {
        dst[12] = 1;
    }
    Ok(())
}

#[kani::proof]
#[kani::unwind(16)]
#[kani::stub(rd, access)]
#[kani::stub(wr, retire)]
#[kani::stub(receive, status)]
#[kani::stub(cycles, now)]
#[kani::stub(crate::usb_host::controller::transmit, publish)]
#[kani::stub(crate::registers::set, mask)]
#[kani::stub(clear, mask)]
#[kani::stub(detach, reset)]
fn irq_q_service_errors_and_timer_order() {
    let mut p = Pump::EMPTY;
    let mut page = victim();
    let irq = kani::any::<bool>();
    let fault = kani::any::<u8>();
    kani::assume(fault <= 7);
    let registered = kani::any::<bool>();
    let withdraw = kani::any::<bool>();
    let first = kani::any::<bool>();
    p.queue.reserve(&mut page, 41, 7).unwrap();
    if !first {
        p.queue.leg = Leg::Second;
    }
    if registered {
        p.waiter = Some(Waker::noop().clone());
    }
    if withdraw {
        assert!(p.queue.withdraw());
    }
    p.phase = Phase::Armed;
    p.limit = BATCH;
    p.used = BATCH;
    p.command.tag = 41;
    p.command.step = Step::Csw;
    FAULT.store(fault, Relaxed);
    LBA.store(7, Relaxed);
    TAG.store(42, Relaxed);
    let w = p.service(irq);
    assert_eq!(w.is_some(), registered);
    assert!(p.waiter.is_none());
    let launch = first && !withdraw;
    let ok = fault == 0 || (!launch && (3..=6).contains(&fault));
    assert_eq!(FIRED.load(Relaxed), launch && (fault == 0 || fault == 6));
    assert_eq!(RESET.load(Relaxed), !ok);
    if ok && launch {
        assert!(
            p.phase == Phase::Armed && p.queue.leg == Leg::Second && p.command.step == Step::Cbw
        );
        assert!(p.used == 0 && p.command.tag == 42);
    } else {
        assert_eq!(p.phase == Phase::Done(Ok(())), ok);
        assert!(p.service(!irq).is_none());
        assert!(p.service(irq).is_none());
        if !ok {
            assert!(p.queue.leg == Leg::Off && matches!(p.phase, Phase::Done(Err(_))));
            assert!(matches!(p.first(&mut page, &mut None), Poll::Ready(Err(_))));
            assert!(page.0.is_none());
        }
    }
    kani::cover!(launch && fault == 0 && irq && registered);
    kani::cover!(launch && fault == 0 && !irq && !registered);
    kani::cover!(launch && fault == 1);
    kani::cover!(launch && fault == 2);
    kani::cover!(launch && fault == 4);
    kani::cover!(launch && fault == 6);
    kani::cover!(!first && withdraw && fault == 7);
    kani::cover!(!first && ok && !registered);
}

fn wire(_: Option<Rx>, src: &[u8]) -> Result<(), Error> {
    assert_eq!(src.len(), 31);
    Ok(())
}
fn accepted(second: bool) {
    locked(|p| {
        let tag = if second { 11 } else { 10 };
        assert!(p.phase == Phase::Armed && p.command.tag == tag && p.used == 0);
        p.used = 4096;
        p.command.step = Step::Received;
        p.command.status = expected(tag);
        if !p.queue_boundary().unwrap() {
            p.phase = Phase::Done(Ok(()));
        }
        p.waiter.take()
    });
}

#[kani::proof]
#[kani::unwind(16)]
#[kani::stub(critical_section::acquire, enter)]
#[kani::stub(critical_section::release, exit)]
#[kani::stub(rd, idle)]
#[kani::stub(wr, write)]
#[kani::stub(cycles, now)]
#[kani::stub(crate::usb_host::controller::transmit, publish)]
#[kani::stub(crate::registers::set, mask)]
#[kani::stub(clear, mask)]
#[kani::stub(detach, reset)]
fn irq_q_future_delivery_before_or_after_tail() {
    let when = kani::any::<u8>();
    kani::assume(when <= 4);
    let early = kani::any::<bool>();
    let mut page = victim();
    let mut io = Controller::new(true);
    let seen = Cell::new(false);
    let mut cx = core::task::Context::from_waker(Waker::noop());
    let report = {
        let mut job = core::pin::pin!(io.pair8(1, 20, 10, 30, &mut page, |group| {
            assert!(!seen.replace(true));
            assert_eq!(group[0][0], 0x9c);
            assert!(locked(|p| p.queue.page.is_none()));
        }));
        TAG.store(10, Relaxed);
        LBA.store(20, Relaxed);
        assert!(job.as_mut().poll(&mut cx).is_pending());
        assert!(FIRED.swap(false, Relaxed) && PACKED.swap(false, Relaxed));
        TAG.store(11, Relaxed);
        LBA.store(30, Relaxed);
        if when == 0 {
            assert!(discard() && !discard());
        }
        accepted(false);
        assert_eq!(FIRED.load(Relaxed), when != 0);
        if when != 0 {
            if when == 1 {
                assert!(discard());
            }
            if early {
                assert!(job.as_mut().poll(&mut cx).is_pending());
                assert_eq!(seen.get(), when != 1);
                assert!(locked(|p| p.waiter.is_some() && p.queue.page.is_none()));
            }
            if when == 2 {
                assert!(discard());
            }
            accepted(true);
            if when == 3 {
                assert!(discard());
            }
        }
        let Poll::Ready(Ok(r)) = job.as_mut().poll(&mut cx) else {
            panic!("task failed to reap")
        };
        r
    };
    let delivered = when == 4 || (early && when >= 2);
    assert_eq!(seen.get(), delivered);
    assert_eq!(report.delivered, delivered);
    assert_eq!(report.cached, when == 4);
    assert_eq!(report.issued, when > 0);
    assert_eq!(report.gap.is_some(), when > 0);
    assert!(page.0.is_some() && !discard() && !io.busy);
    assert!(locked(|p| p.phase == Phase::Idle
        && p.queue.leg == Leg::Off
        && p.queue.page.is_none()));
    kani::cover!(when == 0);
    kani::cover!(when == 1 && early);
    kani::cover!(when == 2 && early);
    kani::cover!(when == 3 && !early);
    kani::cover!(when == 4 && !early);
    kani::cover!(when == 4 && early);
}

fn select_write(_: u8, _: u8) -> Result<(), Error> {
    Ok(())
}

#[kani::proof]
#[kani::unwind(16)]
#[kani::stub(critical_section::acquire, enter)]
#[kani::stub(critical_section::release, exit)]
#[kani::stub(rd, idle)]
#[kani::stub(wr, select_write)]
#[kani::stub(cycles, now)]
#[kani::stub(crate::usb_host::controller::transmit, wire)]
#[kani::stub(crate::registers::set, mask)]
#[kani::stub(clear, mask)]
#[kani::stub(detach, reset)]
fn irq_q_abort_forget_all_prefixes() {
    let mut owner = Owner::default();
    owner.enter();
    let mut page = victim();
    let a = page.storage().unwrap().as_ptr();
    let k = kani::any::<u8>();
    kani::assume(k <= 132);
    let leak = kani::any::<bool>();
    let polled = k >= 66 && k < 132 && kani::any();
    let loan = owner.read();
    let seen = Cell::new(false);
    let mut job = Box::pin(async {
        let _loan = loan;
        let mut io = Controller::new(true);
        io.pair8(1, 20, 10, 30, &mut page, |_| seen.set(true)).await
    });
    let mut cx = core::task::Context::from_waker(Waker::noop());
    assert!(job.as_mut().poll(&mut cx).is_pending());
    if k >= 66 {
        accepted(false);
        if polled {
            assert!(job.as_mut().poll(&mut cx).is_pending());
        }
    }
    if k == 132 {
        accepted(true);
    } else {
        locked(|p| {
            let part = k % 66;
            p.used = usize::from(part.saturating_sub(1)) * 64;
            p.command.step = match part {
                0 => Step::Cbw,
                65 => Step::Csw,
                _ => Step::Data,
            };
        });
    }
    if leak {
        core::mem::forget(job);
    } else {
        drop(job);
    }
    assert_eq!(seen.get(), polled);
    assert_eq!(page.0.is_some(), polled || !leak);
    assert_eq!(RESET.load(Relaxed), !leak);
    let _retired = owner.leave();
    assert_eq!(owner.loan.get() == Loan::Idle, !leak);
    locked(|p| {
        assert!(p.phase == Phase::Idle && p.queue.leg == Leg::Off);
        assert_eq!(p.queue.page.is_some(), leak && !polled);
        assert!(p.service(true).is_none() && p.service(false).is_none());
    });
    if let Some(g) = page.storage() {
        assert_eq!(g.as_ptr(), a);
    }
    kani::cover!(leak && k == 1);
    kani::cover!(!leak && k == 65);
    kani::cover!(leak && k == 66 && polled);
    kani::cover!(!leak && k == 67 && !polled);
    kani::cover!(leak && k == 132);
    core::mem::forget(owner);
}

#[cfg(feature = "usb-command-bench")]
fn cache_copy(dst: &mut [u8]) {
    assert!(!CACHED.swap(true, Relaxed));
    assert_eq!(dst.len(), 4096);
    dst[4095] = 0xaa;
}

#[cfg(feature = "usb-command-bench")]
#[kani::proof]
#[kani::unwind(10)]
#[kani::stub(critical_section::acquire, enter)]
#[kani::stub(critical_section::release, exit)]
#[kani::stub(drain, cache_copy)]
#[kani::stub(clear, mask)]
#[kani::stub(detach, reset)]
fn irq_q_cache_exact_once_and_intervening_io() {
    let mut h = crate::usb_host::InterruptStorageHost::new(crate::usb::fd_claim());
    let key = kani::any::<u32>();
    let query = kani::any::<u32>();
    let intervene = kani::any::<bool>();
    let discard = kani::any::<bool>();
    let configured = kani::any::<bool>();
    h.with_port(|port| {
        let mut dst = [[0; 512]; 8];
        port.model_cached(Controller::new(true), key, intervene, configured);
        if discard {
            assert_eq!(port.discard_queued(), !intervene);
        }
        let live = !discard && !intervene && configured;
        let hit = port.take_queued(query, &mut dst);
        assert_eq!(hit, live && key == query);
        assert_eq!(CACHED.load(Relaxed), hit);
        assert_eq!(dst[7][511], if hit { 0xaa } else { 0 });
        assert_eq!(port.take_queued(key, &mut dst), live && !hit);
        assert!(!port.take_queued(key, &mut dst));
        assert_eq!(CACHED.load(Relaxed), live);
        kani::cover!(hit);
        kani::cover!(live && key != query);
        kani::cover!(discard && !intervene);
        kani::cover!(intervene && key == query);
        kani::cover!(!configured && !intervene && key == query);
    });
}

// Keep the offsets concrete in the volatile-copy proof. The separate
// packet isolation proof has a symbolic packet index and byte witness.
fn edge<const START: usize, const OUTSIDE: usize>() {
    let mut page = victim();
    let mut q = Queue::EMPTY;
    q.reserve(&mut page, 0, 10).unwrap();
    q.store(START, START + 64).unwrap();
    let dst = q.page.as_deref().unwrap().as_flattened();
    assert_eq!(&dst[START..START + 64], &[0; 64]);
    assert_eq!(dst[OUTSIDE], 0x9c);
    kani::cover!(dst[START] == 0 && dst[START + 63] == 0 && dst[OUTSIDE] == 0x9c);
}

#[kani::proof]
#[kani::unwind(68)]
fn irq_q_real_copy_first() {
    edge::<0, 64>();
}

#[kani::proof]
#[kani::unwind(68)]
fn irq_q_real_copy_last() {
    edge::<4032, 4031>();
}

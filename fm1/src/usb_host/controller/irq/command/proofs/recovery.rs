//! The observed SETUP passed and CSR0 remained ReqPkt. Start at
//! that control IN. Poll the real packet, then route the result through
//! the production Embassy finish path. No start-up or physical DMA.
use super::super::*;
use crate::usb_host::{InterruptStorageHost, Port, StorageHost};
use core::{
    sync::atomic::{AtomicBool, Ordering::Relaxed},
    task::Context,
};
use critical_section::RestoreState;
use embassy_usb_driver::host::PipeError;
static REQUEST: AtomicBool = AtomicBool::new(false);
static EXPIRED: AtomicBool = AtomicBool::new(false);
static STOPPED: AtomicBool = AtomicBool::new(false);
static ONLINE: AtomicBool = AtomicBool::new(false);
fn enter() -> RestoreState {
    RestoreState::invalid()
}
fn exit(_: RestoreState) {}
fn rd_reg(addr: usize) -> u32 {
    assert_eq!(addr, CON0);
    if ONLINE.load(Relaxed) { 1 << 16 } else { 0 }
}
fn timeout_now() -> u32 {
    if EXPIRED.load(Relaxed) { 12345 } else { 0 }
}
fn reset() {
    STOPPED.store(true, Relaxed);
}
fn output(reg: u8, v: u8) -> Result<(), Error> {
    assert_eq!((reg, v), (crate::usb::CSR0, 0x20));
    assert!(!REQUEST.swap(true, Relaxed));
    Ok(())
}
fn input(reg: u8) -> Result<u8, Error> {
    assert_eq!(reg, crate::usb::CSR0);
    assert!(REQUEST.load(Relaxed));
    Ok(0x20)
}
fn attempt(p: &Port<'_>, shared: bool, online: bool) {
    let mut io = Controller::new(shared);
    io.packet_ticks = 12345;
    let mut cx = Context::from_waker(Waker::noop());
    let result = {
        let mut op = core::pin::pin!(io.packet(Packet::ControlIn));
        assert!(op.as_mut().poll(&mut cx).is_pending());
        assert!(REQUEST.load(Relaxed) && !STOPPED.load(Relaxed));
        EXPIRED.store(true, Relaxed);
        let Poll::Ready(r) = op.as_mut().poll(&mut cx) else {
            panic!("stuck IN")
        };
        r
    };
    assert!(io.busy);
    let e = if online {
        Error::PacketTimeout {
            packet: "CTRL IN",
            status: 0x20,
        }
    } else {
        Error::Disconnected
    };
    assert_eq!(result, Err(e));
    assert_eq!(
        p.model_expiry(io, result),
        Err(if online {
            PipeError::Timeout
        } else {
            PipeError::Disconnected
        })
    );
    assert_eq!(p.last_error(), Some(e));
    assert!(STOPPED.load(Relaxed));
}
#[kani::proof]
#[kani::unwind(10)]
#[kani::stub(critical_section::acquire, enter)]
#[kani::stub(critical_section::release, exit)]
#[kani::stub(crate::registers::read, rd_reg)]
#[kani::stub(rd, input)]
#[kani::stub(wr, output)]
#[kani::stub(cycles, timeout_now)]
#[kani::stub(detach, reset)]
fn irq_fd_pending_control_in() {
    let token = crate::usb::fd_claim();
    let online = kani::any();
    let shared = kani::any();
    ONLINE.store(online, Relaxed);
    if shared {
        let mut h = InterruptStorageHost::new(token);
        h.with_port(|p| attempt(p, true, online));
    } else {
        let mut h = StorageHost {
            port: token,
            _detach: crate::usb::Detach,
        };
        attempt(&h.embassy_port(), false, online);
    }
    kani::cover!(shared && online);
    kani::cover!(!shared && online);
    kani::cover!(!online);
}

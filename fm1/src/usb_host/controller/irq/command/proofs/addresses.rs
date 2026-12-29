//! Check Rust allocation identity before reducing pointers to bus words.
//! Stubs replace MMIO, interrupt masking and the hardware payload. The
//! actual CBW transmitter still executes all 31 volatile byte stores.
use super::super::*;
use crate::usb_host::controller::{CONTROL, EP1_CNT, EP1_TX, OUTPUT, Rx};
use core::sync::atomic::{AtomicU8, Ordering::Relaxed};
use critical_section::RestoreState;
static N: AtomicU8 = AtomicU8::new(0);
static I: AtomicU8 = AtomicU8::new(0);

fn bus<T>(ptr: *const T) -> u32 {
    assert_eq!(ptr.cast::<u8>(), (&raw const OUTPUT).cast::<u8>());
    assert_eq!(N.fetch_add(1, Relaxed), 0);
    0x2000
}
fn emit(reg: usize, value: u32) {
    let n = N.fetch_add(1, Relaxed);
    assert!(n == 1 || n == 2);
    assert_eq!(
        (reg, value),
        if n == 1 {
            (EP1_TX, 0x2000)
        } else {
            (EP1_CNT, 31)
        }
    );
}
fn rd0(_: u8) -> Result<u8, Error> {
    Ok(0)
}
fn wr0(reg: u8, value: u8) -> Result<(), Error> {
    assert_eq!(N.load(Relaxed), 3);
    assert!((reg == TX_ENABLE && value == EP1) || (reg == TXCSR && value == 1));
    Ok(())
}
fn enable(addr: usize, value: u32) {
    assert_eq!((addr, value), (CON0, SIEIE));
}
fn now() -> u32 {
    0
}
#[kani::proof]
#[kani::unwind(33)]
#[kani::stub(crate::registers::bus_address, bus)]
#[kani::stub(crate::registers::write, emit)]
#[kani::stub(crate::registers::set, enable)]
#[kani::stub(rd, rd0)]
#[kani::stub(wr, wr0)]
#[kani::stub(cycles, now)]
fn irq_command_only_publishes_permanent_tx() {
    let mut p = Pump::EMPTY;
    let tag = kani::any();
    let lba = kani::any();
    assert!(p.submit(lba, tag).is_ok());
    assert_eq!(N.load(Relaxed), 3);
    assert!(p.phase == Phase::Armed && p.command.step == Step::Cbw);
    kani::cover!(p.used == 0 && p.command.tag == tag);
}

fn acquire() -> RestoreState {
    RestoreState::invalid()
}
fn release(_: RestoreState) {}
fn check_stage(arena: Rx, dst: &[Cell<u8>], count: usize) -> Result<(), Error> {
    assert!(arena == Rx::Input && count == 64 && dst.len() == 64);
    critical_section::with(|cs| {
        let base = CONTROL.borrow(cs).0.as_ptr().cast::<u8>();
        let offset = usize::from(I.load(Relaxed)) * 64;
        assert_eq!(
            dst.as_ptr().cast::<u8>(),
            base.wrapping_add(offset).cast_const()
        );
        assert!(offset + count <= 4096);
    });
    assert_eq!(N.fetch_add(1, Relaxed), 0);
    Ok(())
}

#[kani::proof]
#[kani::stub(critical_section::acquire, acquire)]
#[kani::stub(critical_section::release, release)]
#[kani::stub(receive_bytes, check_stage)]
fn irq_in_packet_routes_to_private_stage() {
    let i = kani::any::<u8>();
    kani::assume(i < 64);
    I.store(i, Relaxed);
    let start = usize::from(i) * 64;
    assert!(store_packet(start, start + 64).is_ok());
    assert_eq!(N.load(Relaxed), 1);
    kani::cover!(i == 0);
    kani::cover!(i == 32);
    kani::cover!(i == 63);
}

// Use an arbitrary, independently selected status byte. A changed payload
// after release cannot become part of the CSW. All 13 bytes must be taken
// from INPUT while the SIE still grants ownership.
fn status(arena: Rx, dst: &[Cell<u8>], count: usize) -> Result<(), Error> {
    assert!(arena == Rx::Input && count == 13 && dst.len() == 13);
    assert_eq!(N.fetch_add(1, Relaxed), 0);
    dst[usize::from(I.load(Relaxed))].set(0xac);
    Ok(())
}
fn acknowledge(reg: u8, value: u8) -> Result<(), Error> {
    assert_eq!((reg, value), (RXCSR, 0x10));
    assert_eq!(N.fetch_add(1, Relaxed), 1);
    Ok(())
}
#[kani::proof]
#[kani::stub(receive_bytes, status)]
#[kani::stub(wr, acknowledge)]
#[kani::stub(cycles, now)]
fn irq_status_stays_outside_full_stage() {
    let i = kani::any::<u8>();
    kani::assume(i < 13);
    I.store(i, Relaxed);
    let mut p = Pump::EMPTY;
    p.command.step = Step::Csw;
    p.used = BATCH;
    assert_eq!(p.retire_csw(true, 13, 1), Ok(Progress::Done));
    assert_eq!(p.command.status[usize::from(i)], 0xac);
    assert_eq!(N.load(Relaxed), 2);
    assert_eq!(p.used, 4096);
    kani::cover!(i == 12);
}

//! Scripted register reads isolate stale, current, and late completions.
//! The fixture models the handoff only. It does no Fourier arithmetic.

extern crate std;
use self::std::{collections::VecDeque, vec::Vec};
use super::*;
use core::cell::RefCell;

static STORAGE: Storage<130> = Storage::new();

#[derive(Default)]
struct Model {
    status: VecDeque<u32>,
    writes: Vec<(usize, u32)>,
    job: Option<([u32; 4], [i32; 130])>,
}

std::thread_local! { static MODEL: RefCell<Model> = RefCell::default(); }

pub(super) fn read(address: usize) -> u32 {
    assert_eq!(address, CON);
    MODEL.with_borrow_mut(|model| model.status.pop_front().expect("unexpected poll"))
}

pub(super) fn write(address: usize, value: u32) {
    MODEL.with_borrow_mut(|model| {
        model.writes.push((address, value));
        if (address, value) == (CON, START) {
            // SAFETY: Only the ownership test claims this fixture. The
            // driver has ended all CPU borrows before issuing START.
            model.job =
                Some(unsafe { (STORAGE.descriptor.get().read(), STORAGE.data.get().read()) });
        }
    });
}

fn expect(status: &[u32]) {
    MODEL.with_borrow_mut(|model| {
        assert!(model.status.is_empty());
        *model = Model::default();
        model.status.extend(status);
    });
}

#[test]
fn both_addresses_and_full_footprint_must_fit() {
    assert!(inside_sram(0x01c0_0000, 0x7c000));
    assert!(!inside_sram(0x01bf_ffff, 16));
    assert!(!inside_sram(0x01c7_bff0, 17));
    assert!(!inside_sram(usize::MAX, 16));
    assert_eq!(STORAGE.descriptor.get().addr() & 15, 0);
    assert_eq!(STORAGE.data.get().addr() & 15, 0);
}

#[test]
fn a_timeout_reserves_the_descriptor_and_data_even_after_a_late_write() {
    // Only this test consumes the one-shot claim. Other tests can check
    // the storage addresses without accessing the mutable cells.
    let board = Board::init();
    let mut fft = board.take_fft(&STORAGE).expect("first claim");
    assert_eq!(board.take_fft(&STORAGE).err(), Some(Error::Claimed));
    let plan = Plan::real(128, true).expect("supported transform");
    let large = Plan::complex(128, false).expect("supported transform");
    fft.words().expect("idle").fill(42);
    assert_eq!(fft.run(large, 3), Err(Error::TooSmall));
    assert_eq!(fft.run(plan, 0), Err(Error::ZeroBudget));
    MODEL.with_borrow(|model| assert!(model.writes.is_empty()));

    expect(&[ENABLE]);
    assert_eq!(fft.run(plan, 1), Err(Error::Busy));
    MODEL.with_borrow(|model| assert!(model.writes.is_empty()));
    expect(&[DONE, DONE]);
    assert_eq!(fft.run(plan, 1), Err(Error::Busy));
    MODEL.with_borrow(|model| assert_eq!(model.writes, [(CON, CLEAR)]));
    assert_eq!(fft.words().expect("no launch"), [42; 130]);

    // The old DONE clears. A new DONE while ENABLE remains high cannot
    // retire this job. Accept completion on the last allowed poll.
    expect(&[DONE, 0, ENABLE | DONE, ENABLE, DONE]);
    fft.run(plan, 3).expect("completed");
    MODEL.with_borrow(|model| {
        let ptr = registers::bus_address(STORAGE.descriptor.get());
        assert_eq!(
            model.writes,
            [(CON, CLEAR), (CADR, ptr), (CON, START), (CON, CLEAR)]
        );
        let buffer = registers::bus_address(STORAGE.data.get());
        let (descriptor, data) = model.job.expect("published job");
        assert_eq!(descriptor, [0x4080_0607, buffer, buffer, 0]);
        let mut expected = [42; 130];
        expected[1] = 0;
        expected[129] = 0;
        assert_eq!(data, expected);
    });

    // Both guards count against capacity. The descriptor and endpoint
    // writes must agree on the start of the shifted real spectrum.
    assert_eq!(fft.run_inner::<16>(plan, 1), Err(Error::TooSmall));
    let tight = Plan::complex(60, false).expect("supported transform");
    // 8 + 120 words fit, but 8 + 120 + 8 do not.
    assert_eq!(fft.run_inner::<8>(tight, 1), Err(Error::TooSmall));
    fft.words().expect("idle").fill(42);
    expect(&[0, 0, DONE]);
    let small = Plan::real(64, true).expect("supported transform");
    fft.run_inner::<16>(small, 1).expect("guarded inverse");
    MODEL.with_borrow(|model| {
        let (descriptor, data) = model.job.expect("guarded job");
        let buffer = registers::bus_address(STORAGE.data.get()).wrapping_add(64);
        assert_eq!(descriptor, [0x3040_0507, buffer, buffer, 0]);
        let mut expected = [42; 130];
        expected[17] = 0;
        expected[81] = 0;
        assert_eq!(data, expected);
    });

    fft.words().expect("completed")[1] = -7;
    let complex = Plan::complex(64, false).expect("supported transform");
    expect(&[0, 0, ENABLE, ENABLE]);
    assert_eq!(fft.run(complex, 2), Err(Error::Timeout));
    MODEL.with_borrow(|model| {
        assert_eq!(model.job.expect("last launch").1[1], -7);
        assert_eq!(model.writes.last(), Some(&(CON, START)));
    });
    // SAFETY: The simulated engine still owns both cells after timeout.
    // No CPU reference survived launch. Write as a late DMA would.
    unsafe { STORAGE.data.get().cast::<i32>().write(99) };
    expect(&[DONE]);
    assert_eq!(fft.words().err(), Some(Error::Poisoned));
    assert_eq!(fft.run(plan, 2), Err(Error::Poisoned));
    MODEL.with_borrow(|model| {
        assert_eq!(model.status.len(), 1);
        assert!(model.writes.is_empty());
    });
    static NEXT: Storage<256> = Storage::new();
    assert_eq!(board.take_fft(&NEXT).err(), Some(Error::Claimed));
}

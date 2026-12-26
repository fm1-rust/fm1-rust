extern crate alloc;
extern crate std;

use super::{Aes128, Error};
use alloc::vec::Vec;
use core::{
    cell::{Cell, RefCell},
    num::NonZeroU32,
    panic::AssertUnwindSafe,
};

const CON: usize = 0x41200;
const DATA: usize = 0x41204;
const KEY: usize = 0x41208;
const TIMEOUT: u32 = 8;

// NIST SP 800-38A F.1.1, first two blocks under one key. The model
// supplies the result words independently of the driver's conversion.
const KEY_BYTES: [u8; 16] = 0x2b7e1516_28aed2a6_abf71588_09cf4f3c_u128.to_be_bytes();
const FIRST: [u8; 16] = 0x6bc1bee2_2e409f96_e93d7e11_7393172a_u128.to_be_bytes();
const NEXT: [u8; 16] = 0xae2d8a57_1e03ac9c_9eb76fac_45af8e51_u128.to_be_bytes();

std::thread_local! {
    static STATUS: Cell<u32> = const { Cell::new(0xc0) };
    static WRITES: RefCell<Vec<(usize, u32)>> = const { RefCell::new(Vec::new()) };
    static RESULTS: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
    static READS: Cell<usize> = const { Cell::new(0) };
    static TICK: Cell<u32> = const { Cell::new(u32::MAX) };
    static STEP: Cell<u32> = const { Cell::new(1) };
    static STALL: Cell<bool> = const { Cell::new(false) };
}

fn read(address: usize) -> u32 {
    READS.set(READS.get().wrapping_add(1));
    if address == CON {
        return STATUS.get();
    }
    assert_eq!(STATUS.get(), 0x80, "result before acknowledgement");
    RESULTS.with_borrow_mut(|trace| {
        let words = [
            0x3ad7_7bb4,
            0x0d7a_3660,
            0xa89e_caf3,
            0x2466_ef97,
            0xf5d3_d585,
            0x03b9_699d,
            0xe785_895a,
            0x96fd_baaf,
        ];
        let word = words[trace.len()];
        trace.push(address);
        word
    })
}

fn write(address: usize, value: u32) {
    WRITES.with_borrow_mut(|trace| trace.push((address, value)));
    if address == CON {
        // Model self-clearing commands. Keep bit 7 set to ensure that
        // changing the key size or acknowledging leaves other bits alone.
        STATUS.set(match value {
            0x90 if !STALL.get() => 0xa0,
            0x81 if !STALL.get() => 0x84,
            0x20a0 | 0x1084 | 0x90 | 0x81 => 0x80,
            _ => value,
        });
    }
}

fn now() -> u32 {
    TICK.replace(TICK.get().wrapping_add(STEP.get()))
}

fn engine() -> Aes128 {
    Aes128::simulated(read, write, now, NonZeroU32::new(TIMEOUT).expect("nonzero"))
}

#[test]
fn two_blocks_stream_words_and_read_each_result_once() {
    let mut aes = engine();
    let mut key = aes.prepare(&KEY_BYTES).expect("key across timer wrap");
    assert_eq!(
        key.encrypt(&FIRST),
        Ok(0x3ad77bb4_0d7a3660_a89ecaf3_2466ef97_u128.to_be_bytes())
    );
    assert_eq!(
        key.encrypt(&NEXT),
        Ok(0xf5d3d585_03b9699d_e785895a_96fdbaaf_u128.to_be_bytes())
    );
    assert_eq!(
        WRITES.take(),
        [
            (KEY, 0x2b7e_1516),
            (KEY, 0x28ae_d2a6),
            (KEY, 0xabf7_1588),
            (KEY, 0x09cf_4f3c),
            (CON, 0x80),
            (CON, 0x90),
            (CON, 0x20a0),
            (DATA, 0x6bc1_bee2),
            (DATA, 0x2e40_9f96),
            (DATA, 0xe93d_7e11),
            (DATA, 0x7393_172a),
            (CON, 0x81),
            (CON, 0x1084),
            (DATA, 0xae2d_8a57),
            (DATA, 0x1e03_ac9c),
            (DATA, 0x9eb7_6fac),
            (DATA, 0x45af_8e51),
            (CON, 0x81),
            (CON, 0x1084),
        ]
    );
    assert_eq!(
        RESULTS.take(),
        [
            0x41218, 0x41214, 0x41210, 0x4120c, 0x41218, 0x41214, 0x41210, 0x4120c
        ]
    );
}

#[test]
fn stale_status_stops_before_the_first_write() {
    for status in [0x20, 0x04, 0x08] {
        let mut aes = engine();
        STATUS.set(status);
        assert_eq!(aes.prepare(&KEY_BYTES).err(), Some(Error::Stale(status)));
        STATUS.set(0);
        assert_eq!(aes.prepare(&KEY_BYTES).err(), Some(Error::Faulted));
    }
    assert!(WRITES.take().is_empty());
    assert_eq!(READS.get(), 3);
}

#[test]
fn stopped_clock_still_bounds_key_wait() {
    STALL.set(true);
    STEP.set(0);
    let mut aes = engine();
    assert_eq!(aes.prepare(&KEY_BYTES).err(), Some(Error::KeyTimeout(0x80)));
    // Initial status, key size, command, and at most 16,384 polls.
    assert_eq!(READS.get(), 3 + 16_384);
    assert_eq!(WRITES.take().last(), Some(&(CON, 0x90)));
}

#[test]
fn late_completion_cannot_revive_either_handle() {
    let mut aes = engine();
    let mut key = aes.prepare(&KEY_BYTES).expect("key");
    STALL.set(true);
    TICK.set(u32::MAX);
    assert_eq!(key.encrypt(&FIRST), Err(Error::BlockTimeout(0x80)));
    assert_eq!(TICK.get(), TIMEOUT);
    assert!(RESULTS.take().is_empty());
    assert_eq!(WRITES.take().last(), Some(&(CON, 0x81)));

    STATUS.set(0x84);
    READS.set(0);
    assert_eq!(key.encrypt(&NEXT), Err(Error::Faulted));
    assert_eq!(aes.prepare(&KEY_BYTES).err(), Some(Error::Faulted));
    assert_eq!(READS.get(), 0);
    assert!(WRITES.take().is_empty());
}

#[test]
fn completion_at_deadline_is_too_late() {
    STEP.set(TIMEOUT);
    let mut aes = engine();
    assert_eq!(aes.prepare(&KEY_BYTES).err(), Some(Error::KeyTimeout(0xa0)));
    assert_eq!(WRITES.take().last(), Some(&(CON, 0x90)));
}

#[test]
fn unwinding_after_port_writes_leaves_engine_faulted() {
    let mut aes = Aes128::simulated(
        read,
        write,
        || std::panic::resume_unwind(alloc::boxed::Box::new(())),
        NonZeroU32::MIN,
    );
    let result = std::panic::catch_unwind(AssertUnwindSafe(|| {
        let _ = aes.prepare(&KEY_BYTES);
    }));
    assert!(result.is_err());
    assert_eq!(WRITES.take().last(), Some(&(CON, 0x80)));
    assert_eq!(aes.prepare(&KEY_BYTES).err(), Some(Error::Faulted));
    assert!(WRITES.take().is_empty());
}

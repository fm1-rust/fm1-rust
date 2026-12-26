//! Run both CCM paths against a synchronous model of the WL82 ports.
//! Public known answers in the benchmark check the cryptographic result.

use crate::bench::{Failure, run};
use aes::{
    Aes128Enc,
    cipher::{Array, BlockCipherEncrypt, KeyInit},
};
use core::{cell::RefCell, num::NonZeroU32};
use wl82_hal::aes::{Aes128, Error};

#[derive(Default)]
struct Model {
    status: u32,
    words: u128,
    cipher: Option<Aes128Enc>,
    result: [u32; 4],
    setups: usize,
    blocks: usize,
    corrupt_next: bool,
    stall_at: Option<usize>,
    tick: u32,
}

thread_local! {
    static PORTS: RefCell<Model> = RefCell::new(Model::default());
}

fn read(addr: usize) -> u32 {
    PORTS.with_borrow(|m| match addr {
        0x41200 => m.status,
        0x41218 => m.result[0],
        0x41214 => m.result[1],
        0x41210 => m.result[2],
        0x4120c => m.result[3],
        _ => unreachable!("unexpected register read"),
    })
}

fn write(addr: usize, word: u32) {
    PORTS.with_borrow_mut(|m| match (addr, word) {
        // Both streaming ports take four words, most significant first.
        (0x41208 | 0x41204, _) => m.words = (m.words << 32) | u128::from(word),
        (0x41200, 0x10) => {
            m.setups += 1;
            m.cipher = Some(Aes128Enc::new(&m.words.to_be_bytes().into()));
            m.status = 0x20;
        }
        (0x41200, 1) => {
            m.blocks = m.blocks.wrapping_add(1);
            if m.stall_at == Some(m.blocks) {
                m.status = 1;
                return;
            }
            let mut block = Array::from(m.words.to_be_bytes());
            m.cipher
                .as_ref()
                .expect("prepared key")
                .encrypt_block(&mut block);
            for (dst, &bytes) in m.result.iter_mut().zip(block.as_chunks::<4>().0) {
                *dst = u32::from_be_bytes(bytes);
            }
            if core::mem::take(&mut m.corrupt_next) {
                m.result[0] ^= 1;
            }
            m.status = 4;
        }
        (0x41200, 0 | 0x2020 | 0x1004) => m.status = 0,
        _ => unreachable!("unexpected register write"),
    });
}

fn tick() -> u32 {
    PORTS.with_borrow_mut(|m| {
        m.tick = m.tick.wrapping_add(1);
        m.tick
    })
}

fn device(stall_at: Option<usize>) -> Aes128 {
    PORTS.set(Model {
        stall_at,
        ..Model::default()
    });
    Aes128::simulated(
        read,
        write,
        tick,
        NonZeroU32::new(8).expect("nonzero timeout"),
    )
}

#[test]
fn peak_across_all_packets_and_timer_wrap() {
    let mut calls = 0_usize;
    // Make round two the slowest in every row and wrap during its
    // first operation. The other rounds each take one microsecond.
    let mut now = u32::MAX - 8 * 24 - 32;
    let rows = run(&mut device(None), || {
        let t = now;
        let round = calls / 8 % 16;
        now = now.wrapping_add(if round == 1 { 48 } else { 24 });
        calls = calls.wrapping_add(1);
        t
    })
    .unwrap_or_else(|f| unreachable!("{}: {}", f.stage, f.reason));
    assert_eq!(calls, crate::LENGTHS.len() * 16 * 4 * 2);
    assert_eq!(rows, [[2; 4]; crate::LENGTHS.len()]);

    // One setup per HW operation. Each vector is sealed, opened,
    // and opened with a bad tag. Each other trial runs TX and RX.
    let blocks = |n: usize| 3 + 2 * n.div_ceil(16);
    let vectors = 3 * (blocks(1) + blocks(27));
    let sweep = 4 * (1..=251).map(blocks).sum::<usize>();
    let timed = 32 * crate::LENGTHS.into_iter().map(blocks).sum::<usize>();
    PORTS.with_borrow(|m| {
        assert_eq!(m.setups, 6 + 4 * 251 + 32 * crate::LENGTHS.len());
        assert_eq!(m.blocks, vectors + sweep + timed);
    });
}

#[test]
fn one_wrong_result_in_the_first_timed_packet_stops_the_run() {
    let mut calls = 0;
    let failure = run(&mut device(None), || {
        if calls == 0 {
            PORTS.with_borrow_mut(|m| m.corrupt_next = true);
        }
        calls += 1;
        calls
    })
    .expect_err("first HW tag must differ");
    assert_eq!(failure.reason, "TX MISMATCH");
    assert_eq!(failure.length, 1);
    assert_eq!(calls, 4);
}

#[test]
fn mid_packet_timeout_cannot_pass_as_a_software_result() {
    let mut aes = device(Some(3));
    let failure: Failure = run(&mut aes, tick).expect_err("stalled third block");
    assert_eq!(failure.reason, "BLOCK TIMEOUT");
    assert_eq!(failure.status, 1);
    assert!(matches!(aes.prepare(&[0; 16]), Err(Error::Faulted)));
    PORTS.with_borrow(|m| assert_eq!(m.blocks, 3));
}

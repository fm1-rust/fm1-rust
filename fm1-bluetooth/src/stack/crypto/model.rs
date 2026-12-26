//! Model the synchronous AES ports as in tools/ccm-check.
extern crate std;
use super::{BleSession, Packet, PacketError};
use crate::stack::simulation::Radio;
use aes::{
    Aes128Enc,
    cipher::{Array, BlockCipherEncrypt, KeyInit},
};
use core::{cell::RefCell, num::NonZeroU32};
use fm1::bluetooth::PacketAes;
use fm1::bluetooth::aes::{Aes128, Error};

#[derive(Default)]
struct Model {
    status: u32,
    words: u128,
    cipher: Option<Aes128Enc>,
    result: [u32; 4],
    blocks: usize,
    stall_at: Option<usize>,
    tick: u32,
}

std::thread_local! {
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
fn every_block_fault_discards_output_and_preserves_nonce() {
    // Exercise a partial final block after fifteen full blocks. Count
    // calls in a successful pass before stalling each one in turn.
    let session = |central| BleSession::new(&[3; 16], [5; 8], central);
    let mut reference = [42; 255];
    assert!(session(true).encrypt(2, &mut reference));
    for tx in [true, false] {
        let mut stall = None;
        loop {
            let mut aes = Radio::new();
            aes.aes = Some(PacketAes::new(device(stall)));
            let mut state = session(tx);
            let mut output = if tx { [42; 255] } else { [0; 255] };
            let run = |state: &mut BleSession, aes: &mut Radio, output: &mut [u8; 255]| {
                let packet = if tx {
                    Packet::Seal(output)
                } else {
                    Packet::Open(&reference, &mut output[..251])
                };
                state.protect(aes, 2, packet)
            };
            let result = run(&mut state, &mut aes, &mut output);
            if stall.is_none() {
                assert_eq!(result, Ok(()));
                assert_eq!(aes.aes.as_ref().expect("simulated AES").status(), (1, None));
                stall = Some(PORTS.with_borrow(|m| m.blocks));
                assert_eq!(stall, Some(35));
            } else {
                assert_eq!(result, Err(PacketError::Hardware));
                assert!(matches!(
                    aes.aes.as_ref().expect("simulated AES").status(),
                    (0, Some(Error::BlockTimeout(_)))
                ));
                assert_eq!((state.tx.ctr, state.rx.ctr), (0, 0));
                assert!(output[..if tx { 255 } else { 251 }].iter().all(|&b| b == 0));
                output.fill(if tx { 42 } else { 0 });
                assert_eq!(
                    run(&mut state, &mut aes, &mut output),
                    Err(PacketError::Hardware)
                );
                assert_eq!((state.tx.ctr, state.rx.ctr), (0, 0));
                assert_eq!(output, [0; 255]);
                assert_eq!(PORTS.with_borrow(|m| Some(m.blocks)), stall);
                stall = stall.and_then(|n| n.checked_sub(1));
            }
            if result.is_ok() {
                if tx {
                    assert_eq!(output, reference)
                } else {
                    assert_eq!(output[..251], [42; 251])
                }
                assert_eq!(
                    (state.tx.ctr, state.rx.ctr),
                    (u32::from(tx), u32::from(!tx))
                );
            }
            if stall == Some(0) {
                break;
            }
        }
    }
}

#[test]
fn bad_mic_does_not_quarantine_hardware() {
    let mut engine = Radio::new();
    engine.aes = Some(PacketAes::new(device(None)));
    let mut tx = BleSession::new(&[1; 16], [2; 8], true);
    let mut rx = BleSession::new(&[1; 16], [2; 8], false);
    let mut packet = [6, 0, 0, 0, 0];
    assert!(tx.encrypt(3, &mut packet));
    let mut output = [0; 1];
    packet[4] ^= 1;
    assert_eq!(
        rx.protect(&mut engine, 3, Packet::Open(&packet, &mut output)),
        Err(PacketError::Rejected)
    );
    assert_eq!(rx.rx.ctr, 0);
    packet[4] ^= 1;
    assert_eq!(
        rx.protect(&mut engine, 3, Packet::Open(&packet, &mut output)),
        Ok(())
    );
    assert_eq!(output, [6]);
    assert_eq!(
        engine.aes.as_ref().expect("simulated AES").status(),
        (2, None)
    );
}

pub(in crate::stack) fn working_engine() -> PacketAes {
    PacketAes::new(device(None))
}

pub(in crate::stack) fn stalled_engine(stall: usize) -> PacketAes {
    PacketAes::new(if stall == 0 {
        Aes128::simulated(|_| 0, |_, _| {}, || 0, NonZeroU32::MIN)
    } else {
        device(Some(stall))
    })
}

#[test]
fn hardware_key_derivation_fails_closed() {
    for stall in 0..=2 {
        let mut radio = Radio::new();
        radio.aes = Some(stalled_engine(stall));
        assert!(
            super::ble_smp_c1(
                &mut radio,
                &[0; 16],
                &[3; 16],
                &[1; 7],
                &[2; 7],
                (0, &[4; 6]),
                (1, &[5; 6])
            )
            .is_none()
        );
        assert!(super::ble_smp_s1(&mut radio, &[0; 16], &[1; 16], &[2; 16]).is_none());
        assert!(BleSession::from_exchange(&mut radio, [1; 16], &[2; 12], &[3; 12], true).is_none());
    }
}

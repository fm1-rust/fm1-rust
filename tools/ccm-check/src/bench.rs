//! Compare two instantiations of the same RustCrypto CCM code. Keep the
//! software schedule across packets and charge hardware for one setup
//! per packet. No screen drawing or fixture generation is timed.

use crate::{LENGTHS, adapter::Adapter};
use aes::{
    Aes128Enc,
    cipher::{
        BlockCipherEncrypt, KeyInit,
        consts::{U4, U13, U16},
    },
};
use ccm::{Ccm, aead::AeadInOut};
use core::hint::black_box;
use wl82_hal::aes::{Aes128, Error};

pub(crate) type Rows = [[u32; 4]; LENGTHS.len()];
type Mic = [u8; 4];
const MAX: usize = 251;
const KEY: [u8; 16] = 0x99ad1b52_26a37e3e_058e3b8e_27c2c666_u128.to_be_bytes();

#[derive(Debug)]
pub(crate) struct Failure {
    pub(crate) stage: &'static str,
    pub(crate) reason: &'static str,
    pub(crate) status: u32,
    pub(crate) length: usize,
}

#[derive(Clone, Copy)]
enum Operation {
    Seal,
    Open(Mic),
}

enum Fault {
    Hardware(Error),
    Rejected,
    Check(&'static str),
}

impl Fault {
    fn report(self, stage: &'static str, length: usize) -> Failure {
        let (reason, status) = match self {
            Self::Hardware(Error::Stale(s)) => ("STALE STATUS", s),
            Self::Hardware(Error::KeyTimeout(s)) => ("KEY TIMEOUT", s),
            Self::Hardware(Error::BlockTimeout(s)) => ("BLOCK TIMEOUT", s),
            Self::Hardware(_) => ("ENGINE FAULT", 0),
            Self::Rejected => ("CCM ERROR", 0),
            Self::Check(reason) => (reason, 0),
        };
        Failure {
            stage,
            reason,
            status,
            length,
        }
    }
}

struct Packet {
    nonce: [u8; 13],
    header: u8,
}

impl Packet {
    // One authenticated header byte, a 13-byte nonce, and a detached
    // four-byte tag. RustCrypto handles formatting, padding, and checks.
    #[inline(never)]
    fn apply<C: BlockCipherEncrypt<BlockSize = U16>>(
        &self,
        cipher: &C,
        data: &mut [u8],
        op: Operation,
    ) -> Result<Mic, Fault> {
        let mode = Ccm::<_, U4, U13>::from(cipher);
        let nonce = self.nonce.into();
        let aad = [self.header];
        match op {
            Operation::Seal => mode
                .encrypt_inout_detached(&nonce, &aad, data.into())
                .map(Into::into),
            Operation::Open(mic) => mode
                .decrypt_inout_detached(&nonce, &aad, data.into(), &mic.into())
                .map(|()| mic),
        }
        .map_err(|_| Fault::Rejected)
    }

    fn process(
        &self,
        device: Option<&mut Aes128>,
        software: &Aes128Enc,
        data: &mut [u8],
        op: Operation,
    ) -> Result<Mic, Fault> {
        let Some(hw) = device else {
            return self.apply(software, data, op);
        };
        let key = hw.prepare(&KEY).map_err(Fault::Hardware)?;
        let adapter = Adapter::new(key, software);
        let result = self.apply(&adapter, data, op);
        // Even an expected authentication rejection must not mask an
        // engine failure. Discard any output recovered via software.
        if let Err(error) = adapter.finish() {
            data.fill(0);
            return Err(Fault::Hardware(error));
        }
        result
    }
}

// Bluetooth Core 6.1, Vol 6, Part C, section 1.2, START_ENC_RSP1
// and LL_DATA2. Octets below are in CCM input and output order.
// https://www.bluetooth.com/wp-content/uploads/Files/Specification/HTML/Core-61/out/en/low-energy-controller/sample-data.html
const VECTORS: [(Packet, &[u8], &[u8], Mic); 2] = [
    (
        Packet {
            nonce: [
                0, 0, 0, 0, 0x80, 0x24, 0xab, 0xdc, 0xba, 0xbe, 0xba, 0xaf, 0xde,
            ],
            header: 3,
        },
        &[6],
        &[0x9f],
        [0xcd, 0xa7, 0xf4, 0x48],
    ),
    (
        Packet {
            nonce: [
                1, 0, 0, 0, 0, 0x24, 0xab, 0xdc, 0xba, 0xbe, 0xba, 0xaf, 0xde,
            ],
            header: 2,
        },
        b"\x17\x0076543210ABCDEFGHIJKLMNOPQ",
        &[
            0xf3, 0x88, 0x81, 0xe7, 0xbd, 0x94, 0xc9, 0xc3, 0x69, 0xb9, 0xa6, 0x68, 0x46, 0xdd,
            0x47, 0x86, 0xaa, 0x8c, 0x39, 0xce, 0x54, 0x0d, 0x0d, 0xae, 0x3a, 0xdc, 0xdf,
        ],
        [0x89, 0xb9, 0x60, 0x88],
    ),
];

fn known_answers(mut hw: Option<&mut Aes128>, sw: &Aes128Enc) -> Result<(), Failure> {
    let stage = if hw.is_some() {
        "HW VECTOR"
    } else {
        "SW VECTOR"
    };
    for (packet, plain, encrypted, mic) in VECTORS {
        let fail = |error: Fault| error.report(stage, plain.len());
        let mut scratch = [0; 27];
        let data = &mut scratch[..plain.len()];
        data.copy_from_slice(plain);
        let tag = packet
            .process(hw.as_deref_mut(), sw, data, Operation::Seal)
            .map_err(fail)?;
        if data != encrypted || tag != mic {
            return Err(fail(Fault::Check("TX MISMATCH")));
        }
        packet
            .process(hw.as_deref_mut(), sw, data, Operation::Open(mic))
            .map_err(fail)?;
        if data != plain {
            return Err(fail(Fault::Check("RX MISMATCH")));
        }

        // The backend and the mode must agree on failure as well.
        data.copy_from_slice(encrypted);
        let mut wrong = mic;
        wrong[0] ^= 1;
        match packet.process(hw.as_deref_mut(), sw, data, Operation::Open(wrong)) {
            Err(Fault::Rejected) if data.iter().all(|&x| x == 0) => {}
            Err(Fault::Rejected) => return Err(fail(Fault::Check("RX NOT CLEARED"))),
            Err(error) => return Err(fail(error)),
            Ok(_) => return Err(fail(Fault::Check("BAD TAG ACCEPTED"))),
        }
    }
    Ok(())
}

// Each pair uses identical public test inputs. Distinguish the sweep
// from the 16 timed rounds, and exercise the high counter and direction
// bits. No nonce or payload here comes from a live connection.
#[inline(never)]
fn compare(
    hw: &mut Aes128,
    sw: &Aes128Enc,
    length: usize,
    trial: u8,
    mut now: impl FnMut() -> u32,
    peaks: &mut [u32; 4],
) -> Result<(), Failure> {
    let packet = Packet {
        nonce: [
            length as u8,
            trial,
            0xff,
            0xff,
            0x43 | ((trial & 1) << 7),
            1,
            2,
            3,
            4,
            5,
            6,
            7,
            8,
        ],
        header: 2,
    };
    let mut original = [0; MAX];
    let plain = &mut original[..length];
    for (i, x) in plain.iter_mut().enumerate() {
        *x = (i as u8).wrapping_mul(73).wrapping_add(trial);
    }
    let mut a = [0; MAX];
    let mut b = [0; MAX];
    let a = &mut a[..length];
    let b = &mut b[..length];
    a.copy_from_slice(plain);
    b.copy_from_slice(plain);

    let mut measure = |col: usize, device: Option<&mut Aes128>, data: &mut [u8], op| {
        let stage = ["SW TX", "HW TX", "SW RX", "HW RX"][col];
        let start = if trial >= 2 { now() } else { 0 };
        let result = packet.process(device, sw, black_box(data), op);
        black_box((&data, &result));
        let elapsed = if trial >= 2 {
            now().wrapping_sub(start)
        } else {
            0
        };
        let mic = result.map_err(|e| e.report(stage, length))?;
        if trial >= 2 && elapsed == 0 {
            return Err(Fault::Check("TIMER4 STOPPED").report(stage, length));
        }
        peaks[col] = peaks[col].max(elapsed);
        Ok(mic)
    };

    // Check every timed packet, including both independent plaintext
    // recoveries. The comparison and copies stay outside each interval.
    let tag = measure(0, None, a, Operation::Seal)?;
    let hw_tag = measure(1, Some(hw), b, Operation::Seal)?;
    if a != b || tag != hw_tag {
        return Err(Fault::Check("TX MISMATCH").report("COMPARE", length));
    }
    measure(2, None, a, Operation::Open(tag))?;
    measure(3, Some(hw), b, Operation::Open(hw_tag))?;
    if a != plain || b != plain {
        return Err(Fault::Check("RX MISMATCH").report("COMPARE", length));
    }
    Ok(())
}

#[inline(never)]
pub(crate) fn run(hw: &mut Aes128, mut now: impl FnMut() -> u32) -> Result<Rows, Failure> {
    let sw = Aes128Enc::new(&black_box(KEY).into());
    known_answers(None, &sw)?;
    known_answers(Some(hw), &sw)?;

    // Exercise all nonempty lengths with both values of the direction
    // bit. The sweep is untimed.
    for length in 1..=MAX {
        for trial in [0, 1] {
            compare(hw, &sw, length, trial, &mut now, &mut [0; 4])?;
        }
    }

    let mut rows = [[0; 4]; LENGTHS.len()];
    for (row, length) in rows.iter_mut().zip(LENGTHS) {
        for trial in 2..18 {
            compare(hw, &sw, length, trial, &mut now, row)?;
        }
        // TIMER4 runs from the 24 MHz crystal. Round the maximum up
        // only once, after collecting all 16 measurements in ticks.
        *row = row.map(|ticks| ticks.div_ceil(fm1::time::Timers::CRYSTAL_HZ / 1_000_000));
    }
    Ok(rows)
}

//! Check startup in layers. A bridge read can return any byte, including
//! retained settings or a level that never changes after a write.
#![allow(dead_code, reason = "Kani stubs have no ordinary Rust callers.")]

use super::*;
use core::sync::atomic::{AtomicU8, Ordering::Relaxed};

fn response() -> Result<u8, Error> {
    match kani::any::<u8>() {
        0 => Err(Error::Busy),
        1 => Err(Error::Timeout),
        _ => Ok(kani::any()),
    }
}

mod supplies {
    use super::*;

    static DUE: AtomicU32 = AtomicU32::new(0);
    static PREVIOUS: AtomicU8 = AtomicU8::new(0);
    static COUNT: AtomicU32 = AtomicU32::new(0);

    fn access(command: u8, address: u8, data: u8) -> Result<u8, Error> {
        assert_eq!(DUE.load(Relaxed), 0);
        COUNT.fetch_add(1, Relaxed);
        let result = response();
        match (command, address, data) {
            (READ, 6 | 9, _) => {
                if let Ok(level) = result {
                    PREVIOUS.store(level, Relaxed);
                }
            }
            (WRITE, 6 | 9, _) => {
                let mask = if address == 6 { 7 } else { 15 };
                let before = PREVIOUS.load(Relaxed);
                assert_eq!(data & !mask, before & !mask);
                assert_eq!(data & mask, (before & mask) + 1);
                DUE.store(2_400, Relaxed);
            }
            (OR, 0, 4 | 8) | (AND, 0, 0xfb) => DUE.store(24_000, Relaxed),
            _ => {}
        }
        result
    }

    fn settle(cycles: u32) {
        assert_eq!(DUE.swap(0, Relaxed), cycles);
    }

    #[kani::proof]
    #[kani::unwind(16)]
    #[kani::stub(transfer, access)]
    #[kani::stub(crate::time::wait_cycles, settle)]
    fn ramp_settles_even_on_error() {
        let result = set_up_supplies();
        assert_eq!(DUE.load(Relaxed), 0);
        // At most two transfers per ramp level, the converter read and
        // three switches, then nine fixed accesses.
        assert!(COUNT.load(Relaxed) <= 2 * (7 + 15) + 4 + 9);
        kani::cover!(result.is_ok());
        kani::cover!(result == Err(Error::Timeout));
    }
}

mod startup {
    use super::*;

    static SYSTEM: AtomicU32 = AtomicU32::new(0);
    static FLAGS: AtomicU32 = AtomicU32::new(u32::MAX);
    static PHASE: AtomicU8 = AtomicU8::new(0);
    static ATTEMPTS: AtomicU8 = AtomicU8::new(0);

    fn read(address: usize) -> u32 {
        let value = kani::any();
        if address == 0x100c0 {
            assert_eq!(PHASE.swap(1, Relaxed), 0);
            SYSTEM.store(value, Relaxed);
        }
        value
    }

    fn snapshot(command: u8, address: u8, data: u8) -> Result<u8, Error> {
        assert_eq!(PHASE.swap(2, Relaxed), 1);
        assert_eq!((command, address, data), (READ, 0x12, 0x5e));
        let flags = response();
        FLAGS.store(flags.map_or(u32::MAX, u32::from), Relaxed);
        flags
    }

    fn write(address: usize, value: u32) {
        match (address, value) {
            (0x10800, 0x4009) => assert_eq!(PHASE.swap(3, Relaxed), 2),
            (0x10900, 0x4019) => assert_eq!(PHASE.swap(4, Relaxed), 3),
            _ => assert!(PHASE.load(Relaxed) >= 2),
        }
    }

    fn attempt() -> Result<(), Error> {
        assert_eq!(PHASE.load(Relaxed), 4);
        ATTEMPTS.fetch_add(1, Relaxed);
        response().map(|_| ())
    }

    #[kani::proof]
    #[kani::unwind(17)]
    #[kani::stub(registers::read, read)]
    #[kani::stub(registers::write, write)]
    #[kani::stub(transfer, snapshot)]
    #[kani::stub(set_up_supplies, attempt)]
    fn board_handoff() {
        let board = Board::init();
        let calls = ATTEMPTS.load(Relaxed);
        assert!((1..=3).contains(&calls));
        match board.supply_setup {
            SupplySetup::Complete { attempts } => assert_eq!(attempts, calls),
            SupplySetup::Failed(_) => assert_eq!(calls, 3),
            SupplySetup::Unavailable => panic!("board skipped supply setup"),
        }
        let power = board.take_power().expect("first power claim");
        let cause = power.reset_cause();
        assert_eq!(cause.system, SYSTEM.load(Relaxed));
        assert_eq!(cause.p33, u8::try_from(FLAGS.load(Relaxed)).ok());
        assert!(board.take_power().is_none());
        drop(power);
        assert_eq!(board.take_power().unwrap().reset_cause(), cause);
        kani::cover!(matches!(board.supply_setup, SupplySetup::Failed(_)));
        kani::cover!(cause.p33.is_some());
    }
}

mod bridge {
    use super::*;

    static CONTROL: AtomicU32 = AtomicU32::new(0);
    static RECEIVED: AtomicU32 = AtomicU32::new(0);
    static SENT: AtomicU32 = AtomicU32::new(0);
    static STEP: AtomicU8 = AtomicU8::new(0);
    static STALL: AtomicU8 = AtomicU8::new(0);

    // One select, up to three groups of (data, start, readback, poll),
    // then either the reply and deselect or just deselect on timeout.
    fn read(address: usize) -> u32 {
        match STEP.fetch_add(1, Relaxed) {
            0 | 4 | 8 | 12 => {
                assert_eq!(address, CON);
                CONTROL.load(Relaxed)
            }
            14 => {
                assert_eq!(address, DAT);
                RECEIVED.load(Relaxed)
            }
            _ => panic!("unexpected P33 read"),
        }
    }

    fn write(address: usize, value: u32) {
        let idle = CONTROL.load(Relaxed) & !START;
        let selected = (idle & !RTC) | SELECT;
        let step = STEP.fetch_add(1, Relaxed);
        if step == STALL.load(Relaxed) + 1 || step == 15 {
            assert_eq!((address, value), (CON, idle));
            return;
        }
        match step {
            1 => assert_eq!((address, value), (CON, selected)),
            2 | 6 | 10 => {
                assert_eq!(address, DAT);
                assert_eq!(value, SENT.load(Relaxed) & 0xff);
                SENT.store(SENT.load(Relaxed) >> 8, Relaxed);
            }
            3 | 7 | 11 => assert_eq!((address, value), (CON, selected | START)),
            _ => panic!("unexpected P33 write"),
        }
    }

    fn poll() -> Result<(), Error> {
        let step = STEP.fetch_add(1, Relaxed);
        assert!(matches!(step, 5 | 9 | 13));
        if step == STALL.load(Relaxed) {
            Err(Error::Timeout)
        } else {
            Ok(())
        }
    }

    #[kani::proof]
    #[kani::unwind(4)]
    #[kani::stub(registers::read, read)]
    #[kani::stub(registers::write, write)]
    #[kani::stub(wait_ready, poll)]
    fn p33_frame_and_release() {
        let [command, address, data] = kani::any();
        let control = kani::any();
        let reply = kani::any::<u32>();
        // A stall at one of the three polls, or no stall.
        let stall = [5, 9, 13, 17][usize::from(kani::any::<u8>() & 3)];
        STALL.store(stall, Relaxed);
        CONTROL.store(control, Relaxed);
        SENT.store(u32::from_le_bytes([command, address, data, 0]), Relaxed);
        RECEIVED.store(reply, Relaxed);
        let result = transfer(command, address, data);
        let steps = STEP.load(Relaxed);
        if control & (BUSY | SELECT) != 0 {
            assert_eq!((result, steps), (Err(Error::Busy), 1));
        } else if stall < 17 {
            assert_eq!((result, steps), (Err(Error::Timeout), stall + 2));
        } else {
            assert_eq!((result, steps), (Ok(reply.to_le_bytes()[0]), 16));
        }
        kani::cover!(result.is_ok());
        kani::cover!(result == Err(Error::Timeout));
        kani::cover!(result == Err(Error::Busy));
    }
}

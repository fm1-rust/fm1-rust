extern crate alloc;
extern crate std;

use super::{Divider, Spi1};
use alloc::{format, vec::Vec};
use core::{
    cell::{Cell, RefCell},
    num::NonZeroU32,
};

const CON: usize = 0x11d00;

#[derive(Debug, PartialEq)]
enum Access {
    Read,
    Write(usize, u32),
}
use Access::{Read, Write};

std::thread_local! {
    static STATUS: Cell<u32> = const { Cell::new(0) };
    static TRACE: RefCell<Vec<Access>> = const { RefCell::new(Vec::new()) };
}

fn read(address: usize) -> u32 {
    assert_eq!(address, CON);
    TRACE.with_borrow_mut(|trace| trace.push(Read));
    STATUS.get()
}

fn write(address: usize, value: u32) {
    TRACE.with_borrow_mut(|trace| trace.push(Write(address, value)));
    if address == CON {
        // DONE is latched by hardware. Only the ACK command clears it.
        let done = if value & 0x4000 == 0 {
            STATUS.get() & 0x8000
        } else {
            0
        };
        STATUS.set((value & !0xc000) | done);
    }
}

fn check(expected: &[Access]) {
    TRACE.with_borrow_mut(|trace| {
        assert_eq!(trace, expected);
        trace.clear();
    });
}

#[test]
fn only_explicit_operations_access_registers() {
    {
        let idle = Spi1::simulated(read, write);
        let _ = format!("{idle:?}");
    }
    check(&[]);
    {
        STATUS.set(u32::MAX);
        let (mut tx, irq) = Spi1::simulated(read, write).start(Divider::Div5);
        check(&[Write(CON, 0x4021), Write(0x11d04, 4)]);
        assert_eq!(STATUS.get(), 0x21);
        tx.set_divider(Divider::Div1);
        tx.prepare(false);
        tx.send_byte(0xa5);
        check(&[
            Write(0x11d04, 0),
            Read,
            Write(CON, 0x4021),
            Write(0x11d08, 0xa5),
        ]);
        let _ = format!("{tx:?} {irq:?}");
    }
    check(&[]);
}

#[test]
fn stale_completion_cannot_notify_the_next_transfer() {
    let (mut tx, mut irq) = Spi1::simulated(read, write).start(Divider::Div1);
    check(&[Write(CON, 0x4021), Write(0x11d04, 0)]);
    STATUS.set(0xa5a5_8021);
    tx.prepare(true);
    // SAFETY: The simulated device only records ADR and CNT. It never
    // dereferences the modeled SRAM address or starts a hardware transfer.
    unsafe { tx.start_dma(0x01c0_1000, NonZeroU32::new(3840).expect("nonzero strip")) };
    check(&[
        Read,
        Write(CON, 0xa5a5_e021),
        Write(0x11d0c, 0x01c0_1000),
        Write(0x11d10, 3840),
    ]);
    assert!(!irq.mask_if_done());
    check(&[Read]);

    // Model a fresh completion with ACK reading back as one. Masking
    // must never echo ACK, even after an early or duplicate interrupt.
    STATUS.set(0xa5a5_e021);
    assert!(irq.mask_if_done());
    assert!(!irq.mask_if_done());
    assert!(tx.is_done());
    check(&[Read, Write(CON, 0xa5a5_8021), Read, Read]);
    tx.acknowledge();
    assert!(!tx.is_done());
    check(&[Read, Write(CON, 0xa5a5_c021), Read]);
}

#[test]
fn masking_and_disabling_never_acknowledge() {
    let (mut tx, _) = Spi1::simulated(read, write).start(Divider::Div5);
    check(&[Write(CON, 0x4021), Write(0x11d04, 4)]);
    STATUS.set(0xa5a5_e021);
    tx.mask_interrupt();
    check(&[Read, Write(CON, 0xa5a5_8021)]);
    STATUS.set(0xa5a5_e021);
    tx.disable();
    check(&[Read, Write(CON, 0xa5a5_8020)]);
    STATUS.set(0xa5a5_a021);
    tx.acknowledge();
    check(&[Read, Write(CON, 0xa5a5_c021)]);
}

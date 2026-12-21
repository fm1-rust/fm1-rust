extern crate alloc;
extern crate std;

use super::{Divider, Spi1};
use alloc::{format, vec::Vec};
use core::{
    cell::{Cell, RefCell},
    num::{NonZeroU8, NonZeroU32},
};

const CON: usize = 0x11d00;

#[derive(Debug, PartialEq)]
enum Access {
    Read,
    ReadByte,
    Write(usize, u32),
}
use Access::{Read, ReadByte, Write};

std::thread_local! {
    static STATUS: Cell<u32> = const { Cell::new(0) };
    static TRACE: RefCell<Vec<Access>> = const { RefCell::new(Vec::new()) };
}

fn read(address: usize) -> u32 {
    if address == 0x11d08 {
        TRACE.with_borrow_mut(|trace| trace.push(ReadByte));
        return 0x9876_54ab;
    }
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
fn full_duplex_exchanges_one_byte_and_restores_the_shared_line() {
    let (mut tx, _) = Spi1::simulated(read, write).start(Divider::Div5);
    check(&[Write(CON, 0x4021), Write(0x11d04, 4)]);
    tx.set_full_duplex(true);
    tx.set_clock_divisor(NonZeroU8::new(150).expect("identification divisor"));
    tx.prepare(false);
    tx.send_byte(0xff);
    check(&[
        Read,
        Write(CON, 0x29),
        Write(0x11d04, 149),
        Read,
        Write(CON, 0x4029),
        Write(0x11d08, 0xff),
    ]);
    STATUS.set(0x8029);
    assert!(tx.is_done());
    tx.acknowledge();
    assert_eq!(tx.received_byte(), 0xab);
    check(&[Read, Read, Write(CON, 0xc029), ReadByte]);
    tx.set_full_duplex(false);
    tx.set_clock_divisor(NonZeroU8::MIN);
    tx.set_clock_divisor(NonZeroU8::MAX);
    check(&[
        Read,
        Write(CON, 0x21),
        Write(0x11d04, 0),
        Write(0x11d04, 254),
    ]);
}

#[test]
fn receive_dma_preserves_direction_until_the_owner_acknowledges_done() {
    let (mut tx, mut irq) = Spi1::simulated(read, write).start(Divider::Div1);
    check(&[Write(CON, 0x4021), Write(0x11d04, 0)]);
    // Model an idle full-duplex bus with a stale byte completion.
    STATUS.set(0xa5a5_8029);
    tx.prepare(true);
    // SAFETY: The model records writes without touching memory or running
    // an ISR. The aligned address represents an exclusive 512-byte strip.
    unsafe { tx.start_receive_dma(0x01c0_1000, NonZeroU32::new(512).expect("one sector")) };
    check(&[
        Read,
        Write(CON, 0xa5a5_e029),
        Read,
        Write(CON, 0xa5a5_3029),
        Write(0x11d0c, 0x01c0_1000),
        Write(0x11d10, 512),
    ]);
    assert!(!irq.mask_if_done());
    tx.mask_interrupt();
    check(&[Read, Read, Write(CON, 0xa5a5_1029)]);

    // DONE arrives while masked. ACK may read back high, but neither
    // unmasking nor the interrupt handler may acknowledge it.
    STATUS.set(0xa5a5_d029);
    tx.unmask_interrupt();
    assert!(irq.mask_if_done());
    assert!(tx.is_done());
    tx.acknowledge();
    check(&[
        Read,
        Write(CON, 0xa5a5_b029),
        Read,
        Write(CON, 0xa5a5_9029),
        Read,
        Read,
        Write(CON, 0xa5a5_c029),
    ]);
    assert_eq!(STATUS.get(), 0xa5a5_0029);
}

#[test]
fn mode_changes_and_shutdown_clear_retained_receive_direction() {
    let (mut tx, _) = Spi1::simulated(read, write).start(Divider::Div5);
    check(&[Write(CON, 0x4021), Write(0x11d04, 4)]);
    STATUS.set(0xf029);
    tx.set_full_duplex(false);
    check(&[Read, Write(CON, 0xa021)]);
    STATUS.set(0xf029);
    tx.prepare(false);
    check(&[Read, Write(CON, 0xc029)]);
    STATUS.set(0xf029);
    tx.disable();
    check(&[Read, Write(CON, 0x8028)]);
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

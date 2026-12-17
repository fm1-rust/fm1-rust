use super::{Baseband, Rng, baseband, claim, rng, take};
use core::{mem, ptr};

#[test]
fn claim_is_permanent_without_accessing_registers() {
    assert!(take().is_none());
    assert!(claim().is_some());
    assert!(claim().is_none());
}

#[test]
fn rng_layout() {
    assert_eq!(Rng::ptr().addr(), 0x13b00);
    assert_eq!(size_of::<rng::RegisterBlock>(), 8);
    // SAFETY: This local block consists of two volatile u32 cells.
    let rng: rng::RegisterBlock = unsafe { mem::zeroed() };
    let base = ptr::addr_of!(rng).addr();
    assert_eq!(rng.word0().as_ptr().addr(), base);
    assert_eq!(rng.word1().as_ptr().addr(), base + 4);
}

fn local_baseband() -> baseband::RegisterBlock {
    // SAFETY: All fields are volatile u32 cells or reserved byte arrays.
    unsafe { mem::zeroed() }
}

#[test]
fn baseband_layout() {
    assert_eq!(Baseband::ptr().addr(), 0x28000);
    assert_eq!(size_of::<baseband::RegisterBlock>(), 0x54);
    let bb = local_baseband();
    let base = ptr::addr_of!(bb).addr();
    for (register, offset) in [
        (bb.con().as_ptr(), 0x00),
        (bb.t08().as_ptr(), 0x08),
        (bb.t0c().as_ptr(), 0x0c),
        (bb.t10().as_ptr(), 0x10),
        (bb.t14().as_ptr(), 0x14),
        (bb.t18().as_ptr(), 0x18),
        (bb.colcmd().as_ptr(), 0x1c),
        (bb.coldata().as_ptr(), 0x20),
        (bb.colres().as_ptr(), 0x24),
        (bb.ien().as_ptr(), 0x28),
        (bb.iack().as_ptr(), 0x2c),
        (bb.ipnd().as_ptr(), 0x30),
        (bb.t34().as_ptr(), 0x34),
        (bb.stat().as_ptr(), 0x38),
        (bb.g2en().as_ptr(), 0x4c),
        (bb.g2pnd().as_ptr(), 0x50),
    ] {
        assert_eq!(register.addr(), base.wrapping_add(offset));
    }
}

#[test]
fn column_and_status_fields_in_ram() {
    let bb = local_baseband();
    // SAFETY: The local register block resides in RAM. These writes
    // exercise the field widths and offsets without issuing a command.
    let cmd = unsafe {
        bb.colcmd()
            .write_with_zero(|w| w.link().bits(1).op().bits(5))
    };
    assert_eq!(cmd, 0x15);

    // SAFETY: Both pointers refer to live, aligned cells in this block.
    // Seed the inputs that would normally come from the radio.
    unsafe { bb.colres().as_ptr().write(0xdead_beef) };
    assert_eq!(bb.colres().read().data().bits(), 0xbeef);

    // SAFETY: The status register is backed by a local u32 cell as above.
    unsafe { bb.stat().as_ptr().write(0x82) };
    let status = bb.stat().read();
    assert!(status.busy().bit_is_set());
    assert!(status.flag().bit_is_set());
}

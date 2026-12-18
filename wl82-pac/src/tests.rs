use super::{Baseband, Clock, Iomap, Rng, baseband, claim, clock, iomap, rng, take};
use core::{mem, ptr};

#[test]
fn claim_is_permanent_without_accessing_registers() {
    assert!(take().is_none());
    {
        extern crate std;
        let peripherals = claim().expect("first claim");
        let display = peripherals.spi1;
        let alarm = peripherals.timer2;
        // Debug output must not inspect the hardware behind either handle.
        assert_eq!(std::format!("{display:?}"), "Spi1");
        assert_eq!(std::format!("{alarm:?}"), "Timer2");
    }
    assert!(claim().is_none());
}

#[test]
fn interrupt_sources_match_the_wl82_vector_table() {
    for (source, interrupt) in [
        (11, Interrupt::ALNK),
        (15, Interrupt::SPI0),
        (16, Interrupt::SPI1),
        (19, Interrupt::UART0),
        (20, Interrupt::UART1),
        (21, Interrupt::UART2),
        (25, Interrupt::SPI3),
        (29, Interrupt::BLE_RX),
        (37, Interrupt::SPI2),
        (45, Interrupt::BLE_EVENT),
        (48, Interrupt::DMA_COPY),
    ] {
        assert_eq!(Interrupt::try_from(source).ok(), Some(interrupt));
    }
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

use super::{
    Interrupt, Pa, Pb, Pc, Pd, Pe, Pf, Pg, Ph, Timer0, Timer1, Timer2, Timer3, Timer4, Timer5, pa,
    timer0,
};

#[test]
fn timer_layout() {
    for (base, address, irq, source) in [
        (Timer0::ptr(), 0x10400, Interrupt::TIMER0, 4),
        (Timer1::ptr(), 0x10500, Interrupt::TIMER1, 5),
        (Timer2::ptr(), 0x10600, Interrupt::TIMER2, 6),
        (Timer3::ptr(), 0x10700, Interrupt::TIMER3, 7),
        (Timer4::ptr(), 0x10800, Interrupt::TIMER4, 62),
        (Timer5::ptr(), 0x10900, Interrupt::TIMER5, 63),
    ] {
        assert_eq!(base.addr(), address);
        assert_eq!(Interrupt::try_from(source).ok(), Some(irq));
    }
    assert_eq!(size_of::<timer0::RegisterBlock>(), 0x10);
    // SAFETY: All six timers use this block of four volatile u32 cells.
    let timer: timer0::RegisterBlock = unsafe { mem::zeroed() };
    let base = ptr::addr_of!(timer).addr();
    for (register, offset) in [
        (timer.con().as_ptr(), 0x00),
        (timer.cnt().as_ptr(), 0x04),
        (timer.prd().as_ptr(), 0x08),
        (timer.pwm().as_ptr(), 0x0c),
    ] {
        assert_eq!(register.addr(), base.wrapping_add(offset));
    }
}

#[test]
fn timer_pending_and_acknowledgement_are_distinct_bits() {
    // SAFETY: The local block consists of volatile u32 cells. Writing this
    // fixture seeds a status read without accessing any hardware register.
    let timer: timer0::RegisterBlock = unsafe { mem::zeroed() };
    // SAFETY: This writes only the local fixture, including a simulated
    // pending bit and a divider selector with all four bits set.
    unsafe { timer.con().write_with_zero(|w| w.bits(0x80f0)) };
    let value = timer.con().read();
    assert!(value.pending().bit_is_set());
    assert_eq!(value.prescale().bits(), 15);
    // SAFETY: Only the resulting write mask is tested on the local cells.
    let ack = unsafe { timer.con().write_with_zero(|w| w.clear_pending().set_bit()) };
    assert_eq!(ack, 0x4000);
}

#[test]
fn gpio_layout() {
    for (port, address) in [
        (Pa::ptr(), 0x50000),
        (Pb::ptr(), 0x50040),
        (Pc::ptr(), 0x50080),
        (Pd::ptr(), 0x500c0),
        (Pe::ptr(), 0x50100),
        (Pf::ptr(), 0x50140),
        (Pg::ptr(), 0x50180),
        (Ph::ptr(), 0x501c0),
    ] {
        assert_eq!(port.addr(), address);
    }
    assert_eq!(size_of::<pa::RegisterBlock>(), 0x24);
    // SAFETY: All eight ports use this block of nine volatile u32 cells.
    let port: pa::RegisterBlock = unsafe { mem::zeroed() };
    let base = ptr::addr_of!(port).addr();
    for (register, offset) in [
        (port.out().as_ptr(), 0x00),
        (port.in_().as_ptr(), 0x04),
        (port.dir().as_ptr(), 0x08),
        (port.die().as_ptr(), 0x0c),
        (port.pu().as_ptr(), 0x10),
        (port.pd().as_ptr(), 0x14),
        (port.hd0().as_ptr(), 0x18),
        (port.hd().as_ptr(), 0x1c),
        (port.dieh().as_ptr(), 0x20),
    ] {
        assert_eq!(register.addr(), base.wrapping_add(offset));
    }
}

use super::{
    Alnk0, Dcp, Dma, Spi0, Spi1, Spi2, Spi3, Uart0, Uart1, Uart2, alnk0, dcp, dma, spi0, uart0,
};

// Specifying the pointee type checks each generated access width at compile time.
// Compare addresses within a local register block without touching hardware.
#[track_caller]
fn check_at<T>(base: usize, offset: usize, register: *mut T) {
    assert_eq!(register.addr(), base.wrapping_add(offset));
}

#[test]
fn clock_and_input_routing() {
    assert_eq!(Clock::ptr().addr(), 0x10000);
    assert_eq!(Iomap::ptr().addr(), 0x5101c);
    assert_eq!(size_of::<clock::RegisterBlock>(), 0x1c);
    assert_eq!(size_of::<iomap::RegisterBlock>(), 0x24);
    // SAFETY: Both fixtures contain only integer cells and reserved bytes.
    let (clk, map): (clock::RegisterBlock, iomap::RegisterBlock) = unsafe { mem::zeroed() };
    let base = ptr::addr_of!(clk).addr();
    check_at::<u32>(base, 0x00, clk.pwr_con().as_ptr());
    check_at::<u32>(base, 0x08, clk.sys_div().as_ptr());
    check_at::<u32>(base, 0x0c, clk.clk_con0().as_ptr());
    check_at::<u32>(base, 0x10, clk.clk_con1().as_ptr());
    check_at::<u32>(base, 0x14, clk.clk_con2().as_ptr());
    check_at::<u32>(base, 0x18, clk.clk_con3().as_ptr());
    let base = ptr::addr_of!(map).addr();
    check_at::<u32>(base, 0x00, map.con0().as_ptr());
    check_at::<u32>(base, 0x04, map.con1().as_ptr());
    check_at::<u32>(base, 0x08, map.con2().as_ptr());
    check_at::<u32>(base, 0x0c, map.con3().as_ptr());
    check_at::<u32>(base, 0x10, map.con4().as_ptr());
    check_at::<u32>(base, 0x14, map.con5().as_ptr());
    check_at::<u32>(base, 0x18, map.con6().as_ptr());
    check_at::<u32>(base, 0x1c, map.con7().as_ptr());
    check_at::<u32>(base, 0x20, map.con8().as_ptr());

    // SAFETY: Exercise the full field masks in RAM. The SDK clears the
    // full UART1 nibble on remap, but only bits 6:4 select RX.
    unsafe {
        assert_eq!(
            clk.clk_con1().write_with_zero(|w| w.uart_clk().bits(3)),
            0xc00
        );
        assert_eq!(map.con2().write_with_zero(|w| w.input1().bits(63)), 0x3f00);
        assert_eq!(map.con3().write_with_zero(|w| w.uart1_rx().bits(7)), 0x70);
        assert_eq!(
            clk.clk_con1().write_with_zero(|w| w.uart_clk().bits(1)),
            0x400
        );
        assert_eq!(map.con2().write_with_zero(|w| w.input1().bits(49)), 0x3100);
        assert_eq!(map.con3().write_with_zero(|w| w.uart1_rx().bits(5)), 0x50);
    }
}

#[test]
fn spi_layout() {
    assert_eq!(Spi0::ptr().addr(), 0x11c00);
    assert_eq!(Spi1::ptr().addr(), 0x11d00);
    assert_eq!(Spi2::ptr().addr(), 0x11e00);
    assert_eq!(Spi3::ptr().addr(), 0x11f00);
    assert_eq!(size_of::<spi0::RegisterBlock>(), 0x14);
    // SAFETY: All four instances use this block of volatile u32 cells.
    let spi: spi0::RegisterBlock = unsafe { mem::zeroed() };
    let base = ptr::addr_of!(spi).addr();
    check_at::<u32>(base, 0x00, spi.con().as_ptr());
    check_at::<u32>(base, 0x04, spi.baud().as_ptr());
    check_at::<u32>(base, 0x08, spi.buf().as_ptr());
    check_at::<u32>(base, 0x0c, spi.adr().as_ptr());
    check_at::<u32>(base, 0x10, spi.cnt().as_ptr());
}

#[test]
fn uart_layout() {
    assert_eq!(Uart0::ptr().addr(), 0x12000);
    assert_eq!(Uart1::ptr().addr(), 0x12100);
    assert_eq!(Uart2::ptr().addr(), 0x12200);
    assert_eq!(size_of::<uart0::RegisterBlock>(), 0x2c);
    // SAFETY: All fields are volatile integer cells or reserved byte arrays.
    let uart: uart0::RegisterBlock = unsafe { mem::zeroed() };
    let base = ptr::addr_of!(uart).addr();
    check_at::<u16>(base, 0x00, uart.con0().as_ptr());
    check_at::<u16>(base, 0x04, uart.con1().as_ptr());
    check_at::<u16>(base, 0x08, uart.baud().as_ptr());
    check_at::<u8>(base, 0x0c, uart.buf().as_ptr());
    check_at::<u32>(base, 0x10, uart.otcnt().as_ptr());
    check_at::<u32>(base, 0x14, uart.txadr().as_ptr());
    check_at::<u16>(base, 0x18, uart.txcnt().as_ptr());
    check_at::<u32>(base, 0x1c, uart.rxsadr().as_ptr());
    check_at::<u32>(base, 0x20, uart.rxeadr().as_ptr());
    check_at::<u32>(base, 0x24, uart.rxcnt().as_ptr());
    check_at::<u16>(base, 0x28, uart.hrxcnt().as_ptr());
}

#[test]
fn uart_control_commands_and_status_use_distinct_bits() {
    // SAFETY: This local block contains only integer cells and padding.
    let uart: uart0::RegisterBlock = unsafe { mem::zeroed() };
    let con = uart.con0();
    // SAFETY: The local fixture allows us to inject pending flags and
    // inspect each command independently without touching a live UART.
    unsafe {
        assert_eq!(con.write_with_zero(|w| w.enable().set_bit()), 1);
        assert_eq!(con.write_with_zero(|w| w.tx_ie().set_bit()), 4);
        assert_eq!(con.write_with_zero(|w| w.rx_ie().set_bit()), 8);
        assert_eq!(con.write_with_zero(|w| w.timeout_ie().set_bit()), 0x20);
        assert_eq!(con.write_with_zero(|w| w.rx_dma().set_bit()), 0x40);
        assert_eq!(con.write_with_zero(|w| w.rdc().set_bit()), 0x80);
        assert_eq!(con.write_with_zero(|w| w.clear_timeout().set_bit()), 0x400);
        assert_eq!(con.write_with_zero(|w| w.clear_rx().set_bit()), 0x1000);
        assert_eq!(con.write_with_zero(|w| w.clear_tx().set_bit()), 0x2000);
        for mask in [0, 0x800, 0x4000, 0x8000, 0x3400] {
            con.write_with_zero(|w| w.bits(mask));
            let value = con.read();
            assert_eq!(value.timeout_pending().bit_is_set(), mask == 0x800);
            assert_eq!(value.rx_pending().bit_is_set(), mask == 0x4000);
            assert_eq!(value.tx_pending().bit_is_set(), mask == 0x8000);
        }
    }
}

#[test]
fn alnk0_layout() {
    assert_eq!(Alnk0::ptr().addr(), 0x12e00);
    assert_eq!(size_of::<alnk0::RegisterBlock>(), 0x24);
    // SAFETY: All fields are volatile integer cells or reserved byte arrays.
    let audio: alnk0::RegisterBlock = unsafe { mem::zeroed() };
    let base = ptr::addr_of!(audio).addr();
    check_at::<u16>(base, 0x00, audio.con0().as_ptr());
    check_at::<u16>(base, 0x04, audio.con1().as_ptr());
    check_at::<u8>(base, 0x08, audio.con2().as_ptr());
    check_at::<u8>(base, 0x0c, audio.con3().as_ptr());
    assert_eq!(audio.adr_iter().count(), 4);
    for (channel, offset) in [0x10, 0x14, 0x18, 0x1c].into_iter().enumerate() {
        check_at::<u32>(base, offset, audio.adr(channel).as_ptr());
    }
    check_at::<u16>(base, 0x20, audio.len().as_ptr());
}

#[test]
fn dma_layout() {
    assert_eq!(Dma::ptr().addr(), 0x13f00);
    assert_eq!(size_of::<dma::RegisterBlock>(), 0x34);
    // SAFETY: All fields are volatile u32 cells or reserved byte arrays.
    let dma: dma::RegisterBlock = unsafe { mem::zeroed() };
    let base = ptr::addr_of!(dma).addr();
    assert_eq!(dma.pri_iter().count(), 5);
    for (index, offset) in [0x00, 0x04, 0x08, 0x0c, 0x10].into_iter().enumerate() {
        check_at::<u32>(base, offset, dma.pri(index).as_ptr());
    }
    check_at::<u32>(base, 0x20, dma.msg().as_ptr());
    check_at::<u32>(base, 0x24, dma.msg_ch().as_ptr());
    check_at::<u32>(base, 0x28, dma.rdh().as_ptr());
    check_at::<u32>(base, 0x2c, dma.wrl().as_ptr());
    check_at::<u32>(base, 0x30, dma.wrh().as_ptr());
}

#[test]
fn dcp_layout() {
    assert_eq!(Dcp::ptr().addr(), 0x41300);
    assert_eq!(size_of::<dcp::RegisterBlock>(), 0x08);
    // SAFETY: This local block consists of two volatile u32 cells.
    let dcp: dcp::RegisterBlock = unsafe { mem::zeroed() };
    let base = ptr::addr_of!(dcp).addr();
    check_at::<u32>(base, 0, dcp.con().as_ptr());
    check_at::<u32>(base, 4, dcp.adr().as_ptr());
}

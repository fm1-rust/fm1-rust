use super::{Baseband, Clock, Iomap, Rng, baseband, claim, clock, iomap, rng, take};

#[test]
fn claim_is_permanent_without_accessing_registers() {
    assert_eq!(size_of::<super::Peripherals>(), 0);
    assert_eq!(size_of::<timer0::RegisterBlock>(), size_of::<*mut u8>());
    assert!(take().is_none());
    {
        extern crate std;
        let peripherals = claim().expect("first claim");
        let display = peripherals.spi1;
        let alarm = peripherals.timer2;
        // Check the actual descriptors supplied by the claim path. Computing
        // addresses must work even though these registers are unmapped here.
        check_at::<u32>(0x11d00, 0x0c, display.adr().as_ptr());
        check_at::<u32>(0x10600, 0x08, alarm.prd().as_ptr());
        check_at::<u32>(0x10800, 0x04, peripherals.timer4.cnt().as_ptr());
        check_at::<u32>(0x10900, 0x04, peripherals.timer5.cnt().as_ptr());
        check_at::<u32>(0x41200, 0x08, peripherals.aes.key().as_ptr());
        // Debug output must not inspect the hardware behind the handles.
        assert_eq!(std::format!("{:?}", peripherals.aes), "Aes");
        assert_eq!(std::format!("{display:?}"), "Spi1");
        assert_eq!(std::format!("{alarm:?}"), "Timer2");
    }
    assert!(claim().is_none());

    // Simulate a second boot after dropping all handles. Only this unit
    // test uses the process-wide claim. The concurrent test runs in its
    // own binary. Production code never clears the flag.
    super::DEVICE_PERIPHERALS.store(false, core::sync::atomic::Ordering::Relaxed);
    // SAFETY: No handles from the first boot remain and we touch no registers.
    let _ = unsafe { super::Peripherals::steal() };
    // Host take() always returns None. Exercise the target's claim path.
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
fn aes_layout() {
    assert_eq!(super::Aes::ptr().addr(), 0x41200);
    let mut words = [0u32; 11];
    let base = words.as_ptr().addr();
    // SAFETY: The aligned array covers every AES register through DECRES3.
    let aes = unsafe { super::aes::RegisterBlock::from_ptr(words.as_mut_ptr().cast()) };
    for (register, offset) in [
        (aes.con().as_ptr(), 0x00),
        (aes.datin().as_ptr(), 0x04),
        (aes.key().as_ptr(), 0x08),
        (aes.encres0().as_ptr(), 0x0c),
        (aes.encres1().as_ptr(), 0x10),
        (aes.encres2().as_ptr(), 0x14),
        (aes.encres3().as_ptr(), 0x18),
        (aes.decres0().as_ptr(), 0x1c),
        (aes.decres1().as_ptr(), 0x20),
        (aes.decres2().as_ptr(), 0x24),
        (aes.decres3().as_ptr(), 0x28),
    ] {
        check_at::<u32>(base, offset, register);
    }
}

#[test]
fn rng_layout() {
    assert_eq!(Rng::ptr().addr(), 0x13b00);
    let mut words = [0u32; 2];
    let base = words.as_ptr().addr();
    // SAFETY: Both RNG words are backed by aligned storage for this test.
    let rng = unsafe { rng::RegisterBlock::from_ptr(words.as_mut_ptr().cast()) };
    check_at::<u32>(base, 0, rng.word0().as_ptr());
    check_at::<u32>(base, 4, rng.word1().as_ptr());
}

#[test]
fn baseband_layout() {
    assert_eq!(Baseband::ptr().addr(), 0x28000);
    let mut words = [0u32; 0x54 / 4];
    let base = words.as_ptr().addr();
    // SAFETY: The aligned array covers the entire block through G2PND.
    let bb = unsafe { baseband::RegisterBlock::from_ptr(words.as_mut_ptr().cast()) };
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
        check_at::<u32>(base, offset, register);
    }
}

#[test]
fn column_and_status_fields_in_ram() {
    let mut words = [0u32; 0x54 / 4];
    // Seed COLRES and STAT at their independent hardware offsets.
    words[0x24 / 4] = 0xdead_beef;
    words[0x38 / 4] = 0x82;
    // SAFETY: Only this descriptor accesses the aligned array until its
    // last use, and the array covers every baseband register.
    let bb = unsafe { baseband::RegisterBlock::from_ptr(words.as_mut_ptr().cast()) };
    // SAFETY: The local register block resides in RAM. These writes
    // exercise the field widths and offsets without issuing a command.
    let cmd = unsafe {
        bb.colcmd()
            .write_with_zero(|w| w.link().bits(1).op().bits(5))
    };
    assert_eq!(cmd, 0x15);

    assert_eq!(bb.colres().read().data().bits(), 0xbeef);
    let status = bb.stat().read();
    assert!(status.busy().bit_is_set());
    assert!(status.flag().bit_is_set());
    assert_eq!(words[0x1c / 4], cmd);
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
    let mut words = [0u32; 4];
    let base = words.as_ptr().addr();
    // SAFETY: The four aligned words back every register of the timer.
    let timer = unsafe { timer0::RegisterBlock::from_ptr(words.as_mut_ptr().cast()) };
    for (register, offset) in [
        (timer.con().as_ptr(), 0x00),
        (timer.cnt().as_ptr(), 0x04),
        (timer.prd().as_ptr(), 0x08),
        (timer.pwm().as_ptr(), 0x0c),
    ] {
        check_at::<u32>(base, offset, register);
    }
}

#[test]
fn timer_pending_and_acknowledgement_are_distinct_bits() {
    // Seed the pending bit and all four bits of the divider selector.
    let mut words = [0x80f0_u32, 0, 0, 0];
    // SAFETY: The descriptor has exclusive use of the four live, aligned
    // timer words until the acknowledgement has been written.
    let timer = unsafe { timer0::RegisterBlock::from_ptr(words.as_mut_ptr().cast()) };
    let value = timer.con().read();
    assert!(value.pending().bit_is_set());
    assert_eq!(value.prescale().bits(), 15);
    // SAFETY: Only the resulting write mask is tested on the local cells.
    let ack = unsafe { timer.con().write_with_zero(|w| w.clear_pending().set_bit()) };
    assert_eq!(ack, 0x4000);
    assert_eq!(words, [0x4000, 0, 0, 0]);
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
    let mut words = [0u32; 9];
    let base = words.as_ptr().addr();
    // SAFETY: Each GPIO bank occupies nine aligned words through DIEH.
    let port = unsafe { pa::RegisterBlock::from_ptr(words.as_mut_ptr().cast()) };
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
        check_at::<u32>(base, offset, register);
    }
}

use super::{
    Alnk0, Dcp, Dma, Spi0, Spi1, Spi2, Spi3, Uart0, Uart1, Uart2, alnk0, dcp, dma, spi0, uart0,
};

// Specifying the pointee type checks each generated access width at compile time.
// Compare addresses without reading or writing any registers.
#[track_caller]
fn check_at<T>(base: usize, offset: usize, register: *mut T) {
    assert_eq!(register.addr(), base.wrapping_add(offset));
}

#[test]
fn clock_and_input_routing() {
    assert_eq!(Clock::ptr().addr(), 0x10000);
    assert_eq!(Iomap::ptr().addr(), 0x5101c);
    let mut clock_words = [0u32; 0x1c / 4];
    let base = clock_words.as_ptr().addr();
    // SAFETY: The aligned storage spans CLK_CON3, including the gap at 4.
    let clk = unsafe { clock::RegisterBlock::from_ptr(clock_words.as_mut_ptr().cast()) };
    check_at::<u32>(base, 0x00, clk.pwr_con().as_ptr());
    check_at::<u32>(base, 0x08, clk.sys_div().as_ptr());
    check_at::<u32>(base, 0x0c, clk.clk_con0().as_ptr());
    check_at::<u32>(base, 0x10, clk.clk_con1().as_ptr());
    check_at::<u32>(base, 0x14, clk.clk_con2().as_ptr());
    check_at::<u32>(base, 0x18, clk.clk_con3().as_ptr());
    let mut map_words = [0u32; 9];
    let base = map_words.as_ptr().addr();
    // SAFETY: The nine live IOMAP words are separate from the clock array.
    let map = unsafe { iomap::RegisterBlock::from_ptr(map_words.as_mut_ptr().cast()) };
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
    assert_eq!(clock_words[0x10 / 4], 0x400);
    assert_eq!(map_words[2], 0x3100);
    assert_eq!(map_words[3], 0x50);
}

#[test]
fn spi_layout() {
    assert_eq!(Spi0::ptr().addr(), 0x11c00);
    assert_eq!(Spi1::ptr().addr(), 0x11d00);
    assert_eq!(Spi2::ptr().addr(), 0x11e00);
    assert_eq!(Spi3::ptr().addr(), 0x11f00);
    let mut words = [0u32; 5];
    let base = words.as_ptr().addr();
    // SAFETY: The five aligned SPI register slots fit in this array.
    let spi = unsafe { spi0::RegisterBlock::from_ptr(words.as_mut_ptr().cast()) };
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
    let mut words = [0u32; 0x2c / 4];
    let base = words.as_ptr().addr();
    // SAFETY: All UART registers fit in the eleven aligned slots through HRXCNT.
    let uart = unsafe { uart0::RegisterBlock::from_ptr(words.as_mut_ptr().cast()) };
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
    let mut words = [0u32; 0x2c / 4];
    // SAFETY: This descriptor alone accesses the aligned UART storage
    // until the final control register read.
    let uart = unsafe { uart0::RegisterBlock::from_ptr(words.as_mut_ptr().cast()) };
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
fn uart_modify_updates_ram_and_returns_the_expected_value() {
    let mut words = [0u32; 0x2c / 4];
    // SAFETY: Only this descriptor uses the aligned array while it is live.
    let uart = unsafe { uart0::RegisterBlock::from_ptr(words.as_mut_ptr().cast()) };
    let control = uart.con0();
    // SAFETY: The read and write touch private RAM with no device side effects.
    let written = unsafe { control.modify(|_, w| w.tx_ie().set_bit()) };
    assert_eq!(written, 4);
    // SAFETY: The same RAM backs the register through the final read.
    let previous = unsafe {
        control.from_modify(|r, w| {
            w.tx_ie().clear_bit();
            r.bits()
        })
    };
    assert_eq!(previous, written);
    assert_eq!(control.read().bits(), 0);
}

#[test]
fn narrow_uart_writes_preserve_slot_padding() {
    let mut words = [u32::MAX; 0x2c / 4];
    // SAFETY: The eleven aligned words back the UART for both stores.
    // Writing the baud divider and buffer here only changes local RAM.
    unsafe {
        let uart = uart0::RegisterBlock::from_ptr(words.as_mut_ptr().cast());
        uart.baud().write_with_zero(|w| w.bits(0x1234));
        uart.buf().write_with_zero(|w| w.bits(0x56));
    }
    let [first, second] = 0x1234_u16.to_ne_bytes();
    assert_eq!(words[2].to_ne_bytes(), [first, second, 0xff, 0xff]);
    assert_eq!(words[3].to_ne_bytes(), [0x56, 0xff, 0xff, 0xff]);
}

#[test]
fn alnk0_layout() {
    assert_eq!(Alnk0::ptr().addr(), 0x12e00);
    let mut words = [0u32; 9];
    let base = words.as_ptr().addr();
    // SAFETY: Nine aligned slots cover the complete mixed-width block.
    let audio = unsafe { alnk0::RegisterBlock::from_ptr(words.as_mut_ptr().cast()) };
    check_at::<u16>(base, 0x00, audio.con0().as_ptr());
    check_at::<u16>(base, 0x04, audio.con1().as_ptr());
    check_at::<u8>(base, 0x08, audio.con2().as_ptr());
    check_at::<u8>(base, 0x0c, audio.con3().as_ptr());
    let mut addresses = audio.adr_iter();
    for (channel, offset) in [0x10, 0x14, 0x18, 0x1c].into_iter().enumerate() {
        check_at::<u32>(base, offset, audio.adr(channel).as_ptr());
        check_at::<u32>(base, offset, addresses.next().expect("channel").as_ptr());
    }
    assert!(addresses.next().is_none());
    check_at::<u16>(base, 0x20, audio.len().as_ptr());
}

#[test]
fn dma_layout() {
    assert_eq!(Dma::ptr().addr(), 0x13f00);
    let mut words = [0u32; 0x34 / 4];
    let base = words.as_ptr().addr();
    // SAFETY: The aligned array includes the gap between PRI and MSG.
    let dma = unsafe { dma::RegisterBlock::from_ptr(words.as_mut_ptr().cast()) };
    let mut priorities = dma.pri_iter();
    for (index, offset) in [0x00, 0x04, 0x08, 0x0c, 0x10].into_iter().enumerate() {
        check_at::<u32>(base, offset, dma.pri(index).as_ptr());
        check_at::<u32>(base, offset, priorities.next().expect("priority").as_ptr());
    }
    assert!(priorities.next().is_none());
    check_at::<u32>(base, 0x20, dma.msg().as_ptr());
    check_at::<u32>(base, 0x24, dma.msg_ch().as_ptr());
    check_at::<u32>(base, 0x28, dma.rdh().as_ptr());
    check_at::<u32>(base, 0x2c, dma.wrl().as_ptr());
    check_at::<u32>(base, 0x30, dma.wrh().as_ptr());
}

#[test]
fn dcp_layout() {
    assert_eq!(Dcp::ptr().addr(), 0x41300);
    let mut words = [0u32; 2];
    let base = words.as_ptr().addr();
    // SAFETY: Both DCP words are backed by aligned storage for this test.
    let dcp = unsafe { dcp::RegisterBlock::from_ptr(words.as_mut_ptr().cast()) };
    check_at::<u32>(base, 0, dcp.con().as_ptr());
    check_at::<u32>(base, 4, dcp.adr().as_ptr());
}

#[test]
fn fft_layout_and_access_widths() {
    assert_eq!(super::Fft::ptr().addr(), 0x01ee_0400);
    let mut words = [0x80u32, 0];
    let base = words.as_ptr().addr();
    // SAFETY: Two aligned words back the complete mapped register pair.
    let engine = unsafe { super::fft::RegisterBlock::from_ptr(words.as_mut_ptr().cast()) };
    check_at::<u32>(base, 0, engine.con().as_ptr());
    check_at::<u32>(base, 4, engine.cadr().as_ptr());
    assert_eq!(engine.con().read().bits(), 0x80);

    // SAFETY: Both stores target test RAM. No hardware can act on them.
    unsafe {
        engine.cadr().write_with_zero(|w| w.bits(0x01c0_1000));
        engine.con().write_with_zero(|w| w.bits(0x141));
    }
    assert_eq!(words, [0x141, 0x01c0_1000]);
}

//! The controller model observes publication, address, and count in order.
//! It supplies DONE on the first poll or holds the selected transfer until
//! its timeout. This checks the driver. Bus ordering and clock timing
//! still require board measurements.

#![allow(dead_code, reason = "Kani stubs have no ordinary Rust callers.")]

use super::*;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

const DONE: u32 = 1 << 15;
const ACK: u32 = 1 << 14;
const IRQ_ENABLE: u32 = 1 << 13;

static WRITES: AtomicU32 = AtomicU32::new(0);
static PUBLISHED: AtomicU32 = AtomicU32::new(0);
static ADDRESSED: AtomicBool = AtomicBool::new(false);
static COUNT: AtomicU32 = AtomicU32::new(0);
static CONTROL: AtomicU32 = AtomicU32::new(0);
static BAUD: AtomicU32 = AtomicU32::new(0);
static TRANSFERS: AtomicU32 = AtomicU32::new(0);
static STALL: AtomicU32 = AtomicU32::new(0);
static TIME: AtomicU32 = AtomicU32::new(0);

// All existing callers publish from the base. The row proofs select the
// expected address independently of the production offset calculation.
static SECOND: AtomicBool = AtomicBool::new(false);

fn expected_base() -> *const u8 {
    let base = (&raw const DMA_BUFFER).cast::<u8>();
    if SECOND.load(Relaxed) {
        base.wrapping_add(CHUNK / 2)
    } else {
        base
    }
}

unsafe extern "C" fn publish(bytes: *const u8, len: u32) {
    assert_eq!(bytes, expected_base());
    assert!(len != 0 && len as usize <= CHUNK);
    assert_eq!(PUBLISHED.swap(len, Relaxed), 0);
}

fn read(address: usize) -> u32 {
    if address == 0x11d00 {
        CONTROL.load(Relaxed)
    } else {
        0
    }
}

fn write(address: usize, value: u32) {
    WRITES.fetch_add(1, Relaxed);
    match address {
        0x11d00 => {
            let previous = CONTROL.load(Relaxed);
            let latch = if value & ACK == 0 { previous & DONE } else { 0 };
            CONTROL.store((value & !(ACK | DONE)) | latch, Relaxed);
        }
        0x11d04 => BAUD.store(value, Relaxed),
        0x11d0c => {
            assert_ne!(PUBLISHED.load(Relaxed), 0);
            assert_eq!(value, bus_address(expected_base()));
            assert!(!ADDRESSED.swap(true, Relaxed));
        }
        0x11d10 => {
            assert!(ADDRESSED.swap(false, Relaxed));
            assert_eq!(value, PUBLISHED.swap(0, Relaxed));
            COUNT.store(value, Relaxed);
        }
        _ => {}
    }
}

// One sample covers the longest reset delay. Every completion poll is
// also at or past the timeout, so an observed DONE must take precedence.
fn clock() -> u32 {
    TIME.fetch_add(150 * 24_000, Relaxed)
}

fn display_port() -> DisplayPort {
    DisplayPort::new(crate::gpio::PortC::split().display)
}

#[kani::proof]
#[kani::stub(crate::registers::read, read)]
#[kani::stub(crate::registers::write, write)]
#[kani::stub(crate::time::cycles, clock)]
#[kani::stub(super::fm1_dma_publish, publish)]
fn spi1_dma_footprint() {
    let mut spi = display_port().start_spi();
    let initial = match kani::any::<u8>() {
        0 => Transfer::Idle,
        1 => Transfer::Pending(kani::any(), Region::Whole),
        _ => Transfer::Faulted,
    };
    spi.transfer = initial;
    let writes = WRITES.load(Relaxed);
    let len: usize = kani::any();
    let idle = initial == Transfer::Idle;
    assert_eq!(spi.staging().is_ok(), idle);

    #[cfg(feature = "async-display")]
    if !idle {
        let result = spi.render_half(0, 1, 1, &mut |_, _| unreachable!());
        assert_eq!(result, Err(Error::Timeout));
    }

    let result = spi.start_dma(len, kani::any());
    if idle && len != 0 && len <= CHUNK {
        assert_eq!(result, Ok(()));
        assert!(matches!(spi.transfer, Transfer::Pending(_, Region::Whole)));
        assert_eq!(COUNT.load(Relaxed) as usize, len);
    } else {
        assert_eq!(
            result,
            Err(if idle {
                Error::InvalidRegion
            } else {
                Error::Timeout
            })
        );
        assert!(spi.transfer == initial);
        assert_eq!(WRITES.load(Relaxed), writes);
        assert_eq!(COUNT.load(Relaxed), 0);
    }
    assert_eq!(PUBLISHED.load(Relaxed), 0);
    assert!(!ADDRESSED.load(Relaxed));
}

fn init_write(address: usize, value: u32) {
    write(address, value);
    if matches!(address, 0x11d08 | 0x11d10) {
        let index = TRANSFERS.fetch_add(1, Relaxed);
        assert_eq!(BAUD.load(Relaxed), SpiClock::Div5 as u32);
        assert_eq!(CONTROL.load(Relaxed) & (IRQ_ENABLE | 1), 1);
        // Each command is a write to BUF. Two commands are followed by a
        // single-byte DMA argument, submitted by writing CNT.
        let expected = [
            (0x11d08, 1),
            (0x11d08, 0x11),
            (0x11d08, 0x3a),
            (0x11d10, 1),
            (0x11d08, 0x36),
            (0x11d10, 1),
            (0x11d08, 0x21),
            (0x11d08, 0x13),
        ];
        assert_eq!((address, value), expected[index as usize]);
        if TRANSFERS.load(Relaxed) != STALL.load(Relaxed) {
            CONTROL.fetch_or(DONE, Relaxed);
        }
    }
}

// Only board pin setup and the clock gate use this helper.
fn init_modify(address: usize, _: u32, _: u32) {
    assert!(matches!(address, 0x51020 | 0x50080 | 0x50088));
}

// As with init_modify, leave the GPIO latch outside the SPI1 model.
// The HAL checks each masked update and test_board checks the CS/DC trace.
fn ignore_gpio(_update: impl FnOnce()) {}

#[kani::proof]
#[kani::unwind(2)]
#[kani::stub(crate::gpio::update_latch, ignore_gpio)]
#[kani::stub(crate::registers::read, read)]
#[kani::stub(crate::registers::write, write)]
#[kani::stub(crate::registers::modify, init_modify)]
#[kani::stub(crate::time::cycles, clock)]
#[kani::stub(super::fm1_dma_publish, publish)]
fn spi1_strip_reuse_requires_completion() {
    let mut spi = display_port().start_spi();
    // Model a retained DONE, followed by a new submission. The IRQ may
    // still be enabled if the caller forgot the async writer.
    CONTROL.fetch_or(DONE, Relaxed);
    assert_eq!(spi.start_dma(CHUNK, kani::any()), Ok(()));
    assert_eq!(CONTROL.load(Relaxed) & DONE, 0);
    assert!(spi.staging().is_err());

    // The clock stub advances beyond the deadline on the first poll.
    if kani::any() {
        CONTROL.fetch_or(DONE, Relaxed);
        assert_eq!(spi.wait_dma(), Ok(()));
        assert_eq!(CONTROL.load(Relaxed) & (DONE | IRQ_ENABLE), 0);
        assert!(spi.staging().is_ok());
    } else {
        assert_eq!(spi.wait_dma(), Err(Error::Timeout));
        assert_eq!(CONTROL.load(Relaxed) & (1 | IRQ_ENABLE), 0);
        let writes = WRITES.load(Relaxed);
        CONTROL.fetch_or(DONE, Relaxed);
        assert_eq!(spi.wait_dma(), Err(Error::Timeout));
        assert!(spi.staging().is_err());
        assert_eq!(spi.start_dma(1, false), Err(Error::Timeout));
        assert_eq!(WRITES.load(Relaxed), writes);
    }
}

#[kani::proof]
#[kani::unwind(2)]
#[kani::stub(crate::gpio::update_latch, ignore_gpio)]
#[kani::stub(crate::registers::read, read)]
#[kani::stub(crate::registers::write, init_write)]
#[kani::stub(crate::registers::modify, init_modify)]
#[kani::stub(crate::time::cycles, clock)]
fn spi1_reset_command() {
    let mut spi = display_port().start_spi();
    let stall = kani::any::<bool>();
    STALL.store(u32::from(stall), Relaxed);
    let result = spi.command(0x01);
    assert_eq!(TRANSFERS.load(Relaxed), 1);
    assert_eq!(CONTROL.load(Relaxed) & (IRQ_ENABLE | DONE), 0);
    assert_eq!(spi.transfer == Transfer::Faulted, stall);
    assert_eq!(result, if stall { Err(Error::Timeout) } else { Ok(()) });
}

// A row writer can be dropped or forgotten while the next half has
// already been rendered. Start at that suspension point. Only the
// transport survives. The IRQ merely masks the source and never retires
// a transfer. One row and a single completion poll fit in three unwinds.
#[cfg(feature = "async-display")]
#[kani::proof]
#[kani::unwind(3)]
#[kani::stub(crate::gpio::update_latch, ignore_gpio)]
#[kani::stub(crate::registers::read, read)]
#[kani::stub(crate::registers::write, write)]
#[kani::stub(crate::registers::modify, init_modify)]
#[kani::stub(crate::time::cycles, clock)]
#[kani::stub(super::fm1_dma_publish, publish)]
fn spi1_cancelled_rows_keep_dma_owned() {
    let mut lcd = Display {
        spi: display_port().start_spi(),
        visible: true,
    };
    let second: bool = kani::any();
    let forget: bool = kani::any();
    let complete: bool = kani::any();
    let (active, free) = if second {
        (rows::Half::Second, rows::Half::First)
    } else {
        (rows::Half::First, rows::Half::Second)
    };
    SECOND.store(second, Relaxed);
    CONTROL.fetch_or(DONE, Relaxed);
    let spi = &mut lcd.spi;
    assert_eq!(spi.start_half(active, CHUNK / 2), Ok(()));
    assert_eq!(CONTROL.load(Relaxed) & DONE, 0);
    let pending = spi.transfer;
    assert!(matches!(pending, Transfer::Pending(_, Region::Half(h)) if h == active));
    assert!(spi.staging().is_err());
    assert_eq!(spi.start_half(free, 2), Err(Error::Timeout));

    // Derive the expected interval independently from the submitted
    // address. Collapse the packed rows into one synthetic row so every
    // possible nonempty half length is checked without a symbolic loop.
    let width: u16 = kani::any();
    kani::assume(width > 0 && usize::from(width) <= CHUNK / 4);
    let expected =
        (&raw mut DMA_BUFFER)
            .cast::<u8>()
            .wrapping_add(if second { 0 } else { CHUNK / 2 });
    let mut called = false;
    let rendered = spi.render_half(0, width, 1, &mut |y, line| {
        assert!(!called);
        called = true;
        assert_eq!(y, 0);
        assert_eq!(line.as_mut_ptr().cast::<u8>(), expected);
        assert_eq!(line.len(), usize::from(width));
        assert!(size_of_val(line) <= CHUNK / 2);
        let index: usize = kani::any();
        kani::assume(index < line.len());
        line[index] = [0xaa, 0x55];
    });
    assert!(called);
    assert_eq!(rendered, Ok((free, usize::from(width) * 2)));
    kani::cover!(second && usize::from(width) == CHUNK / 4);

    // Discard the prepared half and exercise both writer cleanup paths.
    asynchronous::abandon_writer(&mut lcd, forget);
    let spi = &mut lcd.spi;
    assert!(spi.transfer == pending);
    assert!(spi.staging().is_err());
    assert_eq!(spi.start_dma(1, false), Err(Error::Timeout));
    kani::cover!(second && forget && complete);
    kani::cover!(!second && !forget && !complete);
    if complete {
        CONTROL.fetch_or(DONE, Relaxed);
        assert!(spi.staging().is_err());
        assert_eq!(spi.wait_dma(), Ok(()));
        assert_eq!(CONTROL.load(Relaxed) & (DONE | IRQ_ENABLE), 0);
        assert!(spi.staging().is_ok());
    } else {
        assert_eq!(spi.wait_dma(), Err(Error::Timeout));
        CONTROL.fetch_or(DONE, Relaxed);
        assert_eq!(spi.wait_dma(), Err(Error::Timeout));
        assert!(spi.staging().is_err());
        assert_eq!(spi.start_half(free, 2), Err(Error::Timeout));
        let result = spi.render_half(0, 1, 1, &mut |_, _| unreachable!());
        assert_eq!(result, Err(Error::Timeout));
    }
}

// Both half offsets are exercised with arbitrary lengths, including
// zero, odd lengths, and lengths that would cross the bank boundary.
#[cfg(feature = "async-display")]
#[kani::proof]
#[kani::unwind(3)]
#[kani::stub(crate::gpio::update_latch, ignore_gpio)]
#[kani::stub(crate::registers::read, read)]
#[kani::stub(crate::registers::write, write)]
#[kani::stub(crate::registers::modify, init_modify)]
#[kani::stub(crate::time::cycles, clock)]
#[kani::stub(super::fm1_dma_publish, publish)]
fn spi1_half_dma_footprint() {
    let mut spi = display_port().start_spi();
    let second: bool = kani::any();
    let bytes: usize = kani::any();
    SECOND.store(second, Relaxed);
    let half = if second {
        rows::Half::Second
    } else {
        rows::Half::First
    };
    let writes = WRITES.load(Relaxed);
    let result = spi.start_half(half, bytes);
    if bytes > 0 && bytes <= CHUNK / 2 && bytes & 1 == 0 {
        assert_eq!(result, Ok(()));
        assert_eq!(COUNT.load(Relaxed) as usize, bytes);
        assert!(matches!(spi.transfer, Transfer::Pending(_, Region::Half(h)) if h == half));
        assert!(spi.staging().is_err());
        kani::cover!(second && bytes == CHUNK / 2);
    } else {
        assert_eq!(result, Err(Error::InvalidRegion));
        assert!(spi.transfer == Transfer::Idle);
        assert_eq!(WRITES.load(Relaxed), writes);
        kani::cover!(bytes == CHUNK / 2 + 2);
    }
}

// Check each kind of transfer through the HAL above. For the eight-transfer
// startup sequence, model the HAL calls at their interface to avoid
// expanding all register access paths eight times. The BSP still owns
// the sequencing, strip, publication, deadline, and error handling.
fn prepare_polling(_: &mut spi::Tx, interrupt: bool) {
    assert!(!interrupt);
    CONTROL.fetch_and(!(DONE | IRQ_ENABLE), Relaxed);
}

fn send_byte(_: &mut spi::Tx, byte: u8) {
    init_write(0x11d08, u32::from(byte));
}

// Match the unsafe HAL signature. This model only records the bus
// address and count. It never reads from the supplied address.
unsafe fn launch(_: &mut spi::Tx, address: u32, bytes: NonZeroU32) {
    init_write(0x11d0c, address);
    init_write(0x11d10, bytes.get());
}

fn done(_: &spi::Tx) -> bool {
    CONTROL.load(Relaxed) & DONE != 0
}

fn acknowledge(_: &mut spi::Tx) {
    assert_ne!(CONTROL.fetch_and(!DONE, Relaxed) & DONE, 0);
}

fn disable(_: &mut spi::Tx) {
    assert_eq!(CONTROL.fetch_and(!1, Relaxed) & DONE, 0);
}

#[kani::proof]
#[kani::unwind(2)]
#[kani::stub(wl82_hal::spi::Tx::prepare, prepare_polling)]
#[kani::stub(wl82_hal::spi::Tx::send_byte, send_byte)]
#[kani::stub(wl82_hal::spi::Tx::start_dma, launch)]
#[kani::stub(wl82_hal::spi::Tx::is_done, done)]
#[kani::stub(wl82_hal::spi::Tx::acknowledge, acknowledge)]
#[kani::stub(wl82_hal::spi::Tx::disable, disable)]
#[kani::stub(crate::gpio::update_latch, ignore_gpio)]
#[kani::stub(crate::registers::read, read)]
#[kani::stub(crate::registers::write, init_write)]
#[kani::stub(crate::registers::modify, init_modify)]
#[kani::stub(crate::time::cycles, clock)]
#[kani::stub(super::fm1_dma_publish, publish)]
fn spi1_display_startup() {
    // Zero models success. A stall on any of the eight transfers must
    // stop the controller before a new command or divider change.
    let stall: u32 = kani::any();
    kani::assume(stall <= 8);
    STALL.store(stall, Relaxed);
    let result = display_port().init_with_clock(SpiClock::Div1);
    if stall == 0 {
        assert!(result.is_ok());
        assert_eq!(TRANSFERS.load(Relaxed), 8);
        assert_eq!(BAUD.load(Relaxed), SpiClock::Div1 as u32);
    } else {
        assert!(matches!(result, Err(Error::Timeout)));
        assert_eq!(TRANSFERS.load(Relaxed), stall);
        assert_eq!(CONTROL.load(Relaxed) & 1, 0);
        assert_eq!(BAUD.load(Relaxed), SpiClock::Div5 as u32);
    }
    assert_eq!(PUBLISHED.load(Relaxed), 0);
    assert!(!ADDRESSED.load(Relaxed));
}

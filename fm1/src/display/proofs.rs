//! The controller model observes publication, address, and count in order.
//! It supplies DONE on the first poll or holds the selected transfer until
//! its timeout. This checks the driver. Bus ordering and clock timing
//! still require board measurements.

#![allow(dead_code, reason = "Kani stubs have no ordinary Rust callers.")]

use super::*;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

static WRITES: AtomicU32 = AtomicU32::new(0);
static PUBLISHED: AtomicU32 = AtomicU32::new(0);
static ADDRESSED: AtomicBool = AtomicBool::new(false);
static COUNT: AtomicU32 = AtomicU32::new(0);
static CONTROL: AtomicU32 = AtomicU32::new(0);
static BAUD: AtomicU32 = AtomicU32::new(0);
static TRANSFERS: AtomicU32 = AtomicU32::new(0);
static STALL: AtomicU32 = AtomicU32::new(0);
static TIME: AtomicU32 = AtomicU32::new(0);

unsafe extern "C" fn publish(bytes: *const u8, len: u32) {
    assert_eq!(bytes, (&raw const DMA_BUFFER).cast::<u8>());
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
        0x11d00 => CONTROL.store(value & !(ACK | DONE), Relaxed),
        0x11d04 => BAUD.store(value, Relaxed),
        0x11d0c => {
            assert_ne!(PUBLISHED.load(Relaxed), 0);
            assert_eq!(value, bus_address(&raw const DMA_BUFFER));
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
    let failed = kani::any();
    let pending: Option<u32> = kani::any();
    spi.failed = failed;
    spi.pending_since = pending;
    let writes = WRITES.load(Relaxed);
    let len: usize = kani::any();
    let idle = !failed && pending.is_none();
    assert_eq!(spi.staging().is_ok(), idle);

    let result = spi.start_dma(len, kani::any());
    if idle && len != 0 && len <= CHUNK {
        assert_eq!(result, Ok(()));
        assert!(spi.pending_since.is_some());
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
        assert_eq!(spi.pending_since, pending);
        assert_eq!(WRITES.load(Relaxed), writes);
        assert_eq!(COUNT.load(Relaxed), 0);
    }
    assert_eq!(spi.failed, failed);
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

// GPIO and the clock gate are outside this model. Only SPI control
// updates affect the modeled controller and its completion latch.
fn init_modify(address: usize, clear: u32, set: u32) {
    if address == 0x11d00 {
        let con = (CONTROL.load(Relaxed) & !clear) | set;
        CONTROL.store(
            if con & ACK == 0 {
                con
            } else {
                con & !(ACK | DONE)
            },
            Relaxed,
        );
    }
}

// As with init_modify, leave the GPIO latch outside the SPI1 model.
// The HAL checks each masked update and test_board checks the CS/DC trace.
fn ignore_gpio(_update: impl FnOnce()) {}

#[kani::proof]
#[kani::unwind(2)]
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

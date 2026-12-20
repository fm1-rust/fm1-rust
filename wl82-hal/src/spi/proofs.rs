//! Check SPI1 register accesses without assuming bus timing or DMA progress.

use super::{Divider, Spi1};
use core::{
    num::NonZeroU32,
    sync::atomic::{AtomicU32, Ordering::Relaxed},
};

static STATUS: AtomicU32 = AtomicU32::new(0);
static STEP: AtomicU32 = AtomicU32::new(0);
static LENGTH: AtomicU32 = AtomicU32::new(0);

#[kani::proof]
fn interrupt_only_masks_an_enabled_completion() {
    let (tx, mut irq) = Spi1::simulated(
        |address| {
            assert_eq!(address, 0x11d00);
            STEP.fetch_add(1, Relaxed);
            STATUS.load(Relaxed)
        },
        |address, value| match STEP.fetch_add(1, Relaxed) {
            0 => assert_eq!((address, value), (0x11d00, 0x4021)),
            1 => assert_eq!((address, value), (0x11d04, 4)),
            3 => {
                assert_eq!(address, 0x11d00);
                STATUS.store(value, Relaxed);
            }
            _ => unreachable!("unexpected interrupt write"),
        },
    )
    .start(Divider::Div5);
    let status = kani::any::<u32>();
    STATUS.store(status, Relaxed);
    let active = status & 0xa000 == 0xa000;
    assert_eq!(irq.mask_if_done(), active);
    assert!(!irq.mask_if_done());
    assert_eq!(tx.is_done(), status & 0x8000 != 0);
    assert_eq!(STEP.load(Relaxed), if active { 6 } else { 5 });
    assert_eq!(
        STATUS.load(Relaxed),
        if active { status & !0x6000 } else { status }
    );
}

#[kani::proof]
fn dma_launch_writes_address_then_exact_byte_count() {
    let Some(bytes) = NonZeroU32::new(kani::any()) else {
        return;
    };
    kani::assume(bytes.get() <= 3840);
    LENGTH.store(bytes.get(), Relaxed);
    let (mut tx, _) = Spi1::simulated(
        |address| {
            assert_eq!(STEP.fetch_add(1, Relaxed), 2);
            assert_eq!(address, 0x11d00);
            0xa021
        },
        |address, value| {
            let expected = match STEP.fetch_add(1, Relaxed) {
                0 => (0x11d00, 0x4021),
                1 => (0x11d04, 4),
                3 => (0x11d00, 0xc021),
                4 => (0x11d0c, 0x01c0_1000),
                5 => (0x11d10, LENGTH.load(Relaxed)),
                _ => unreachable!("extra SPI1 write"),
            };
            assert_eq!((address, value), expected);
        },
    )
    .start(Divider::Div5);
    tx.prepare(false);
    assert_eq!(STEP.load(Relaxed), 4);
    // SAFETY: The model only checks register writes. Its aligned source
    // represents a published, permanently reserved 3840-byte strip.
    unsafe { tx.start_dma(0x01c0_1000, bytes) };
    assert_eq!(STEP.load(Relaxed), 6);
}

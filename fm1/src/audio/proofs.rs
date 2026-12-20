//! Execute the actual two-frame DMA copy, including clipping, on a
//! sequential model. Hardware is assumed to latch a new pending flag
//! after an acknowledgement and to read only the programmed SRAM range.
//! Model preemption at preparation and publication, not CPU/DMA bus timing.
#![allow(dead_code, reason = "Kani selects the hardware stubs by name.")]

use super::*;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

const CON0: usize = 0x12e00;
const STATUS: usize = 0x12e08;
const RUN: u32 = 1 << 11;
static CONTROL: AtomicU32 = AtomicU32::new(0);
static FLAGS: AtomicU32 = AtomicU32::new(0);
static NOW: AtomicU32 = AtomicU32::new(0);
static PUBLISHED: AtomicBool = AtomicBool::new(false);
static LATE: AtomicBool = AtomicBool::new(false);
static END: AtomicU32 = AtomicU32::new(0);

// Model the bus as eight aligned words, exactly the size of both
// two-frame halves. This checks the driver's multidimensional offsets
// against a flat allocation with no spare space for an extra store.
fn two_halves<const N: usize>() -> *mut Block<N> {
    static mut RING: [i32; 8] = [0; 8];
    assert_eq!(N, 2);
    (&raw mut RING).cast()
}

fn read(addr: usize) -> u32 {
    match addr {
        CON0 => CONTROL.load(Relaxed),
        STATUS => FLAGS.load(Relaxed),
        _ => 0,
    }
}

fn write(addr: usize, value: u32) {
    match addr {
        CON0 => CONTROL.store(value, Relaxed),
        STATUS => {
            FLAGS.fetch_and(!(value << 4), Relaxed);
        }
        0x12e20 => assert_eq!(value, 4),
        0x12e1c => assert_eq!(value, registers::bus_address(dma::<2>())),
        _ => {}
    }
}

fn sync() {
    // The startup and shutdown barriers run with RUN clear. A barrier
    // during playback follows the last sample store. A full turn can
    // leave the selector unchanged but latch a fresh pending flag.
    if CONTROL.load(Relaxed) & RUN != 0 {
        assert!(!PUBLISHED.swap(true, Relaxed));
        NOW.store(END.load(Relaxed), Relaxed);
        if LATE.load(Relaxed) {
            FLAGS.store(0x80, Relaxed);
        }
    }
}

fn clock() -> u32 {
    NOW.load(Relaxed)
}

#[kani::proof]
#[kani::unwind(4)]
#[kani::stub(super::dma, two_halves)]
#[kani::stub(crate::registers::read, read)]
#[kani::stub(crate::registers::write, write)]
#[kani::stub(crate::registers::csync, sync)]
#[kani::stub(crate::time::cycles, clock)]
fn alnk0_preempted_refill() {
    // Start at the first refill. Host tests cover board routing, PLL
    // rejection, and the silent initial contents of both halves.
    let port = Alnk0::simulated(read, write);
    let words = NonZeroU16::new(4).expect("two stereo frames");
    // SAFETY: The model records the address of the two initialized
    // halves. No physical device accesses this proof's static array.
    let tx = unsafe { port.into_tx(registers::bus_address(dma::<2>()), words, |_| {}, sync) };
    let mut stream = Stream::<2> {
        tx,
        pins: crate::gpio::PortC::split().audio,
        previous: None,
    };
    assert_eq!(CONTROL.load(Relaxed), 0x980);

    let active: bool = kani::any();
    let changed: bool = kani::any();
    let pending: bool = kani::any();
    let during_copy: bool = kani::any();
    let start: u32 = kani::any();
    let prepared: u32 = kani::any();
    let elapsed: u32 = kani::any();
    // Both elapsed times include any preemption. Service completes in
    // less than one TIMER4 revolution, possibly across its zero point.
    kani::assume(prepared <= elapsed);
    NOW.store(start, Relaxed);
    END.store(start.wrapping_add(elapsed), Relaxed);
    LATE.store(during_copy, Relaxed);
    FLAGS.store(0x80, Relaxed);
    CONTROL.store(0x980 | (u32::from(active) << 15), Relaxed);
    let pcm: Block<2> = kani::any();
    let result = stream.try_write_with(|| {
        assert_eq!(FLAGS.load(Relaxed), 0);
        NOW.store(start.wrapping_add(prepared), Relaxed);
        if changed {
            CONTROL.fetch_xor(1 << 15, Relaxed);
        }
        if pending {
            FLAGS.store(0x80, Relaxed);
        }
        &pcm
    });

    // Two frames allow 2 * 544 = 1,088 ticks. The final 136 are reserved
    // for copying. A late publication reports Late even after stores.
    let copied = !changed && !pending && prepared < 952;
    let written = copied && !during_copy && elapsed < 1088;
    assert_eq!(PUBLISHED.load(Relaxed), copied);
    assert_eq!(
        result,
        if written {
            Refill::Written
        } else {
            Refill::Late
        }
    );
    assert_eq!(FLAGS.load(Relaxed) != 0, pending || (copied && during_copy));

    // Probe any word. Each half holds four words, with left and right
    // alternating. A stale preparation must leave both halves untouched.
    let word = usize::from(kani::any::<u8>() & 7);
    // SAFETY: The CPU writer is finished and the index selects one of
    // eight initialized words. No physical hardware reads this fixture.
    let actual = unsafe { dma::<2>().cast::<i32>().add(word).read_volatile() };
    let expected = if copied && word / 4 != usize::from(active) {
        pcm[(word / 2) % 2][word % 2].clamp(-8_388_608, 8_388_607)
    } else {
        0
    };
    assert!(actual == expected);
    kani::cover!(start.wrapping_add(elapsed) < start && written);
    kani::cover!(copied && during_copy && result == Refill::Late);
    kani::cover!(pending && !changed && !copied);
    drop(stream);
    assert_eq!(CONTROL.load(Relaxed) & RUN, 0);
    assert_eq!(FLAGS.load(Relaxed), 0);
}

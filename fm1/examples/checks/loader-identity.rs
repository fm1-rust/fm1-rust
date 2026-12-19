//! Interpreter fixture for the handoff from m-bootloader to application RAM.
#![cfg_attr(target_os = "none", no_std)]
#![cfg_attr(target_os = "none", no_main)]
#![forbid(unsafe_code)]

use core::hint::{black_box, spin_loop};
use static_cell::ConstStaticCell;

static BUFFER: ConstStaticCell<[u8; 16384]> = ConstStaticCell::new([0; 16384]);

fm1::entry!(app);

fn app(_: fm1::Board) -> ! {
    let bytes = BUFFER.take();
    // Require all 48 bytes of the former record to be inside this allocation.
    let offset = 0x01c0_2040_usize
        .checked_sub(bytes.as_ptr().addr())
        .expect("buffer start");
    let slot = &mut bytes[offset..][..48];
    slot[..16].copy_from_slice(b"AC79BLIDmyapp\0\0\0");
    black_box(&mut *slot);

    // Keep the borrow live across the getter. The interpreter observes the
    // result in the last byte without depending on Rust symbol mangling.
    slot[47] = match fm1::identity::bootloader() {
        Some(id) if id.board == fm1::identity::FM1_BOARD => b'Y',
        None => b'N',
        Some(_) => b'?',
    };
    black_box(slot);
    loop {
        spin_loop();
    }
}

#[cfg(target_os = "none")]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    loop {
        spin_loop();
    }
}

//! Drive the actual FWSC through Felucca's host, SysEx, loader, and NOR model.
//! test-hub-install.sh links a separate single-threaded executable per image.

use core::{
    ffi::{c_char, c_int, c_long, c_void},
    ptr,
};
use std::{env, fs, process};

const NOR_SIZE: u32 = 0x10_0000;
const STAGING: u32 = 0xe_0000;
const RECORD: u32 = 0xe_4f00;
const STOCK: u32 = 0xe_8f00;
const GLOBALS: u32 = 0xf_c000;

// SAFETY: These declarations match the pinned tests/ldr_bounds_test.c.
// The model's pointers never outlive its static buffers or our case labels.
unsafe extern "C" {
    static mut h_hdr: [u8; 0x400];
    static mut h_fl: [u8; 0x101000];
    static mut h_fl_off: u32;
    static mut h_fl_size: u32;
    static mut nor: [u8; NOR_SIZE as usize];
    static mut before: [u8; NOR_SIZE as usize];
    static mut cut_at: c_long;
    static mut fails: c_int;
    static mut violations: c_int;

    fn begin(name: *const c_char);
    fn dev_init(old_len: u32, old_end: u32);
    fn run(fast: c_int) -> c_int;
    fn check_recovery();
    fn same(lo: u32, hi: u32) -> c_int;
    fn app_is_pkg() -> c_int;
    fn rec_valid(at: u32) -> c_int;
}

fn main() {
    let image = fs::read(env::args_os().nth(1).expect("FWSC path")).expect("read FWSC");
    let end: u32 = env!("FL_APP_END").parse().expect("flash extent");
    assert!((0x6000..=STAGING).contains(&end));

    // The Hub skips one product marker after each of the first twenty
    // 47-byte groups. The rest of the UFW header and flash.bin are contiguous.
    let mut header = [0; 0x400];
    let (groups, rest) = header.split_at_mut(20 * 47);
    let (blocks, tail) = image.split_at(20 * 48);
    for (src, dst) in blocks
        .as_chunks::<48>()
        .0
        .iter()
        .zip(groups.as_chunks_mut::<47>().0)
    {
        dst.copy_from_slice(&src[..47]);
    }
    let (unmarked, data) = tail.split_at(rest.len());
    rest.copy_from_slice(unmarked);
    let flash = &data[..end as usize];

    // SAFETY: The model is idle. The distinct byte arrays fit the bounded
    // image, its V15 boot head, and the full NOR snapshot, respectively.
    // No Rust borrow of model state survives a call into the loader.
    unsafe {
        h_hdr = header;
        ptr::copy_nonoverlapping(flash.as_ptr(), (&raw mut h_fl).cast(), flash.len());
        h_fl_off = 0x400;
        h_fl_size = end;
        begin(c"corrupted package".as_ptr());
        dev_init(0x4f00, 0x9000);
        ptr::copy_nonoverlapping(flash.as_ptr(), (&raw mut nor).cast(), 0x4000);
        before = nor;

        h_fl[0x5000] ^= 1;
        assert!(run(0) < 0, "accepted corrupt payload");
        assert_ne!(same(0, NOR_SIZE), 0, "corrupt payload changed flash");
        h_fl[0x5000] ^= 1;

        begin(c"power loss during programming".as_ptr());
        cut_at = 20;
        run(0);
    }
    eprintln!("expected a power cut during programming");
    process::exit(1)
}

/// # Safety
/// Only the model's flash_op may call this, after partially applying the
/// selected operation. Abandon the interrupted session permanently.
// SAFETY: The test redirects just the model's longjmp symbol here. Its
// jmp_buf argument decays to a pointer on the Linux host. Never read it,
// jump across Rust frames, or return to the interrupted flash operation.
#[unsafe(no_mangle)]
unsafe extern "C" fn fm1_hub_cut(_: *mut c_void, _: c_int) -> ! {
    // SAFETY: The interrupted session is suspended on this thread. Its
    // writes are complete up to the cut. Disable further cuts before
    // starting a fresh session against the same initialized model.
    unsafe {
        check_recovery();
        assert_ne!(rec_valid(RECORD), 0, "missing recovery record");
        cut_at = -1;
        assert_eq!(run(0), 0, "resume failed");
        assert_ne!(app_is_pkg(), 0, "installed image differs from package");
        assert_ne!(same(0, 0x4000), 0, "boot head changed");
        assert_ne!(same(h_fl_size, STAGING), 0, "data outside image changed");
        assert_ne!(same(GLOBALS, NOR_SIZE), 0, "globals changed");
        assert_eq!(
            rec_valid(RECORD) | rec_valid(STOCK),
            0,
            "record still valid"
        );
        assert_eq!(fails | violations, 0, "Felucca model rejected install");
    }
    println!("Hub corruption, power cut, and recovery passed");
    process::exit(0)
}

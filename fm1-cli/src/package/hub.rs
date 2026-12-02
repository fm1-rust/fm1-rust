//! Build Felucca's SRAM updater for this package's actual installation extent.

use super::{fwsc::crc16, invalid};
use std::{env, fs, io, path::Path, process::Command};

const REV: &str = "1469240242ff4bd7a5d8b0fe4ea910cb3c894daa";
pub(super) const BOOT: &[u8; super::BOOT_AREA] = include_bytes!("hub/v15-head.bin");
const LOAD: u32 = 0x01c0_a800;
const NAME: &[u8] = b"usb_hid_ota.bin";
const MARKER: &[u8] = b"FELUCCA-LOADER-1";

fn run(cmd: &mut Command) -> io::Result<()> {
    let status = cmd.status()?;
    if !status.success() {
        return Err(io::Error::other(format!("{cmd:?} failed ({status})")));
    }
    Ok(())
}

pub(super) fn loader(source: &Path, flash_end: usize) -> io::Result<Vec<u8>> {
    let bin = env::var_os("PI32V2_BIN")
        .ok_or_else(|| invalid("set PI32V2_BIN to the pi32v2 LLVM bin directory"))?;
    let bin = fs::canonicalize(bin)?;
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path();
    let archive = dir.join("src.tar");
    // Materialize the pinned Git objects, independent of the checkout's branch or local edits.
    run(Command::new("git")
        .arg("-C")
        .arg(source)
        .args(["archive", "--format=tar", "-o"])
        .arg(&archive)
        .args([REV, "loader", "chip", "boards/fm1"]))?;
    run(Command::new("tar")
        .current_dir(dir)
        .arg("-xf")
        .arg(&archive))?;
    fs::write(dir.join("loader.patch"), include_bytes!("hub/loader.patch"))?;
    run(Command::new("git")
        .current_dir(dir)
        .args(["apply", "loader.patch"]))?;
    let compile = |input: &str, object: &str| {
        run(Command::new(bin.join("clang"))
            .current_dir(dir)
            .args([
                "--target=pi32v2",
                "-mcpu=ac791n",
                "-Os",
                "-ffreestanding",
                "-ffunction-sections",
                "-fdata-sections",
                "-Ichip",
                "-Iboards/fm1",
            ])
            .arg(format!("-DFL_APP_END={flash_end:#x}u"))
            .args(["-c", input, "-o", object]))
    };
    compile("loader/crt0_ldr.S", "start.o")?;
    compile("loader/loader.c", "loader.o")?;
    run(Command::new(bin.join("ld.lld")).current_dir(dir).args([
        "--gc-sections",
        "-e",
        "_start",
        "-T",
        "loader/loader.ld",
        "start.o",
        "loader.o",
        "-o",
        "loader.elf",
    ]))?;
    run(Command::new(bin.join("llvm-objcopy"))
        .current_dir(dir)
        .args(["-O", "binary", "-j", ".text", "loader.elf", "loader.bin"]))?;
    let image = fs::read(dir.join("loader.bin"))?;
    let mut body = header(
        crc16(&image),
        u32::try_from(image.len()).map_err(invalid)?,
        LOAD,
        0,
    )
    .to_vec();
    for block in image.chunks(4096) {
        let compressed = lz4_flex::block::compress(block);
        body.extend(
            u32::try_from(compressed.len())
                .map_err(invalid)?
                .to_le_bytes(),
        );
        body.extend(u32::try_from(block.len()).map_err(invalid)?.to_le_bytes());
        body.extend(compressed);
    }
    let mut ota = header(
        crc16(&body),
        32,
        u32::try_from(body.len()).map_err(invalid)?,
        0x41,
    )
    .to_vec();
    ota.extend(body);
    check_loader(&ota)?;
    Ok(ota)
}

fn header(crc: u16, first: u32, second: u32, attr: u8) -> [u8; 32] {
    let mut h = [0; 32];
    h[2..4].copy_from_slice(&crc.to_le_bytes());
    h[4..8].copy_from_slice(&first.to_le_bytes());
    h[8..12].copy_from_slice(&second.to_le_bytes());
    h[12] = attr;
    h[16..][..NAME.len()].copy_from_slice(NAME);
    let check = crc16(&h[2..]);
    h[..2].copy_from_slice(&check.to_le_bytes());
    h
}

fn field(bytes: &[u8], at: usize) -> usize {
    u32::from_le_bytes(bytes[at..][..4].try_into().expect("fixed-size header")) as usize
}

pub(super) fn check_loader(ota: &[u8]) -> io::Result<()> {
    let bad = || invalid("invalid Felucca ota.bin");
    if !(72..=0x4e20).contains(&ota.len()) {
        return Err(bad());
    }
    let (outer, body) = ota.split_at(32);
    let (inner, mut blocks) = body.split_at(32);
    let len = field(inner, 4);
    if outer
        != header(
            crc16(body),
            32,
            u32::try_from(body.len()).map_err(invalid)?,
            0x41,
        )
        || !(1..=0x14000).contains(&len)
        || !blocks
            .get(8..72)
            .is_some_and(|prefix| prefix.windows(MARKER.len()).any(|w| w == MARKER))
    {
        return Err(bad());
    }
    let mut image = Vec::with_capacity(len);
    while !blocks.is_empty() {
        let (sizes, rest) = blocks.split_at_checked(8).ok_or_else(bad)?;
        let (compressed, tail) = rest.split_at_checked(field(sizes, 0)).ok_or_else(bad)?;
        let n = field(sizes, 4);
        if compressed.len() > 4096
            || !(1..=4096).contains(&n)
            || n > len.saturating_sub(image.len())
        {
            return Err(bad());
        }
        let decoded = lz4_flex::block::decompress(compressed, n).map_err(invalid)?;
        if decoded.len() != n {
            return Err(bad());
        }
        image.extend(decoded);
        blocks = tail;
    }
    let identity = b"ota-FM-1_900\0";
    if len != image.len()
        || inner != header(crc16(&image), u32::try_from(len).map_err(invalid)?, LOAD, 0)
        || !image.windows(identity.len()).any(|w| w == identity)
    {
        return Err(bad());
    }
    Ok(())
}

//! CLI compatibility tests for firmware built with fm1-assets.ld.

use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::Path,
    process::{Command, Output},
};

// ELF32 with out-of-order PT_LOADs for code, initialized RAM, BSS and XIP assets.
const ELF: &[u8] = include_bytes!("fixtures/assets.elf");

fn package(dir: &Path) -> io::Result<Output> {
    Command::new(env!("CARGO_BIN_EXE_fm1"))
        .current_dir(dir)
        .args(["package", "firmware"])
        .output()
}

#[test]
fn matches_reference_packager() -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let dir = dir.path();
    fs::write(dir.join("firmware"), ELF)?;
    let result = package(dir)?;
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );

    // Both hashes come from fm1-assets/tools/package.py at 951376a6.
    for (file, expected) in [
        (
            "firmware.bin",
            "918dd1094e84bb7f072ee5e294559cddba6cfc5d9d22d2ec6a67a3cec0f2218b",
        ),
        (
            "firmware.fwsc",
            "4a42a0ac4aa903e3ccf951c1f35c074ef7ce398128f8e1e7afbb6513da7e92cd",
        ),
    ] {
        let digest = Sha256::digest(fs::read(dir.join(file))?);
        let hex: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
        assert_eq!(hex, expected, "{file}");
    }
    Ok(())
}

#[test]
fn invalid_layout_preserves_existing_outputs() -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let dir = dir.path();
    fs::write(dir.join("firmware.bin"), b"old raw")?;
    fs::write(dir.join("firmware.fwsc"), b"old package")?;
    // Each change independently invalidates the known-good fixture.
    const PHDR: usize = 52;
    const ASSET_PHDR: usize = PHDR + 32;
    const ASSET_SHDR: usize = PHDR + 4 * 32 + 40;
    for (offset, value) in [
        (24, 0),                        // unexpected entry
        (PHDR + 12, 0x0200_0120),       // RAM initializer overlaps code
        (ASSET_PHDR + 4, u32::MAX),     // truncated segment
        (ASSET_PHDR + 24, 6),           // writable asset segment
        (ASSET_SHDR, 0),                // missing named section
        (ASSET_SHDR + 12, 0x0200_1001), // misaligned assets
        (ASSET_SHDR + 20, 0xe0000),     // crosses flash limit
    ] {
        let mut input = ELF.to_vec();
        input[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        fs::write(dir.join("firmware"), input)?;
        assert!(
            !package(dir)?.status.success(),
            "accepted change at offset {offset}"
        );
    }
    assert_eq!(fs::read(dir.join("firmware.bin"))?, b"old raw");
    assert_eq!(fs::read(dir.join("firmware.fwsc"))?, b"old package");
    Ok(())
}

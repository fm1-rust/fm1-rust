//! Compatibility tests for both FM-1 package layouts.

use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::Path,
    process::{Command, Output},
};

// ELF32 with out-of-order PT_LOADs for code, initialized RAM, BSS and XIP assets.
const ELF: &[u8] = include_bytes!("fixtures/assets.elf");
// A linked BSP image with three two-sector slots. Source and rebuild command in storage.s.
const STORAGE_ELF: &[u8] = include_bytes!("fixtures/storage.elf");

fn fm1(dir: &Path, args: &[&str]) -> io::Result<Output> {
    Command::new(env!("CARGO_BIN_EXE_fm1"))
        .current_dir(dir)
        .args(args)
        .output()
}

#[test]
fn installs_only_the_seeded_storage_prefix() -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let dir = dir.path();
    fs::write(dir.join("firmware"), STORAGE_ELF)?;
    assert!(fm1(dir, &["package", "firmware"])?.status.success());
    let original_raw = fs::read(dir.join("firmware.bin"))?;
    let original_pkg = fs::read(dir.join("firmware.fwsc"))?;

    let result = fm1(
        dir,
        &[
            "package",
            "--storage-seed",
            "TEST:.preset",
            "--storage-seed",
            "MIDI:.empty",
            "firmware",
        ],
    )?;
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    const START: usize = 0xd0000;
    const COPY: usize = 2 * 4096;
    const END: usize = START + 4 * COPY; // Leave the third slot on the device alone.
    const RAW_START: usize = 0x4120;
    let raw = fs::read(dir.join("firmware.bin"))?;
    assert_eq!(raw.len(), END - RAW_START);
    assert_eq!(&raw[..original_raw.len()], original_raw);
    assert!(
        raw[original_raw.len()..START - RAW_START]
            .iter()
            .all(|&b| b == 0xff)
    );

    let mut expected = vec![0xff; 4 * COPY];
    expected[..12].copy_from_slice(b"F1S2TEST\0\x03\x02\0");
    expected[256..262].copy_from_slice(b"preset");
    // Independent CRC-32/ISO-HDLC vectors for payload || tag || commit header.
    expected[COPY - 256..COPY - 240].copy_from_slice(b"DONE\0\0\0\0\x06\0\0\0\xdb\x28\x51\x9c");
    expected[2 * COPY..2 * COPY + 12].copy_from_slice(b"F1S2MIDI\x01\x03\x02\0");
    expected[3 * COPY - 256..3 * COPY - 240]
        .copy_from_slice(b"DONE\0\0\0\0\0\0\0\0\xf3\x4e\x02\x6e");
    assert_eq!(&raw[START - RAW_START..], expected);

    // Only the outer FWSC header changes. The encrypted application directory,
    // both file CRCs and physically erased padding survive intact.
    let package = fs::read(dir.join("firmware.fwsc"))?;
    const PREFIX: usize = 0x400 + 20;
    assert_eq!(package.len(), PREFIX + END);
    assert_eq!(
        &package[PREFIX..original_pkg.len()],
        &original_pkg[PREFIX..]
    );
    assert!(
        package[original_pkg.len()..PREFIX + START]
            .iter()
            .all(|&b| b == 0xff)
    );
    assert_eq!(&package[PREFIX + START..], expected);
    assert!(
        fm1(dir, &["unpack", "firmware.fwsc", "app.bin"])?
            .status
            .success()
    );
    Ok(())
}

#[test]
fn invalid_storage_seeds_preserve_both_outputs() -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let dir = dir.path();
    fs::write(dir.join("firmware"), STORAGE_ELF)?;
    fs::write(dir.join("no-symbols"), ELF)?;
    fs::write(dir.join("firmware.bin"), b"old raw")?;
    fs::write(dir.join("firmware.fwsc"), b"old package")?;
    for (image, seeds, diagnostic) in [
        (
            "firmware",
            &["TEST:.missing"][..],
            "missing .missing section",
        ),
        ("firmware", &["TEST:.fm1_assets"], "non-allocated PROGBITS"),
        (
            "firmware",
            &["TEST:.too_big"],
            "exceeds slot 0 capacity 7680",
        ),
        ("firmware", &["XYZ:.preset"], "expected OWNER:SECTION"),
        (
            "firmware",
            &["TEST:.empty"; 4],
            "4 seeds exceed 3 storage slots",
        ),
        ("no-symbols", &["TEST:.preset"], "linker symbols"),
    ] {
        let mut args = vec!["package", image];
        for seed in seeds {
            args.extend(["--storage-seed", seed]);
        }
        let result = fm1(dir, &args)?;
        let stderr = String::from_utf8_lossy(&result.stderr);
        assert!(
            !result.status.success() && stderr.contains(diagnostic),
            "{args:?}: {stderr}"
        );
    }
    assert_eq!(fs::read(dir.join("firmware.bin"))?, b"old raw");
    assert_eq!(fs::read(dir.join("firmware.fwsc"))?, b"old package");
    Ok(())
}

#[test]
fn matches_reference_packager() -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let dir = dir.path();
    fs::write(dir.join("firmware"), ELF)?;
    let result = fm1(dir, &["package", "firmware"])?;
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );

    // Both hashes come from the fm1-assets packager at 951376a6.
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
    assert!(
        fm1(dir, &["unpack", "firmware.fwsc", "app.bin"])?
            .status
            .success()
    );
    assert_eq!(
        fs::read(dir.join("app.bin"))?,
        fs::read(dir.join("firmware.bin"))?[..10]
    );
    assert!(
        !fm1(dir, &["package", "--app-only", "firmware"])?
            .status
            .success()
    );
    Ok(())
}

#[test]
fn custom_product_ids_change_only_the_fwsc_markers() -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let dir = dir.path();
    fs::write(dir.join("firmware"), ELF)?;
    assert!(fm1(dir, &["package", "firmware"])?.status.success());
    let raw = fs::read(dir.join("firmware.bin"))?;
    let original = fs::read(dir.join("firmware.fwsc"))?;

    // Independent wire vectors include a leading zero and the longest supported ID.
    for (id, markers) in [
        ("FM-1_123", &b"GO05d79;"[..]),
        ("FM-1_00012345", &b"GO05d678:<>@B"[..]),
    ] {
        assert!(
            fm1(dir, &["package", "--product-id", id, "firmware"])?
                .status
                .success()
        );
        let mut expected = original.clone();
        for (block, marker) in expected[..20 * 48]
            .as_chunks_mut::<48>()
            .0
            .iter_mut()
            .zip(markers.iter().copied().chain(core::iter::repeat(0x7d)))
        {
            block[47] = marker;
        }
        assert_eq!(fs::read(dir.join("firmware.fwsc"))?, expected);
        assert_eq!(fs::read(dir.join("firmware.bin"))?, raw);
        let unpack = fm1(dir, &["unpack", "firmware.fwsc", "app.bin"])?;
        assert!(unpack.status.success());
        assert!(String::from_utf8_lossy(&unpack.stdout).contains(id));
        assert_eq!(fs::read(dir.join("app.bin"))?, raw[..10]);
    }
    Ok(())
}

#[test]
fn malformed_product_ids_preserve_outputs() -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let dir = dir.path();
    fs::write(dir.join("firmware"), ELF)?;
    fs::write(dir.join("firmware.bin"), b"old raw")?;
    fs::write(dir.join("firmware.fwsc"), b"old package")?;
    for id in [
        "123",
        "FM-1_12",
        "FM-1_123456789",
        "FM-1_12A",
        "FM-1_１２３",
    ] {
        let result = fm1(dir, &["package", "--product-id", id, "firmware"])?;
        assert!(!result.status.success(), "{id}");
    }
    assert_eq!(fs::read(dir.join("firmware.bin"))?, b"old raw");
    assert_eq!(fs::read(dir.join("firmware.fwsc"))?, b"old package");

    assert!(fm1(dir, &["package", "firmware"])?.status.success());
    let mut damaged = fs::read(dir.join("firmware.fwsc"))?;
    damaged[7 * 48 - 1] = 0x7d; // Padding between the first and last ID digits.
    fs::write(dir.join("firmware.fwsc"), damaged)?;
    fs::write(dir.join("app.bin"), b"old app")?;
    assert!(
        !fm1(dir, &["unpack", "firmware.fwsc", "app.bin"])?
            .status
            .success()
    );
    assert_eq!(fs::read(dir.join("app.bin"))?, b"old app");
    Ok(())
}

#[test]
fn stock_package_matches_archived_blink() -> io::Result<()> {
    // The 820-byte app.bin from the 2e34e006 BSP reference, wrapped in an ELF PT_LOAD.
    let dir = tempfile::tempdir()?;
    let dir = dir.path();
    fs::write(dir.join("blink.elf"), include_bytes!("fixtures/blink.elf"))?;
    assert!(
        fm1(dir, &["package", "--app-only", "blink.elf"])?
            .status
            .success()
    );
    let container = fs::read(dir.join("blink.fwsc"))?;
    let digest = Sha256::digest(&container);
    let hex: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
    assert_eq!(
        hex,
        "d4e1312de1d10d948a511e5aff87d08fa8eb39bd0224738a8c0d360c78f70fcf"
    );
    let unpack = ["unpack", "blink.fwsc", "app.bin"];
    assert!(fm1(dir, &unpack)?.status.success());
    let app = fs::read(dir.join("blink.bin"))?;
    assert_eq!(fs::read(dir.join("app.bin"))?, app);
    for index in [47, 0, 72, 0x4500] {
        let mut damaged = container.clone();
        damaged[index] ^= 1;
        fs::write(dir.join("blink.fwsc"), damaged)?;
        assert!(!fm1(dir, &unpack)?.status.success());
        assert_eq!(fs::read(dir.join("app.bin"))?, app);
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
            !fm1(dir, &["package", "firmware"])?.status.success(),
            "accepted change at offset {offset}"
        );
    }
    assert_eq!(fs::read(dir.join("firmware.bin"))?, b"old raw");
    assert_eq!(fs::read(dir.join("firmware.fwsc"))?, b"old package");
    Ok(())
}

//! Link real pi32v2 images to exercise the BSP linker scripts and ELF loader together.

use super::load_regions;
use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process::Command,
};
use tempfile::TempDir;

struct Linker {
    bin: PathBuf,
    dir: TempDir,
}

impl Linker {
    fn link(
        &self,
        text: usize,
        data: usize,
        assets: usize,
        scripts: &[&str],
        error: Option<&str>,
    ) -> io::Result<Vec<u8>> {
        let dir = self.dir.path();
        fs::write(
            dir.join("test.s"),
            format!(
                r#"
            .section .entry,"ax"
            .globl _start
        _start:
            rts
            .text
            .space {text}, 0x22
            .data
            .space {data}, 0x55
            .if {assets}
            .section .fm1_assets,"a"
            .space {assets}, 0x77
            .endif
            .section .seed,"",@progbits
            .byte 0x33
        "#
            ),
        )?;
        let assembled = Command::new(self.bin.join("clang"))
            .current_dir(dir)
            .args(["--target=pi32v2", "-c", "test.s", "-o", "test.o"])
            .output()?;
        assert!(
            assembled.status.success(),
            "{}",
            String::from_utf8_lossy(&assembled.stderr)
        );
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
        let linked = Command::new(self.bin.join("ld.lld"))
            .current_dir(dir)
            .arg("-L")
            .arg(manifest.join("../fm1-assets"))
            .arg("-L")
            .arg(manifest.join("../fm1/runtime"))
            .args(scripts)
            .args(["test.o", "-o", "test.elf"])
            .output()?;
        let diagnostic = String::from_utf8_lossy(&linked.stderr);
        if let Some(error) = error {
            assert!(
                !linked.status.success() && diagnostic.contains(error),
                "expected {error}: {diagnostic}"
            );
            return Ok(Vec::new());
        }
        assert!(linked.status.success(), "{diagnostic}");
        let bytes = fs::read(dir.join("test.elf"))?;
        load_regions(&bytes, scripts.contains(&"-Tfm1.ld"), &[])?;
        Ok(bytes)
    }
}

#[test]
#[ignore = "requires pi32v2 clang and ld.lld in PI32V2_BIN"]
fn flash_boundaries() -> io::Result<()> {
    let linker = Linker {
        bin: env::var_os("PI32V2_BIN")
            .ok_or_else(|| io::Error::other("set PI32V2_BIN"))?
            .into(),
        dir: tempfile::tempdir()?,
    };
    let assets = ["-Tfm1-assets.ld"];
    let storage = ["-Tfm1-assets.ld", "-Tfm1-storage.x"];
    let bank = [
        "--defsym=__fm1_storage_slots=1",
        "--defsym=__fm1_storage_copy_sectors=4",
        "-Tfm1-assets.ld",
        "-Tfm1-storage.x",
    ];

    // RAM initialization bytes cross a sector boundary before the assets.
    let image = linker.link(64, 4096, 11, &assets, None)?;
    let regions = load_regions(&image, false, &[])?;
    assert!(regions.app.ends_with(&[0x55; 4096]));
    assert_eq!(regions.assets, Some((0x2000, [0x77; 11].as_slice())));

    // Only the opt-in script permits an application beyond the stock ceiling.
    linker.link(0x90000, 4, 1, &["-Tfm1.ld"], Some("overflow"))?;
    let image = linker.link(0x90000, 4, 1, &assets, None)?;
    let regions = load_regions(&image, false, &[])?;
    assert!(regions.app.len() > 0x8eee0);
    assert_eq!(regions.assets, Some((0x91000, [0x77].as_slice())));

    // Exact fits and one-byte overflows for assets, default storage and a 15,872-byte bank.
    for (scripts, remaining, error) in [
        (assets.as_slice(), 0xdc000 - 0x91000, "exceed"),
        (storage.as_slice(), 0xd4000 - 0x91000, "storage boundary"),
        (bank.as_slice(), 0xd0000 - 0x91000, "storage boundary"),
    ] {
        linker.link(0x90000, 4, remaining, scripts, None)?;
        linker.link(
            0x90000,
            4,
            remaining.checked_add(1).expect("one byte beyond flash"),
            scripts,
            Some(error),
        )?;
    }
    linker.link(0xc8000, 0xd000, 1, &storage, Some("storage boundary"))?;

    // The stock app-only layout can also install a storage record.
    let seeds = ["SYN1:.seed".parse().map_err(super::invalid)?];
    let stock = linker.link(64, 4, 0, &["-Tfm1.ld", "-Tfm1-storage.x"], None)?;
    let regions = load_regions(&stock, true, &seeds)?;
    assert!(
        regions
            .storage
            .is_some_and(|s| s.start == 0xd8000 && s.bytes[256] == 0x33)
    );

    // A custom script can bypass the BSP's linker assertions. The packager
    // must still reject a reservation past calibration or overlapping the app.
    for (start, sectors, diagnostic) in [
        (
            "--defsym=__fm1_storage_start=0xdc000",
            "--defsym=__fm1_storage_copy_sectors=1",
            "inconsistent",
        ),
        (
            "--defsym=__fm1_storage_start=0x4000",
            "--defsym=__fm1_storage_copy_sectors=108",
            "overlaps",
        ),
    ] {
        let image = linker.link(
            64,
            4,
            0,
            &["-Tfm1.ld", "--defsym=__fm1_storage_slots=1", start, sectors],
            None,
        )?;
        assert!(
            load_regions(&image, true, &seeds)
                .err()
                .is_some_and(|e| e.to_string().contains(diagnostic))
        );
    }
    for (option, error) in [
        (
            "--defsym=__fm1_storage_slots=0",
            "invalid FM-1 storage geometry",
        ),
        (
            "--defsym=__fm1_storage_copy_sectors=0",
            "invalid FM-1 storage geometry",
        ),
        (
            "--defsym=__fm1_storage_slots=0x100000001",
            "invalid FM-1 storage geometry",
        ),
        (
            "--defsym=__fm1_storage_copy_sectors=255",
            "storage exceeds application flash",
        ),
    ] {
        linker.link(
            64,
            4,
            1,
            &[option, "-Tfm1-assets.ld", "-Tfm1-storage.x"],
            Some(error),
        )?;
    }
    Ok(())
}

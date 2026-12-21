//! Link real pi32v2 images to exercise the BSP linker scripts and ELF loader together.

use super::load_regions;
use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process::Command,
};
use tempfile::TempDir;

const STATICS: u64 = 0x7c000 - 0x4000; // less the two 8 KiB stacks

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
        self.assemble(Path::new("test.s"), "test.o")?;
        self.link_objects(scripts, error)
    }

    fn assemble(&self, source: &Path, object: &str) -> io::Result<()> {
        let assembled = Command::new(self.bin.join("clang"))
            .current_dir(self.dir.path())
            .args(["--target=pi32v2", "-c"])
            .arg(source)
            .args(["-o", object])
            .output()?;
        assert!(
            assembled.status.success(),
            "{}",
            String::from_utf8_lossy(&assembled.stderr)
        );
        Ok(())
    }

    fn link_objects(&self, scripts: &[&str], error: Option<&str>) -> io::Result<Vec<u8>> {
        let dir = self.dir.path();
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

    fn check_stack_paint(&self, main: &str, original: &[u8]) -> io::Result<()> {
        let source = self.dir.path().join("unused.s");
        // Only the linker script may opt in, regardless of member order.
        let reordered = self.link_objects(&["-Tfm1.ld", "paint-first.a"], None)?;
        assert_eq!(
            load_regions(original, true, &[])?.app,
            load_regions(&reordered, true, &[])?.app
        );

        // A non-LTO Rust build can reference a reader from a function that
        // section GC discards after the linker extracts watermark.o.
        let gc = ["--gc-sections", "-Tfm1.ld", "startup.a"];
        let baseline = self.link_objects(&gc, None)?;
        fs::write(
            &source,
            format!(
                "{main}.section .text.unused,\"ax\",@progbits\nunused: goto fm1_user_stack_free\n"
            ),
        )?;
        self.assemble(&source, "test.o")?;
        for archive in ["startup.a", "paint-first.a"] {
            let flags = ["--gc-sections", "-Tfm1.ld", archive];
            let unused = self.link_objects(&flags, None)?;
            assert_eq!(
                load_regions(&baseline, true, &[])?.app,
                load_regions(&unused, true, &[])?.app
            );
            // An explicit opt-in must retain the prefix even under section GC.
            let opts = [
                "--gc-sections",
                "-Tfm1.ld",
                "-Tfm1-stack-watermark.x",
                archive,
            ];
            let enabled = self.link_objects(&opts, None)?;
            assert!(
                load_regions(&enabled, true, &[])?.app.len()
                    > load_regions(&baseline, true, &[])?.app.len()
            );
        }
        Ok(())
    }

    fn check_wrapped_start(&self, main: &str) -> io::Result<()> {
        let source = self.dir.path().join("wrapped.s");
        // With --wrap=_start the CPU1 reset prefix must still reach the
        // application's mailbox hook. GC drops the hook if it is bypassed.
        fs::write(
            &source,
            format!(
                r#"{main}
                .globl fm1_cpu1_hold
                fm1_cpu1_hold: rts
                .section .text.wrap,"ax",@progbits
                .globl __wrap__start
                __wrap__start: goto __real__start
                "#
            ),
        )?;
        self.assemble(&source, "test.o")?;
        for paint in [false, true] {
            let mut flags = vec![
                "--gc-sections",
                "--undefined=fm1_cpu1_probe_reset",
                "--wrap=_start",
                "-Tfm1.ld",
            ];
            if paint {
                flags.push("-Tfm1-stack-watermark.x");
            }
            flags.push("startup.a");
            let image = self.link_objects(&flags, None)?;
            let elf = super::ElfBytes::<super::LittleEndian>::minimal_parse(&image)
                .map_err(super::invalid)?;
            let (symbols, names) = elf
                .symbol_table()
                .map_err(super::invalid)?
                .ok_or_else(|| super::invalid("missing startup symbols"))?;
            let address = |name: &str| {
                symbols
                    .iter()
                    .find(|s| names.get(s.st_name as usize).ok() == Some(name))
                    .map(|s| s.st_value)
                    .ok_or_else(|| super::invalid(format!("missing {name}")))
            };
            assert!(address("__wrap__start")? > address("_start")?);
            let target = if paint {
                "fm1_paint_stacks"
            } else {
                "fm1_crt_start"
            };
            assert_eq!(address("__fm1_after_entry")?, address(target)?);
        }
        Ok(())
    }

    // Link the actual startup archive with and without the optional prefix.
    fn xip_ram(&self) -> io::Result<()> {
        let dir = self.dir.path();
        let runtime = Path::new(env!("CARGO_MANIFEST_DIR")).join("../fm1/runtime");
        self.assemble(&runtime.join("crt0.S"), "crt0.o")?;
        self.assemble(&runtime.join("loader_id.S"), "loader_id.o")?;
        self.assemble(&runtime.join("watermark.S"), "watermark.o")?;
        // An unused worker must stay in the archive, even with painting on.
        // Pulling this object would require the missing CPU1 application entry.
        self.assemble(&runtime.join("cpu1_entry.S"), "cpu1_entry.o")?;
        for (archive, first, second) in [
            ("startup.a", "crt0.o", "watermark.o"),
            ("paint-first.a", "watermark.o", "crt0.o"),
        ] {
            assert!(
                Command::new(self.bin.join("llvm-ar"))
                    .current_dir(dir)
                    .args(["crs", archive, first, second, "cpu1_entry.o", "loader_id.o"])
                    .status()?
                    .success()
            );
        }

        let main = ".text\n.globl main\nmain: rts\n";
        let source = dir.join("ram.s");
        fs::write(&source, main)?;
        self.assemble(&source, "test.o")?;
        let plain = ["-Tfm1.ld", "startup.a"];
        let original = self.link_objects(&plain, None)?;
        self.check_stack_paint(main, &original)?;
        self.check_wrapped_start(main)?;

        // The flash-off code must stay self-contained even without
        // --emit-relocs or a separate post-link verification step.
        let storage = format!("{main}.section .fm1_storage_ram,\"ax\"\n");
        fs::write(&source, format!("{storage}call main\nrts\n"))?;
        self.assemble(&source, "test.o")?;
        self.link_objects(&plain, Some("prohibited cross reference"))?;
        // A halfword of SRAM code followed by over-aligned data must
        // still form a contiguous, word-aligned CRT copy.
        fs::write(
            &source,
            format!("{storage}rts\n.data\n.balign 32\n.long 1\n"),
        )?;
        self.assemble(&source, "test.o")?;
        self.link_objects(&plain, None)?;

        // Both kinds of legacy input precede the radio in the object file.
        // The linker must still put the radio first in SRAM.
        let ram = format!(
            "{main}
            .section .fm1_uninit,\"aw\",@nobits
            .space 131072
            .section .fm1_stage.echo,\"aw\",@nobits
            .space 8192
            .section .fm1_stage,\"aw\",@nobits
            .space 32
            .section .fm1_radio,\"aw\",@nobits
            .space 2528
            .section .fm1_plugins.seq,\"aw\",@nobits
            .space 64
            .section .fm1_app,\"aw\",@nobits
            .space 32
            .bss
            .space 65536
        "
        );
        fs::write(&source, &ram)?;
        self.assemble(&source, "test.o")?;
        // WaveGraph's clipboard script checks the legacy output sections by name.
        fs::write(
            dir.join("clipboard.ld"),
            r#"INCLUDE fm1-xip-ram.x
            ASSERT(SIZEOF(.fm1_stage) == 8192 + 32, "wrong stage size")
            ASSERT(SIZEOF(.fm1_plugins) == 64, "missing plugins")
            ASSERT(SIZEOF(.fm1_app) == 32, "missing app")
            "#,
        )?;
        let image = self.link_objects(&["-Tfm1.ld", "-Tclipboard.ld", "startup.a"], None)?;
        assert_eq!(
            load_regions(&original, true, &[])?.app.len(),
            load_regions(&image, true, &[])?.app.len()
        );
        let elf = super::ElfBytes::<super::LittleEndian>::minimal_parse(&image)
            .map_err(super::invalid)?;
        for name in [
            ".fm1_radio",
            ".fm1_stage",
            ".fm1_plugins",
            ".fm1_app",
            ".fm1_uninit",
            ".bss",
        ] {
            let section = super::named_section(&elf, name)?;
            assert_eq!(section.sh_type, super::abi::SHT_NOBITS);
        }
        assert_eq!(
            super::named_section(&elf, ".fm1_radio")?.sh_addr,
            0x01c0_0000
        );
        assert_eq!(
            super::named_section(&elf, ".fm1_stage")?.sh_addr,
            0x01c0_0000 + 2528
        );
        assert_eq!(
            super::named_section(&elf, ".bss")?.sh_addr,
            0x01c0_0000 + 2528 + 8192 + 32 + 64 + 32 + 131_072
        );
        self.sram_code(main)?;
        self.loader_id()?;
        fs::write(&source, &ram)?;
        self.assemble(&source, "test.o")?;
        let painted = ["-Tfm1.ld", "-Tfm1-stack-watermark.x", "startup.a"];
        let image = self.link_objects(&painted, None)?;
        assert!(
            load_regions(&image, true, &[])?.app.len()
                > load_regions(&original, true, &[])?.app.len()
        );
        let mut bad = vec!["--defsym=__fm1_cpu0_stack_floor=0x01c78001"];
        bad.extend(painted);
        self.link_objects(&bad, Some("invalid CPU0 stack watermark bounds"))?;

        // Combine uninitialized SRAM with XIP assets and one factory slot.
        // Only initialized data belongs in the application payload.
        fs::write(
            &source,
            format!(
                r#"{ram}
                .data
                .space 4, 0x55
                .section .fm1_assets,"a"
                .byte 0x77
                .section .fm1_high_assets,"a"
                .space 0xf000, 0xbb
                .section .seed,"",@progbits
                .byte 0x33
            "#
            ),
        )?;
        self.assemble(&source, "test.o")?;
        let combined = [
            "--defsym=__fm1_storage_slots=1",
            "--defsym=__fm1_storage_copy_sectors=3",
            "-Tfm1-assets.ld",
            "-Tfm1-storage.x",
            "-Tfm1-stack-watermark.x",
            "startup.a",
        ];
        let image = self.link_objects(&combined, None)?;
        let seeds = ["SYN1:.seed".parse().map_err(super::invalid)?];
        let regions = load_regions(&image, false, &seeds)?;
        assert!(regions.app.ends_with(&[0x55; 4]));
        assert_eq!(regions.assets, Some((0x1000, [0x77].as_slice())));
        assert_eq!(regions.high, Some([0xbb; 0xf000].as_slice()));
        assert!(load_regions(&image, true, &[]).is_err());
        let (raw, flash) = super::fwsc::flash(&regions, false);
        assert_eq!(flash.len(), 0xdc000);
        assert_eq!(&raw[0xed000 - 0x4120..], &[0xbb; 0xf000]);
        assert_eq!(raw[0xd6000 - 0x4120 + 256], 0x33);
        assert!(
            regions
                .storage
                .is_some_and(|s| s.start == 0xd6000 && s.bytes[256] == 0x33)
        );

        // A high-only build needs no dummy low asset. Reject a single
        // excess byte before it could reach physical sector 0xFC.
        let high_only = format!("{main}.section .fm1_high_assets,\"a\"\n.space 0xf000, 0xbb\n");
        fs::write(&source, &high_only)?;
        self.assemble(&source, "test.o")?;
        let image = self.link_objects(&combined, None)?;
        let regions = load_regions(&image, false, &[])?;
        assert!(regions.assets.is_none());
        assert_eq!(regions.high, Some([0xbb; 0xf000].as_slice()));

        // The same ELF must also run on a device without a high resource.
        // Only the emulator needs the gap and the absent bank mapped.
        let elf = dir.join("test.elf");
        super::run(&elf, None, None, false, false, &[])?;
        let raw = fs::read(elf.with_extension("bin"))?;
        let package = fs::read(elf.with_extension("fwsc"))?;
        assert_eq!(&raw[0xed000 - 0x4120..], &[0xff; 0xf000]);
        assert_eq!(package[0x400 + 20..].len(), regions.app_flash_end());
        assert_eq!(super::fwsc::application(&package)?.1, regions.app);

        fs::write(&source, format!("{high_only}.byte 1\n"))?;
        self.assemble(&source, "test.o")?;
        self.link_objects(&combined, Some("overflow"))?;

        Ok(())
    }

    // Code in .data must stay within a direct call of flash, however little
    // .bss there is, and one static can still take all the SRAM but the stacks.
    fn sram_code(&self, main: &str) -> io::Result<()> {
        let source = self.dir.path().join("sram.s");
        // An odd-length product ID precedes the flash copy. The CRT loads
        // whole words even when the data input has only byte alignment.
        fs::write(
            self.dir.path().join("crt.x"),
            r#"ASSERT((__data_load & 3) == 0, "unaligned CRT load")"#,
        )?;
        for (bss, align, data, error) in [
            (4, 1, 0x01c4_0000, None),
            (4, 2, 0x01c4_0000, None),
            (0x40000, 4, 0x01c4_0000, None),
            (0x40004, 4, 0x01c4_0004, None),
            (0x40004, 32, 0x01c4_0020, None),
            (STATICS - 4, 4, 0x01c0_0000 + STATICS - 4, None),
            (STATICS, 4, 0, Some("overlap reserved stacks")),
        ] {
            fs::write(
                &source,
                format!(
                    r#"{main}
                    .section .fm1_product_id,"a"
                    .ascii "FM-1_00000002"
                    .data
                    .balign {align}
                    .byte 1
                    .bss
                    .space {bss}
                    "#
                ),
            )?;
            self.assemble(&source, "test.o")?;
            let flags = ["--fatal-warnings", "-Tfm1.ld", "-Tcrt.x", "startup.a"];
            let image = self.link_objects(&flags, error)?;
            if error.is_none() {
                let elf = super::ElfBytes::<super::LittleEndian>::minimal_parse(&image)
                    .map_err(super::invalid)?;
                assert_eq!(super::named_section(&elf, ".data")?.sh_addr, data);
                // NOLOAD storage below .data must not become zeros in the file.
                assert!(load_regions(&image, true, &[])?.app.len() < 4096);
            }
        }
        Ok(())
    }

    // Referencing the identity reserves exactly twelve words beyond .data,
    // even when the linker discards unused sections.
    fn loader_id(&self) -> io::Result<()> {
        const MAX_BSS: u64 = STATICS - 48;
        let source = self.dir.path().join("identity.s");
        for (bss, error) in [
            (4, None),
            (MAX_BSS, None),
            (MAX_BSS + 4, Some("overlap reserved stacks")),
        ] {
            fs::write(
                &source,
                format!(
                    ".text\n.globl main\nmain: r0 = fm1_loader_id\nr1 = buf\nrts\n\
                     .bss\nbuf: .space {bss}\n"
                ),
            )?;
            self.assemble(&source, "test.o")?;
            let plain = ["--gc-sections", "-Tfm1.ld", "startup.a"];
            let painted = [
                "--gc-sections",
                "-Tfm1.ld",
                "-Tfm1-stack-watermark.x",
                "paint-first.a",
            ];
            for flags in [plain.as_slice(), painted.as_slice()] {
                let image = self.link_objects(flags, error)?;
                if error.is_none() {
                    let elf = super::ElfBytes::<super::LittleEndian>::minimal_parse(&image)
                        .map_err(super::invalid)?;
                    let id = super::named_section(&elf, ".fm1_loader_id")?;
                    assert_eq!(id.sh_type, super::abi::SHT_NOBITS);
                    assert_eq!(id.sh_size, 48);
                    assert!(id.sh_addr >= 0x01c4_0000);
                    assert!(id.sh_addr.is_multiple_of(4));
                }
            }
        }
        Ok(())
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
    linker.xip_ram()?;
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

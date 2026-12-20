//! Build the startup archive and expose the FM-1 linker script for target firmware.

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

fn run(command: &mut Command) -> std::io::Result<()> {
    let result = command.status()?;
    assert!(result.success(), "{command:?} failed ({result})");
    Ok(())
}

fn archive(bin: &Path, out: &Path, name: &str, files: &[&str]) -> std::io::Result<()> {
    let archive = out.join(name);
    let mut ar = Command::new(bin.join("llvm-ar"));
    ar.arg("crs").arg(&archive);
    let optimize_for_size = matches!(env::var("OPT_LEVEL").as_deref(), Ok("s" | "z"));
    for file in files {
        let object = out
            .join(Path::new(file).file_name().expect("runtime file"))
            .with_extension("o");
        let mut cc = Command::new(bin.join("clang"));
        if *file == "storage.c" && env::var_os("CARGO_FEATURE_FIRMWARE_UPDATE").is_some() {
            cc.arg("-DFM1_FIRMWARE_UPDATE");
        }
        if *file == "update.c" {
            cc.arg("-include").arg(out.join("fm1-product.h"));
        }
        if optimize_for_size && file.ends_with(".c") {
            // Let the firmware linker discard unused C functions and statics.
            cc.args(["-Os", "-ffunction-sections", "-fdata-sections"]);
        } else {
            cc.arg("-O2");
        }
        run(cc
            .args(["--target=pi32v2", "-mcpu=ac791n", "-ffreestanding", "-c"])
            .arg(PathBuf::from("runtime").join(file))
            .arg("-o")
            .arg(&object))?;
        ar.arg(object);
    }
    // llvm-ar replaces named members but keeps omitted ones on incremental builds.
    if archive.try_exists()? {
        fs::remove_file(&archive)?;
    }
    run(&mut ar)
}

fn main() -> Result<(), Box<dyn core::error::Error>> {
    println!("cargo::rerun-if-changed=runtime");
    println!("cargo::rerun-if-env-changed=PI32V2_BIN");
    println!("cargo::rustc-check-cfg=cfg(fm1)");
    println!("cargo::rustc-check-cfg=cfg(kani)");
    let update = env::var_os("CARGO_FEATURE_FIRMWARE_UPDATE").is_some();
    let out = PathBuf::from(env::var_os("OUT_DIR").ok_or("Cargo did not set OUT_DIR")?);
    if update {
        println!("cargo::rerun-if-env-changed=FM1_PRODUCT_ID");
        let explicit = env::var("FM1_PRODUCT_ID").ok();
        let id = explicit.as_deref().unwrap_or("FM-1_901");
        if !id
            .strip_prefix("FM-1_")
            .is_some_and(|s| (3..=8).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_digit()))
        {
            return Err("FM1_PRODUCT_ID must be FM-1_ followed by 3 to 8 digits".into());
        }
        println!("cargo::rustc-env=FM1_PRODUCT_ID={id}");
        fs::write(
            out.join("fm1-product.h"),
            format!(
                "#define FELUCCA_ID \"{id}\"\n#define FM1_PACKAGE_ID {}\n",
                u8::from(explicit.is_some())
            ),
        )?;
    }
    if env::var("CARGO_CFG_TARGET_ARCH").as_deref() != Ok("pi32v2") {
        return Ok(());
    }
    println!("cargo::rustc-cfg=fm1");
    let bin = PathBuf::from(
        env::var_os("PI32V2_BIN").ok_or("set PI32V2_BIN to the pi32v2 LLVM bin directory")?,
    );
    if update {
        archive(&bin, &out, "libfm1_update.a", &["update.c"])?;
        println!("cargo::rustc-link-lib=static=fm1_update");
    }
    archive(
        &bin,
        &out,
        "libfm1_rt.a",
        &[
            "crt0.S",
            "loader_id.S",
            "shim.S",
            "cache_ram.S",
            "watermark.S",
        ],
    )?;
    if env::var_os("CARGO_FEATURE_BLUETOOTH").is_some() {
        archive(&bin, &out, "libfm1_ble_entry.a", &["ble_entry.S"])?;
        println!("cargo::rustc-link-lib=static=fm1_ble_entry");
    }
    if env::var_os("CARGO_FEATURE_FLASH_STORAGE").is_some() {
        archive(&bin, &out, "libfm1_storage.a", &["storage.c"])?;
        fs::copy("runtime/fm1-storage.x", out.join("fm1-storage.x"))?;
        println!("cargo::rustc-link-lib=static=fm1_storage");
    }
    if env::var_os("CARGO_FEATURE_USB_WINDOW_PROBE").is_some() {
        archive(
            &bin,
            &out,
            "libfm1_window.a",
            &["usb_window.c", "usb_window_entry.S"],
        )?;
    }
    if env::var_os("CARGO_FEATURE_CPU1_PROBE").is_some() {
        // Only references to the CPU1 bootstrap or native mailbox pull in the reset prefix.
        archive(
            &bin,
            &out,
            "libfm1_cpu1_probe.a",
            &[
                "cpu1_entry.S",
                "cpu1_probe.c",
                "cpu1_audio.c",
                "cpu1_stack.S",
                "cpu1_limits.c",
            ],
        )?;
    }
    if env::var_os("CARGO_FEATURE_CPU1_STACK_TEST").is_some() {
        archive(
            &bin,
            &out,
            "libfm1_stack_test.a",
            &["stack-test/trial.S", "stack-test/survey.c"],
        )?;
        fs::copy("runtime/stack-test/stack-test.x", out.join("stack-test.x"))?;
    }
    for script in ["fm1-cpu1-stack.x", "fm1-stack-watermark.x", "fm1-xip-ram.x"] {
        fs::copy(PathBuf::from("runtime").join(script), out.join(script))?;
    }
    fs::copy("runtime/fm1.ld", out.join("fm1.ld"))?;
    println!("cargo::rustc-link-search=native={}", out.display());
    println!("cargo::rustc-link-lib=static=fm1_rt");
    // pi32v2 implements atomic RMW operations and some arithmetic in compiler-rt.
    let result = Command::new(bin.join("clang"))
        .arg("--print-resource-dir")
        .output()?;
    assert!(result.status.success(), "clang --print-resource-dir failed");
    let resources = String::from_utf8(result.stdout)?;
    let builtins = PathBuf::from(resources.trim()).join("lib/pi32v2");
    assert!(
        builtins.join("libclang_rt.builtins.a").is_file(),
        "missing pi32v2 compiler-rt builtins in {}",
        builtins.display()
    );
    println!("cargo::rustc-link-search=native={}", builtins.display());
    println!("cargo::rustc-link-lib=static=clang_rt.builtins");
    Ok(())
}

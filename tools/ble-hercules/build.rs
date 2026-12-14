//! Only the interrupt entry points require the pi32v2 assembler.
use std::{env, path::PathBuf, process::Command};

fn run(command: &mut Command) -> std::io::Result<()> {
    let status = command.status()?;
    assert!(status.success(), "{command:?} failed ({status})");
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo::rustc-check-cfg=cfg(fm1)");
    println!("cargo::rerun-if-changed=build.rs");
    if env::var("CARGO_CFG_TARGET_ARCH").as_deref() != Ok("pi32v2") {
        return Ok(());
    }
    println!("cargo::rustc-cfg=fm1");
    println!("cargo::rerun-if-env-changed=PI32V2_BIN");
    println!("cargo::rerun-if-changed=src/entry.S");
    let bin = PathBuf::from(
        env::var_os("PI32V2_BIN").ok_or("set PI32V2_BIN to the pi32v2 LLVM bin directory")?,
    );
    let out = PathBuf::from(env::var_os("OUT_DIR").ok_or("missing OUT_DIR")?);
    let entry = out.join("entry.o");
    run(Command::new(bin.join("clang"))
        .args(["--target=pi32v2", "-mcpu=ac791n", "-c", "src/entry.S", "-o"])
        .arg(&entry))?;
    run(Command::new(bin.join("llvm-ar"))
        .arg("crs")
        .arg(out.join("libfm1_ble_entry.a"))
        .arg(entry))?;
    println!("cargo::rustc-link-search=native={}", out.display());
    println!("cargo::rustc-link-lib=static=fm1_ble_entry");
    Ok(())
}

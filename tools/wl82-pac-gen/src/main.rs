//! Regenerate the WL82 register API independently of firmware builds.

use std::{fs, path::Path, process::Command};
use svd2rust::{Config, Target, config::RustEdition};

fn main() -> Result<(), Box<dyn core::error::Error>> {
    let pac = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../wl82-pac");
    let mut config = Config::default();
    config.target = Target::None;
    config.edition = RustEdition::E2024;
    config.make_mod = true;
    config.strict = true;

    let input = fs::read_to_string(pac.join("wl82.svd"))?;
    let output = svd2rust::generate(&input, &config)?;
    let file = pac.join("src/generated.rs");
    let header = "// Generated from wl82.svd by tools/wl82-pac-gen with svd2rust 0.37.1.\n";
    fs::write(&file, format!("{header}{}", output.lib_rs))?;
    let status = Command::new("rustfmt")
        .args(["--edition", "2024"])
        .arg(file)
        .status()?;
    if !status.success() {
        return Err("rustfmt failed".into());
    }
    Ok(())
}

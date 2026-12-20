//! Regenerate the WL82 register API independently of firmware builds.

use quote::ToTokens;
use std::{fs, path::Path, process::Command};
use svd2rust::{Config, Target, config::RustEdition};
use syn::{Item, parse_quote};

// The SVD covers only part of the chip. Leave room for new handles and
// interrupt sources without breaking downstream patterns. Fail regeneration
// if svd2rust changes the shape of either declaration.
fn allow_map_growth(api: &mut syn::File) -> Result<(), &'static str> {
    let mut peripherals = None;
    let mut interrupt = None;
    for item in &mut api.items {
        match item {
            Item::Struct(s) if s.ident == "Peripherals" => peripherals = Some(s),
            Item::Mod(m) if m.ident == "interrupt" => {
                let (_, items) = m
                    .content
                    .as_mut()
                    .ok_or("expected inline interrupt module")?;
                interrupt = items.iter_mut().find_map(|item| match item {
                    Item::Enum(e) if e.ident == "Interrupt" => Some(e),
                    _ => None,
                });
            }
            _ => {}
        }
    }
    let peripherals = peripherals.ok_or("missing Peripherals struct")?;
    let interrupt = interrupt.ok_or("missing interrupt::Interrupt enum")?;
    peripherals.attrs.push(parse_quote!(#[non_exhaustive]));
    interrupt.attrs.push(parse_quote!(#[non_exhaustive]));
    Ok(())
}

fn main() -> Result<(), Box<dyn core::error::Error>> {
    let pac = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../wl82-pac");
    let mut config = Config::default();
    config.target = Target::None;
    config.edition = RustEdition::E2024;
    config.make_mod = true;
    config.raw_access = true;
    config.skip_crate_attributes = true;
    config.strict = true;

    let input = fs::read_to_string(pac.join("wl82.svd"))?;
    let output = svd2rust::generate(&input, &config)?;
    let mut api = syn::parse_file(&output.lib_rs)?;
    allow_map_growth(&mut api)?;
    let file = pac.join("src/generated.rs");
    let header =
        "// Generated from wl82.svd by tools/wl82-pac-gen with fm1-rust/svd2rust (raw access).\n";
    fs::write(&file, format!("{header}{}", api.into_token_stream()))?;
    let status = Command::new("rustfmt")
        .args(["--edition", "2024"])
        .arg(file)
        .status()?;
    if !status.success() {
        return Err("rustfmt failed".into());
    }
    Ok(())
}

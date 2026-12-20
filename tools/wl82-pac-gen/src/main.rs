//! Regenerate the WL82 register API independently of firmware builds.

mod layout;

use quote::ToTokens;
use std::{collections::BTreeMap, fs, path::Path, process::Command};
use svd2rust::{Config, Target, config::RustEdition};
use syn::{ImplItem, Item, Type, parse_quote};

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

// WL82 has its own atomic claim. Retain the generated handle initializer,
// but discard the critical-section implementation and its non-atomic flag.
// The link guard and both public acquisition paths live in wl82-pac/src/lib.rs.
fn use_atomic_claim(api: &mut syn::File) -> Result<(), &'static str> {
    let mut flag = false;
    let mut constructor = false;
    for item in &mut api.items {
        match item {
            Item::Static(s) if s.ident == "DEVICE_PERIPHERALS" => {
                if flag {
                    return Err("duplicate DEVICE_PERIPHERALS");
                }
                flag = true;
                *item = Item::Verbatim(Default::default());
            }
            Item::Impl(block)
                if block.trait_.is_none()
                    && matches!(&*block.self_ty, Type::Path(t) if t.path.is_ident("Peripherals")) =>
            {
                let [ImplItem::Fn(take), ImplItem::Fn(steal)] = &block.items[..] else {
                    return Err("unexpected Peripherals API");
                };
                if constructor || take.sig.ident != "take" || steal.sig.ident != "steal" {
                    return Err("unexpected Peripherals methods");
                }
                let [update, syn::Stmt::Expr(syn::Expr::Struct(init), None)] =
                    &steal.block.stmts[..]
                else {
                    return Err("expected a flag update and a Peripherals initializer");
                };
                // Discard only the known flag update. If the fork adds any
                // other initialization, stop and review the change.
                let expected: syn::Stmt = parse_quote!(unsafe { DEVICE_PERIPHERALS = true });
                if *update != expected || !init.path.is_ident("Peripherals") {
                    return Err("unexpected Peripherals::steal implementation");
                }
                *item = parse_quote! {
                    impl Peripherals {
                        /// # Safety
                        ///
                        /// The caller must record the claim before construction and exclude
                        /// competing use for the lifetime of every handle.
                        #[inline]
                        pub(super) unsafe fn new_unchecked() -> Self {
                            #init
                        }
                    }
                };
                constructor = true;
            }
            _ => {}
        }
    }
    if !flag || !constructor {
        return Err("missing generated peripheral claim");
    }
    Ok(())
}

// Field constraints describe encodings. They cannot establish that the
// peripheral is idle or owns the memory a write may cause it to access.
// Enforce the contract at the store, including implicit writeback after
// a closure. Keep this policy local to WL82 and independent of the SVD.
fn require_unsafe_writes(api: &mut syn::File) -> Result<(), String> {
    let mut stores = BTreeMap::from([
        ("reset", "Write the reset value."),
        (
            "write",
            "Start from the reset value, write, and return the bits written.",
        ),
        (
            "from_write",
            "Start from the reset value, write, and return the closure result.",
        ),
        (
            "write_with_zero",
            "Start from zero, write, and return the bits written.",
        ),
        (
            "from_write_with_zero",
            "Start from zero, write, and return the closure result.",
        ),
        (
            "modify",
            "Read, modify, and write the register. Return the bits written.",
        ),
        (
            "from_modify",
            "Read, modify, and write the register. Return the closure result.",
        ),
    ]);
    let items = api
        .items
        .iter_mut()
        .find_map(|item| match item {
            Item::Mod(m) if m.ident == "generic" => m.content.as_mut().map(|(_, items)| items),
            _ => None,
        })
        .ok_or("expected inline generic module")?;

    for item in items {
        let Item::Impl(block) = item else { continue };
        let Type::Path(ty) = &*block.self_ty else {
            continue;
        };
        if block.trait_.is_some() || !ty.path.segments.last().is_some_and(|s| s.ident == "Reg") {
            continue;
        }
        for item in &mut block.items {
            let ImplItem::Fn(method) = item else { continue };
            let name = method.sig.ident.to_string();
            match name.as_str() {
                "read" | "prepare" | "as_ptr" => continue,
                "from_ptr" if method.sig.unsafety.is_some() => continue,
                _ => {}
            }
            let summary = stores
                .remove(name.as_str())
                .ok_or_else(|| format!("review unexpected Reg::{name} before regenerating"))?;
            method.sig.unsafety = Some(parse_quote!(unsafe));
            // Replace upstream examples that show safe calls to these methods.
            method.attrs.retain(|a| !a.path().is_ident("doc"));
            for line in [
                summary,
                "",
                "# Safety",
                "",
                "Exclude conflicting access throughout the operation. Check any read",
                "side effects and the entire value written, including unchanged or",
                "zeroed bits, against the device state. For DMA, keep the full transfer",
                "range valid, aligned, and free of conflicting accesses until the",
                "hardware has stopped accessing it.",
            ] {
                method.attrs.push(parse_quote!(#[doc = #line]));
            }
        }
    }
    if !stores.is_empty() {
        return Err(format!("missing Reg methods: {:?}", stores.keys()));
    }
    Ok(())
}

fn config() -> Config {
    let mut config = Config::default();
    config.target = Target::None;
    config.edition = RustEdition::E2024;
    config.make_mod = true;
    config.raw_access = true;
    config.skip_crate_attributes = true;
    config.strict = true;
    config
}

fn main() -> Result<(), Box<dyn core::error::Error>> {
    let pac = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../wl82-pac");
    let config = config();
    let input = fs::read_to_string(pac.join("wl82.svd"))?;
    layout::validate(&input, &config)?;
    let output = svd2rust::generate(&input, &config)?;
    let mut api = syn::parse_file(&output.lib_rs)?;
    allow_map_growth(&mut api)?;
    use_atomic_claim(&mut api)?;
    require_unsafe_writes(&mut api)?;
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

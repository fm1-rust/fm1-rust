//! Enable the FM-1 interrupt symbols and SRAM sections only on pi32v2.

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rustc-check-cfg=cfg(fm1)");
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("pi32v2") {
        println!("cargo::rustc-cfg=fm1");
    }
}

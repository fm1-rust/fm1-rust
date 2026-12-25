//! Select the instruction on pi32v2 and `libm` elsewhere.

fn main() {
    println!("cargo::rustc-check-cfg=cfg(copex)");
    println!("cargo::rerun-if-changed=build.rs");
    // Stock compilers do not know this architecture, so cfg(target_arch) would
    // trigger unexpected_cfgs on the host.
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("pi32v2") {
        println!("cargo::rustc-cfg=copex");
    }
}

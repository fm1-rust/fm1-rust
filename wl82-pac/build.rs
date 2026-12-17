//! Teach host compilers about the custom target and the generator's unused cfg.

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rustc-check-cfg=cfg(target_arch, values(\"pi32v2\"))");
    println!("cargo::rustc-check-cfg=cfg(feature, values(\"critical-section\"))");
}

//! Let stock host compilers check the names used by the pi32v2 toolchain.

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!(r#"cargo::rustc-check-cfg=cfg(target_arch, values("pi32v2"))"#);
    println!(r#"cargo::rustc-check-cfg=cfg(target_feature, values("copex"))"#);
    println!("cargo::rustc-check-cfg=cfg(pi32v2_legacy_copex)");
    println!("cargo::rustc-check-cfg=cfg(pi32v2_dsp)");
}

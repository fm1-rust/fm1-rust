//! Declare the custom target and the verification configuration to host rustc.

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rustc-check-cfg=cfg(target_arch, values(\"pi32v2\"))");
    println!("cargo::rustc-check-cfg=cfg(kani)");
}

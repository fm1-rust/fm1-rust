//! Teach host compilers about the custom target.

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rustc-check-cfg=cfg(target_arch, values(\"pi32v2\"))");
}

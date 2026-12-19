fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rustc-check-cfg=cfg(ui_html)");
    println!("cargo:rustc-check-cfg=cfg(ui_native)");
}

fn main() {
    println!("cargo:rerun-if-changed=icon.ico");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=ui");
    println!("cargo:rustc-check-cfg=cfg(ui_html)");
    println!("cargo:rustc-check-cfg=cfg(ui_native)");
    if std::path::Path::new("ui/index.html").is_file() {
        println!("cargo:rustc-cfg=ui_html");
    } else {
        println!("cargo:rustc-cfg=ui_native");
        println!("cargo:warning=ui/index.html not found: building the native (egui) interface");
    }
    #[cfg(windows)]
    {
        let icon = std::path::Path::new("icon.ico");
        if icon.is_file() {
            let abs = std::fs::canonicalize(icon).unwrap_or_else(|_| icon.to_path_buf());
            let abs = abs.to_string_lossy().replace(r"\\?\", "").replace('\\', "/");
            let out = std::env::var("OUT_DIR").unwrap_or_else(|_| ".".into());
            let rc = std::path::Path::new(&out).join("app.rc");
            if std::fs::write(&rc, format!("1 ICON \"{abs}\"\n")).is_ok() {
                let _ = embed_resource::compile(&rc, embed_resource::NONE);
            }
        }
    }
}

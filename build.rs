//! Build steps: bundle every cleaners/*.toml file, and on Windows embed the icon, version info and manifest.

fn main() {
    let mut files: Vec<_> = std::fs::read_dir("cleaners")
        .expect("cleaners folder")
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "toml"))
        .collect();
    files.sort();
    let list: Vec<String> = files
        .iter()
        .map(|p| {
            format!(
                "include_str!({:?})",
                std::fs::canonicalize(p).unwrap().display().to_string()
            )
        })
        .collect();
    let out = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("cleaners.rs");
    std::fs::write(
        out,
        format!("const CLEANERS: &[&str] = &[{}];\n", list.join(", ")),
    )
    .unwrap();
    println!("cargo:rerun-if-changed=cleaners");
    println!("cargo:rerun-if-changed=assets");

    // The target, not the build machine, decides (CARGO_CFG_TARGET_OS).
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/scour.ico");
        res.set("ProductName", "Scour");
        res.set("FileDescription", "Scour PC cleaner");
        res.set("CompanyName", "Scour contributors");
        res.set("LegalCopyright", "MIT License");
        res.set_manifest_file("assets/scour.manifest");
        res.set("ProductVersion", env!("CARGO_PKG_VERSION"));
        res.compile()
            .expect("embedding the icon and version info failed");
    }
}

//! The demo program needs the same Windows manifest as the browser: without the Windows 10 entry,
//! Chromium's graphics process stops.

fn main() {
    println!("cargo::rerun-if-changed=demo/demo.manifest");
    let manifest = std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("demo").join("demo.manifest");
    println!("cargo::rustc-link-arg-bins=/MANIFEST:EMBED");
    println!("cargo::rustc-link-arg-bins=/MANIFESTINPUT:{}", manifest.display());
}

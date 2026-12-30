//! Embeds the Windows resources of Thoren Browser: icon, version information and a manifest
//! (per-monitor DPI awareness, normal user rights: the browser never runs as administrator).

use std::path::{Path, PathBuf};

fn main() {
    // Setup runs from the Downloads folder: every DLL it needs comes from Windows' own folder,
    // never from one planted next to it (the flag acts before any of our code runs).
    println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
    let config = slint_build::CompilerConfiguration::new().with_style("fluent-dark".into());
    slint_build::compile_with_config("ui/browser.slint", config).expect("Slint UI failed to compile");

    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("..").join("..");
    let icon = root.join("assets").join("thoren.ico").canonicalize().expect("assets/thoren.ico is missing");
    let version = std::env::var("CARGO_PKG_VERSION").unwrap();
    let parts: Vec<u32> = version.split('.').map(|p| p.parse().unwrap_or(0)).chain(std::iter::repeat(0)).take(4).collect();
    let comma = parts.iter().map(|p| p.to_string()).collect::<Vec<_>>().join(",");

    let manifest = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity version="{version}.0" processorArchitecture="*" name="Thoren.Browser.Setup" type="win32"/>
  <description>Thoren Browser Setup</description>
  <dependency>
    <dependentAssembly>
      <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
    </dependentAssembly>
  </dependency>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application>
      <supportedOS Id="{{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}}"/>
    </application>
  </compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
    </windowsSettings>
  </application>
</assembly>
"#
    );
    let manifest_path = out.join("setup.manifest");
    std::fs::write(&manifest_path, manifest).unwrap();

    let esc = |p: &PathBuf| p.display().to_string().replace(r"\\?\", "").replace('\\', "\\\\");
    let rc = format!(
        r#"#pragma code_page(65001)
1 ICON "{icon}"
1 24 "{manifest}"
1 VERSIONINFO
FILEVERSION {comma}
PRODUCTVERSION {comma}
FILEOS 0x40004
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "CompanyName", "Kurt Eronn Martin"
      VALUE "FileDescription", "Thoren Browser Setup"
      VALUE "FileVersion", "{version}"
      VALUE "InternalName", "thoren-browser-setup"
      VALUE "LegalCopyright", "Copyright (C) Kurt Eronn Martin"
      VALUE "OriginalFilename", "ThorenBrowserSetup.exe"
      VALUE "ProductName", "Thoren Browser Setup"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#,
        icon = esc(&icon),
        manifest = esc(&manifest_path),
    );
    let rc_path = out.join("setup.rc");
    std::fs::write(&rc_path, rc).unwrap();
    embed_resource::compile(&rc_path, embed_resource::NONE).manifest_required().unwrap();

    // What the installer carries: the browser and its uninstaller.
    // The installer carries the browser, so it shows the browser's version.
    let updates = root.join("crates").join("thoren-browser").join("src").join("updates.rs");
    let text = std::fs::read_to_string(&updates).expect("the browser's updates.rs is missing");
    let shown = text.split("pub const VERSION: &str = \"").nth(1).and_then(|t| t.split('"').next()).expect("no VERSION in updates.rs");
    println!("cargo:rustc-env=THOREN_VERSION={shown}");
    println!("cargo:rerun-if-changed={}", updates.display());
    // For the small setup program: where to download the browser and what the file must be
    // (package.ps1 sets both). Empty for the full installer, which carries it.
    for name in ["THOREN_PAYLOAD_URL", "THOREN_PAYLOAD_SHA256"] {
        println!("cargo:rustc-env={name}={}", std::env::var(name).unwrap_or_default());
        println!("cargo:rerun-if-env-changed={name}");
    }
    // How many megabytes the installed browser takes, for the wizard (package.ps1 measures it).
    let size = std::env::var("THOREN_SIZE_MB").ok().and_then(|s| s.parse::<u64>().ok()).unwrap_or(450);
    println!("cargo:rustc-env=THOREN_SIZE_MB={size}");
    println!("cargo:rerun-if-env-changed=THOREN_SIZE_MB");

    println!("cargo::rustc-check-cfg=cfg(has_uninstaller)");
    let profile = std::env::var("PROFILE").unwrap_or_else(|_| "debug".into());
    let clean = |p: PathBuf| p.canonicalize().unwrap_or(p).display().to_string().replace(r"\\?\", "");
    // Beside this build's own programs, whatever folder cargo builds into (the Edge edition has its
    // own). OUT_DIR is somewhere under <that folder>/<profile>/build, how deep depends on cargo.
    let built = out.ancestors().find(|a| a.file_name().is_some_and(|n| n == "build")).and_then(Path::parent);
    let uninstaller = built.map_or_else(|| root.join("target").join(&profile), Path::to_path_buf).join("thoren-browser-uninstall.exe");
    if uninstaller.is_file() {
        println!("cargo:rustc-cfg=has_uninstaller");
        println!("cargo:rustc-env=THOREN_UNINSTALL_BIN={}", clean(uninstaller.clone()));
    }
    println!("cargo:rerun-if-changed={}", uninstaller.display());
    println!("cargo:rerun-if-env-changed=PROFILE");
    println!("cargo:rerun-if-changed=ui");
    println!("cargo:rerun-if-changed=../../assets/thoren.ico");
}

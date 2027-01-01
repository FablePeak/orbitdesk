//! Three jobs:
//!
//! - Lets the program start on a Windows without Media Foundation.
//! - Sets the product name, description and version in the Windows .exe, so
//!   Explorer, the installer and code signing show "Orbitdesk" and the right
//!   version.
//! - Gathers `locales/*.json` into the one object nsh reads translations
//!   from.

use std::fmt::Write as _;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    locales();
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        windows_resource();
        if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
            media_foundation_when_called();
        }
    }
}

/// Windows Server and the N editions have no Media Foundation, and a program
/// that names it at start doesn't run there. Only the cameras use it (View
/// camera), and camera.rs looks for it before they do.
fn media_foundation_when_called() {
    for library in ["mf", "mfplat", "mfreadwrite"] {
        println!("cargo:rustc-link-arg-bins=/DELAYLOAD:{library}.dll");
    }
    println!("cargo:rustc-link-arg-bins=delayimp.lib");
}

/// `{"<language>": {"<key>": "<text>"}}`, from the files in `locales/`.
fn locales() {
    println!("cargo:rerun-if-changed=locales");
    let mut files: Vec<_> = std::fs::read_dir("locales").expect("locales/").map(|e| e.expect("locales/").path()).collect();
    files.retain(|p| p.extension().is_some_and(|x| x == "json"));
    files.sort();
    let mut out = String::from("{");
    for (i, path) in files.iter().enumerate() {
        let code = path.file_stem().and_then(|s| s.to_str()).expect("a language code");
        let texts = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let comma = if i == 0 { "" } else { "," };
        write!(out, "{comma}{code:?}:{}", texts.trim()).unwrap();
    }
    out.push('}');
    let dir = std::env::var("OUT_DIR").unwrap();
    std::fs::write(format!("{dir}/translations.json"), out).unwrap();
}

fn windows_resource() {
    let version = std::env::var("CARGO_PKG_VERSION").unwrap();
    let mut res = winresource::WindowsResource::new();
    res.set("ProductName", "Orbitdesk")
        .set("FileDescription", "Orbitdesk remote desktop")
        .set("InternalName", "orbitdesk")
        .set("OriginalFilename", "orbitdesk.exe")
        .set("CompanyName", "Orbitdesk contributors")
        .set("LegalCopyright", "MIT License, Orbitdesk contributors")
        .set("ProductVersion", &version)
        .set("FileVersion", &version);
    if let Err(e) = res.compile() {
        panic!("could not add the Windows version resource: {e}");
    }
}

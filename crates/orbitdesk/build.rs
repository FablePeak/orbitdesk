//! Three jobs:
//!
//! - Draws the Material Symbols listed in assets/symbols.txt to SVG (Rounded,
//!   outline and filled), so the app carries about 280 small SVGs and not the
//!   15 MB variable font they come from.
//! - Sets the product name, description and version in the Windows .exe, so
//!   Explorer, the installer and code signing show "Orbitdesk" and the right
//!   version.
//! - Gathers `locales/*.json` into the one object nsh reads translations
//!   from.

use std::fmt::Write as _;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    symbols();
    locales();
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        windows_resource();
    }
}

fn symbols() {
    use gpui_material_symbols::{Style, Symbol};
    println!("cargo:rerun-if-changed=assets/symbols.txt");
    let list = std::fs::read_to_string("assets/symbols.txt").expect("assets/symbols.txt");
    let mut out: Vec<(String, String)> = Vec::new();
    for name in list.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let symbol = Symbol::named(name).unwrap_or_else(|| panic!("assets/symbols.txt: no Material Symbol named {name}"));
        for filled in [false, true] {
            let icon = symbol.icon().style(Style::Rounded).filled(filled);
            let svg = icon.to_svg().unwrap_or_else(|e| panic!("{name}: {e}"));
            out.push((icon.asset_path(), svg));
        }
    }
    out.sort();
    out.dedup_by(|a, b| a.0 == b.0);
    let mut rs = String::from("/// Asset path to SVG, sorted by path. Made by build.rs.\npub static RENDERED: &[(&str, &str)] = &[\n");
    for (path, svg) in &out {
        writeln!(rs, "    ({path:?}, {svg:?}),").unwrap();
    }
    rs.push_str("];\n");
    let dir = std::env::var("OUT_DIR").unwrap();
    std::fs::write(format!("{dir}/symbols.rs"), rs).unwrap();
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

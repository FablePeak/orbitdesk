//! A custom client's name and logo (from a signed provisioning file), read
//! once when the app starts. Its accent color is the theme's ([`crate::ui::theme`]).

use std::sync::OnceLock;

use base64::{Engine, engine::general_purpose::STANDARD};
use nsh_core::element::ImageSrc;
use orbitdesk_proto::config::ProvisionConfig;

const APP: &str = "Orbitdesk";

#[derive(Default)]
struct Brand {
    name: Option<String>,
    /// The logo as a `data:` address.
    logo: Option<String>,
}

static BRAND: OnceLock<Brand> = OnceLock::new();

pub fn init(provision: &ProvisionConfig) {
    BRAND.get_or_init(|| read(provision));
}

fn read(provision: &ProvisionConfig) -> Brand {
    Brand {
        name: provision.app_name.as_deref().map(str::trim).filter(|n| !n.is_empty() && *n != APP).map(str::to_string),
        logo: provision.logo_png.as_deref().and_then(logo_address),
    }
}

/// Only a PNG is shown: anything else in that field is left alone.
fn logo_address(base64: &str) -> Option<String> {
    let bytes = STANDARD.decode(base64.trim()).ok()?;
    bytes.starts_with(b"\x89PNG").then(|| format!("data:image/png;base64,{}", STANDARD.encode(bytes)))
}

/// The app's name: the organization's, or Orbitdesk.
pub fn name() -> String {
    custom_name().unwrap_or_else(|| APP.to_string())
}

/// The organization's own name, when it has one.
pub fn custom_name() -> Option<String> {
    BRAND.get().and_then(|b| b.name.clone())
}

/// The organization's logo, when it has one.
pub fn logo() -> Option<ImageSrc> {
    BRAND.get().and_then(|b| b.logo.clone()).map(ImageSrc::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_and_a_png_are_taken_and_the_rest_is_not() {
        let brand = read(&ProvisionConfig {
            app_name: Some("  Acme ".into()),
            logo_png: Some(STANDARD.encode(b"\x89PNG\r\n\x1a\n")),
            ..Default::default()
        });
        assert_eq!(brand.name.as_deref(), Some("Acme"));
        assert!(brand.logo.is_some_and(|l| l.starts_with("data:image/png;base64,")));
        let plain = read(&ProvisionConfig {
            app_name: Some("Orbitdesk".into()),
            logo_png: Some(STANDARD.encode(b"GIF89a")),
            ..Default::default()
        });
        assert!(plain.name.is_none() && plain.logo.is_none());
    }
}

//! The app's theme: the tokens of `docs/design/DESIGN.md` over nsh's
//! (`theme.json`), and readers for the ones nsh has no field for.

use nsh_base::{theme, Theme};
use nsh_core::Color;
use nsh_core::color::{hsla, rgb};
use nsh_core::element::{AdaptiveColor, Root};

const THEME: &str = include_str!("theme.json");

/// Renders `root` with the app's tokens; `accent` (`#rrggbb`) is an
/// organization's color, in place of the app's own.
pub fn install(root: Root, accent: Option<&str>) -> Root {
    let theme = Theme::from_json(&accented(accent)).expect("the app's theme parses");
    root.tokens(theme.into_tokens())
}

fn accented(accent: Option<&str>) -> String {
    let Some(accent) = accent.and_then(hex) else { return THEME.to_string() };
    let mut theme: serde_json::Value = serde_json::from_str(THEME).expect("the app's theme is JSON");
    // The text on the color: whichever of the two is easier to read.
    let ink = if luminance(accent) > 0.179 { 0x101010 } else { 0xffffff };
    let edge = mix(accent, 0x000000, 0.23);
    let highlight = mix(accent, 0xffffff, 0.45);
    for (mode, tick) in [("light", edge), ("dark", mix(accent, 0xffffff, 0.25))] {
        for (name, color) in [
            ("primary", accent),
            ("primary-foreground", ink),
            ("ring", accent),
            ("primary-edge", edge),
            ("primary-highlight", highlight),
            ("tick", tick),
        ] {
            theme["cssVars"][mode][name] = format!("#{color:06x}").into();
        }
    }
    theme.to_string()
}

fn hex(color: &str) -> Option<u32> {
    let digits = color.trim().trim_start_matches('#');
    (digits.len() == 6 && digits.bytes().all(|b| b.is_ascii_hexdigit())).then(|| u32::from_str_radix(digits, 16).ok())?
}

/// Relative luminance, as contrast ratios are measured.
fn luminance(color: u32) -> f32 {
    let part = |shift: u32| {
        let c = ((color >> shift) & 0xff) as f32 / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * part(16) + 0.7152 * part(8) + 0.0722 * part(0)
}

/// `color` with `share` of `other` in it.
fn mix(color: u32, other: u32, share: f32) -> u32 {
    [16, 8, 0].into_iter().fold(0, |mixed, shift| {
        let (a, b) = (((color >> shift) & 0xff) as f32, ((other >> shift) & 0xff) as f32);
        mixed | ((a + (b - a) * share).round() as u32) << shift
    })
}

/// A color of the theme by name. A missing one shows as the text color, so it
/// is seen; `tests` below keeps that from happening.
fn named(name: &str) -> AdaptiveColor {
    let theme = theme();
    theme.color(name).unwrap_or(theme.foreground)
}

macro_rules! colors {
    ($($(#[$doc:meta])* $f:ident = $name:literal,)*) => {
        $($(#[$doc])* pub fn $f() -> AdaptiveColor { named($name) })*

        #[cfg(test)]
        const NAMES: &[&str] = &[$($name),*];
    };
}

colors! {
    /// Behind everything: the plate stands on it.
    stage = "stage",
    /// The top of the plate the computers stand on.
    plate = "plate",
    /// Text on [`stage`] and [`rail`].
    stage_foreground = "stage-foreground",
    /// Quieter text on [`stage`] and [`rail`].
    stage_muted = "stage-muted",
    /// The navigation rail and the segmented controls on the stage.
    rail = "rail",
    /// The sliding background of the rail's chosen item.
    rail_selected = "rail-selected",
    /// Over the plate while a card asks for something.
    veil = "veil",
    /// The primary button's lower edge, which it sinks onto.
    primary_edge = "primary-edge",
    /// The light line along the primary button's top.
    primary_highlight = "primary-highlight",
    /// Online, connected, done.
    success = "success",
    /// [`success`] on the stage, which is dark in both appearances.
    stage_success = "stage-success",
    /// The mark of the current choice in a popup.
    tick = "tick",
    /// Around another computer's screen, which is shown as it is.
    screen = "screen",
    /// A scroll bar over that screen, and its knob.
    screen_track = "screen-track",
    screen_thumb = "screen-thumb",
    /// The other computer's mouse pointer and its outline.
    pointer = "pointer",
    pointer_edge = "pointer-edge",
}

/// What shadows and the cover behind a dialog are made of: the stage's dark,
/// see-through, the same in both appearances.
pub fn shade(alpha: u8) -> Color {
    Color::rgba(0, 20, 26, alpha)
}

/// The small screen standing for a computer in the list: its own hue (in
/// degrees), greyed while it is offline.
pub fn computer(hue: u32, online: bool) -> AdaptiveColor {
    let (saturation, lightness) = if online { (0.62, 0.62) } else { (0.08, 0.55) };
    AdaptiveColor::from(hsla(hue as f32 / 360.0, saturation, lightness, 1.0))
}

// A terminal is dark in both appearances, as the programs in it expect, and
// its sixteen colors are the usual ones.
const TERMINAL: u32 = 0x161616;
const TERMINAL_TEXT: u32 = 0xe6e6e6;
const ANSI: [u32; 16] = [
    0x1e1e1e, 0xe05561, 0x8cc265, 0xd18f52, 0x4aa5f0, 0xc162de, 0x42b3c2, 0xd7dae0, 0x5c6370, 0xff616e, 0xa5e075, 0xf0a45d,
    0x4dc4ff, 0xde73ff, 0x4cd1e0, 0xffffff,
];

pub fn terminal_background() -> AdaptiveColor {
    rgb(TERMINAL).into()
}

pub fn terminal_foreground() -> AdaptiveColor {
    rgb(TERMINAL_TEXT).into()
}

/// A color a program in the terminal asked for; `None` for the default.
pub fn terminal_color(color: vt100::Color) -> Option<AdaptiveColor> {
    xterm(color).map(|value| rgb(value).into())
}

/// The 256 colors of xterm, and any color as it is.
fn xterm(color: vt100::Color) -> Option<u32> {
    Some(match color {
        vt100::Color::Default => return None,
        vt100::Color::Rgb(r, g, b) => (r as u32) << 16 | (g as u32) << 8 | b as u32,
        vt100::Color::Idx(i) if i < 16 => ANSI[i as usize],
        vt100::Color::Idx(i) if i < 232 => {
            let i = i as u32 - 16;
            let level = |n: u32| if n == 0 { 0 } else { 55 + n * 40 };
            level(i / 36) << 16 | level(i / 6 % 6) << 8 | level(i % 6)
        }
        vt100::Color::Idx(i) => {
            let gray = 8 + (i as u32 - 232) * 10;
            gray << 16 | gray << 8 | gray
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xterm_colors_are_the_usual_ones() {
        assert_eq!(xterm(vt100::Color::Default), None);
        assert_eq!(xterm(vt100::Color::Idx(1)), Some(0xe05561));
        assert_eq!(xterm(vt100::Color::Idx(16)), Some(0));
        assert_eq!(xterm(vt100::Color::Idx(231)), Some(0xffffff));
        assert_eq!(xterm(vt100::Color::Idx(232)), Some(0x080808));
        assert_eq!(xterm(vt100::Color::Rgb(1, 2, 3)), Some(0x010203));
    }

    #[test]
    fn an_organization_color_replaces_the_coral() {
        let (theme, ignored) = Theme::from_json_lenient(&accented(Some("#1d4ed8"))).unwrap();
        assert!(ignored.is_empty(), "not read: {ignored:?}");
        assert_eq!(theme.color("primary"), Some(AdaptiveColor::from(rgb(0x1d4ed8))));
        assert_eq!(theme.color("primary-foreground"), Some(AdaptiveColor::from(rgb(0xffffff))));
        assert_eq!(accented(Some("coral")), THEME);
        assert_eq!(accented(None), THEME);
    }

    #[test]
    fn the_status_dot_is_seen_on_the_stage() {
        let theme: serde_json::Value = serde_json::from_str(THEME).unwrap();
        for look in ["light", "dark"] {
            let shade = |name: &str| luminance(hex(theme["cssVars"][look][name].as_str().unwrap()).unwrap());
            for dot in ["stage-success", "stage-muted"] {
                let (a, b) = (shade(dot), shade("stage"));
                let ratio = (a.max(b) + 0.05) / (a.min(b) + 0.05);
                assert!(ratio >= 3.0, "{look} {dot}: {ratio:.2} to 1");
            }
        }
    }

    #[test]
    fn the_theme_is_whole() {
        let (theme, ignored) = Theme::from_json_lenient(THEME).unwrap();
        assert!(ignored.is_empty(), "not read: {ignored:?}");
        for name in NAMES {
            assert!(theme.color(name).is_some(), "the theme has no {name}");
        }
    }
}

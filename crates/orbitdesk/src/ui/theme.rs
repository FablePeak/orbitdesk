//! The app's theme: the tokens of `docs/design/DESIGN.md` over nsh's
//! (`theme.json`), and readers for the ones nsh has no field for.

use nsh_base::{theme, Theme};
use nsh_core::color::rgb;
use nsh_core::element::{AdaptiveColor, Root};

const THEME: &str = include_str!("theme.json");

/// Renders `root` with the app's tokens.
pub fn install(root: Root) -> Root {
    let theme = Theme::from_json(THEME).expect("the app's theme parses");
    root.tokens(theme.into_tokens())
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
    /// The primary button's lower edge, which it sinks onto.
    primary_edge = "primary-edge",
    /// The light line along the primary button's top.
    primary_highlight = "primary-highlight",
    /// Online, connected, done.
    success = "success",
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
    fn the_theme_is_whole() {
        let (theme, ignored) = Theme::from_json_lenient(THEME).unwrap();
        assert!(ignored.is_empty(), "not read: {ignored:?}");
        for name in NAMES {
            assert!(theme.color(name).is_some(), "the theme has no {name}");
        }
    }
}

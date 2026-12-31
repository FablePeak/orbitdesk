//! The app's theme: the tokens of `docs/design/DESIGN.md` over nsh's
//! (`theme.json`), and readers for the ones nsh has no field for.

use nsh_base::{theme, Theme};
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_theme_is_whole() {
        let (theme, ignored) = Theme::from_json_lenient(THEME).unwrap();
        assert!(ignored.is_empty(), "not read: {ignored:?}");
        for name in NAMES {
            assert!(theme.color(name).is_some(), "the theme has no {name}");
        }
    }
}

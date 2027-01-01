//! The hint under an icon-only control, on hover and keyboard focus.

use nsh_base::{theme, tooltip};
use nsh_core::element::ComponentBuilder;
use nsh_core::prelude::*;

use super::{Eased, drop_shadow, motion, radius};

/// `control` with `words` to say what it does.
pub fn tip<E: ComponentBuilder>(control: E, words: impl Fn() -> SharedString + 'static) -> E {
    control.tooltip(
        tooltip()
            .px(px(10.0))
            .py(px(6.0))
            .rounded(px(radius::INNER))
            .bg(move || theme().foreground)
            .text_color(move || theme().card)
            .text_size(px(13.0))
            .shadow(drop_shadow())
            .transition_all()
            .eased(motion::INSTANT)
            .starting_style(|s| s.opacity(0.0))
            .ending_style(|s| s.opacity(0.0))
            .child(text(words)),
    )
}

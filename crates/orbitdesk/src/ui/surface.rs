//! The panels content sits on, and the small things on them.

use nsh_base::theme;
use nsh_core::prelude::*;

use super::{radius, theme as tokens};

/// The shadow under a panel or popup.
pub fn drop_shadow() -> [BoxShadow; 2] {
    let layer = |offset: f32, blur: f32, alpha: u8| BoxShadow {
        offset_x: px(0.0),
        offset_y: px(offset),
        blur: px(blur),
        spread: px(0.0),
        color: tokens::shade(alpha),
        inset: false,
    };
    [layer(18.0, 40.0, 87), layer(3.0, 8.0, 56)]
}

/// A panel: what everything read or typed is on.
pub fn panel() -> View {
    view()
        .flex_col()
        .p_5()
        .gap_3()
        .rounded(px(radius::PANEL))
        .bg(move || theme().card)
        .text_color(move || theme().card_foreground)
        .shadow(drop_shadow())
}

/// A panel's heading.
pub fn title(words: impl IntoReactive<SharedString>) -> Text {
    text(words).text_size(px(22.0)).font_weight(FontWeight::BOLD)
}

/// The round badge over a card's heading that says what the card is for.
pub fn badge(glyph: impl IntoElement) -> View {
    view()
        .size(px(56.0))
        .flex_none()
        .self_center()
        .items_center()
        .justify_center()
        .rounded(px(radius::PANEL))
        .bg(move || theme().primary.opacity(0.16))
        .text_color(move || theme().primary)
        .child(glyph)
}

/// A rule with a word in it, between two ways of doing one thing.
pub fn or_rule(words: impl IntoReactive<SharedString>) -> View {
    view()
        .flex_row()
        .items_center()
        .gap_3()
        .child(separator().flex_1())
        .child(note(words))
        .child(separator().flex_1())
}

/// A heading inside a panel.
pub fn subtitle(words: impl IntoReactive<SharedString>) -> Text {
    text(words).text_size(px(17.0)).font_weight(FontWeight::SEMIBOLD)
}

/// A hint or a caption.
pub fn note(words: impl IntoReactive<SharedString>) -> Text {
    text(words).text_size(px(13.0)).text_color(move || theme().muted_foreground)
}

/// A dot that says online (filled with `success`) or not.
pub fn dot(online: impl Fn() -> bool + 'static) -> View {
    spot().bg(move || if online() { tokens::success() } else { theme().muted_foreground.opacity(0.6) })
}

/// The same on the stage, where a card's colors would be lost.
pub fn stage_dot(online: impl Fn() -> bool + 'static) -> View {
    spot().bg(move || if online() { tokens::stage_success() } else { tokens::stage_muted() })
}

fn spot() -> View {
    view().size(px(9.0)).flex_none().rounded_full()
}

/// A hairline between groups.
pub fn separator() -> View {
    view().h(px(1.0)).flex_none().bg(move || theme().border)
}

//! Text fields: 48 high, the label above, one error line below.

use nsh_base::{Input, input, theme};
use nsh_core::prelude::*;

use super::{Eased, motion, radius};

/// The box to type in, bound to `value`.
pub fn text_box(value: Signal<String>) -> Input {
    input()
        .value(move || value.get())
        .on_change(move |typed: &str| value.set(typed.to_owned()))
        .placeholder_color(|| color(theme().muted_foreground))
        .caret_color(|| color(theme().primary))
        .h(px(48.0))
        .px(px(14.0))
        .text_size(px(16.0))
        .rounded(px(radius::CONTROL))
        .border_1()
        .border_color(move || theme().input)
        .bg(move || theme().card)
        .text_color(move || theme().foreground)
        .focus(|s| s.border_color(move || theme().ring))
        .transition_colors()
        .eased(motion::INSTANT)
}

/// `control` under its label, with room for what is wrong with it.
pub fn labelled(
    label: impl IntoReactive<SharedString>,
    control: impl IntoElement,
    error: impl Fn() -> Option<SharedString> + 'static,
) -> View {
    view()
        .flex_col()
        .gap(px(6.0))
        .child(text(label).font_weight(FontWeight::MEDIUM))
        .child(control)
        .child(
            text(move || error().unwrap_or_default())
                .min_h(px(21.0))
                .text_size(px(13.0))
                .text_color(move || theme().destructive),
        )
}

//! A setting: what it is and its control on one line, a hint under it.

use nsh_base::theme;
use nsh_core::prelude::*;

/// `control` at the right of `label`; the words wrap rather than being cut.
pub fn option_row(label: impl IntoReactive<SharedString>, control: impl IntoElement) -> View {
    view()
        .flex_row()
        .items_center()
        .justify_between()
        .flex_wrap()
        .gap_3()
        .min_h(px(36.0))
        .child(text(label).flex_1().min_w(px(180.0)))
        .child(control)
}

/// A line saying the organization sets this.
pub fn managed(words: impl IntoReactive<SharedString>) -> View {
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .child(super::icon::sized(super::Icon::Lock, 14.0, 1.8).text_color(move || theme().primary))
        .child(text(words).flex_1().text_size(px(13.0)))
}

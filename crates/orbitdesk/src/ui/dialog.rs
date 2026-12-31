//! A question or a short form over the window. Escape and Cancel close it.

use nsh_base::{dialog as base_dialog, theme};
use nsh_core::Color;
use nsh_core::prelude::*;

use super::{Eased, drop_shadow, motion, radius};

/// Shown while `open`; `content` builds the inside each time it opens.
pub fn dialog<C: IntoElement + 'static>(
    open: Signal<bool>,
    title: impl Fn() -> SharedString + Clone + 'static,
    content: impl Fn() -> C + Clone + 'static,
) -> impl IntoElement {
    when(
        move || open.get(),
        move || {
            let (title, content) = (title.clone(), content.clone());
            base_dialog()
                .on_cancel(move || open.set(false))
                .flex_1()
                .items_center()
                .justify_center()
                .p_6()
                .bg(AdaptiveColor::from(Color::rgba(0, 20, 26, 120)))
                .child(
                    view()
                        .w(px(420.0))
                        .max_w(relative(1.0))
                        .max_h(relative(1.0))
                        .p_6()
                        .gap_3()
                        .rounded(px(radius::PANEL))
                        .bg(move || theme().card)
                        .text_color(move || theme().card_foreground)
                        .shadow(drop_shadow())
                        .transition_all()
                        .eased(motion::FAST)
                        .child(text(title).text_size(px(20.0)).font_weight(FontWeight::BOLD))
                        .child(content()),
                )
        },
    )
}

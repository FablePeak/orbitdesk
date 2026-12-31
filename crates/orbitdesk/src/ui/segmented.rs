//! A choice of a few, with one background that slides to the chosen one:
//! segmented controls, tabs, the rail and the settings sections.

use nsh_base::{TabsElement, tab, tabs, theme};
use nsh_core::prelude::*;

use super::{Eased, motion, radius, theme as tokens};

/// Choices in a row on the stage (Home's tabs, Orbit or List).
pub fn segmented<T: Copy + PartialEq + 'static>(
    items: Vec<(T, fn() -> SharedString)>,
    selected: impl Fn() -> T + Copy + 'static,
    on_select: impl Fn(T) + Copy + 'static,
) -> TabsElement {
    let mut row = tabs()
        .flex_row()
        .flex_none()
        .p(px(4.0))
        .rounded(px(14.0))
        .bg(tokens::rail)
        .indicator_style(|s| {
            s.top(px(4.0))
                .bottom(px(4.0))
                .rounded(px(radius::INNER))
                .bg(move || theme().card)
                .eased(motion::BASE)
        });
    for (value, label) in items {
        let chosen = move || selected() == value;
        row = row.child(
            tab()
                .selected(chosen)
                .on_press(move |_: &()| on_select(value))
                .h(px(38.0))
                .px(px(13.0))
                .items_center()
                .justify_center()
                .rounded(px(radius::INNER))
                .focus_visible(|s| s.outline(px(3.0)).outline_color(move || theme().ring))
                .child(
                    text(label)
                        .font_weight(FontWeight::MEDIUM)
                        .whitespace_nowrap()
                        .transition_colors()
                        .eased(motion::FAST)
                        .text_color(move || if chosen() { theme().foreground } else { tokens::stage_muted() }),
                ),
        );
    }
    row
}

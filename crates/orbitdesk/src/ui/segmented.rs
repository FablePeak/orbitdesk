//! A choice of a few, with one background that slides to the chosen one:
//! segmented controls on the stage and on panels.

use nsh_base::{TabsElement, tab, tabs, theme};
use nsh_core::prelude::*;

use super::{Eased, motion, radius, theme as tokens};

/// Narrower choices, so Home's bar stays on one line.
fn compact() -> bool {
    nsh_core::element::window().width < px(1160.0)
}

/// Choices in a row on the stage (Home's tabs, Orbit or List).
pub fn segmented<T: Copy + PartialEq + 'static>(
    items: Vec<(T, fn() -> SharedString)>,
    selected: impl Fn() -> T + Copy + 'static,
    on_select: impl Fn(T) + Copy + 'static,
) -> TabsElement {
    row(items, selected, on_select, tokens::rail, tokens::stage_muted)
}

/// The same on a panel (a setting with a few values).
pub fn choice<T: Copy + PartialEq + 'static>(
    items: Vec<(T, fn() -> SharedString)>,
    selected: impl Fn() -> T + Copy + 'static,
    on_select: impl Fn(T) + Copy + 'static,
) -> TabsElement {
    row(items, selected, on_select, || theme().secondary, || theme().muted_foreground).self_start()
}

fn row<T: Copy + PartialEq + 'static>(
    items: Vec<(T, fn() -> SharedString)>,
    selected: impl Fn() -> T + Copy + 'static,
    on_select: impl Fn(T) + Copy + 'static,
    back: fn() -> AdaptiveColor,
    quiet: fn() -> AdaptiveColor,
) -> TabsElement {
    let mut row = tabs()
        .flex_row()
        .flex_none()
        .p(px(4.0))
        .rounded(px(14.0))
        .bg(back)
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
                .px(px(11.0))
                .style_when(compact, |s| s.px(px(8.0)))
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
                        .text_color(move || if chosen() { theme().foreground } else { quiet() }),
                ),
        );
    }
    row
}

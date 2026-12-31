//! A choice of a few, with one background that slides to the chosen one:
//! segmented controls on the stage and on panels.

use nsh_base::{TabsElement, tab, tabs, theme};
use nsh_core::prelude::*;

use super::{Eased, Icon, icon, motion, radius, theme as tokens, tip};

/// Narrower choices, so Home's bar stays on one line.
pub fn compact() -> bool {
    nsh_core::element::window().width < px(1160.0)
}

/// Choices in a row on the stage (Home's tabs, Orbit or List).
pub fn segmented<T: Copy + PartialEq + 'static>(
    items: Vec<(T, fn() -> SharedString)>,
    selected: impl Fn() -> T + Copy + 'static,
    on_select: impl Fn(T) + Copy + 'static,
) -> TabsElement {
    row(named(items), selected, on_select, tokens::rail, tokens::stage_muted, || false)
}

/// The same with a picture for each choice, where words don't fit; the words
/// name it to screen readers and show over it.
pub fn segmented_icons<T: Copy + PartialEq + 'static>(
    items: Vec<(T, fn() -> SharedString, Icon)>,
    selected: impl Fn() -> T + Copy + 'static,
    on_select: impl Fn(T) + Copy + 'static,
) -> TabsElement {
    let items = items.into_iter().map(|(value, label, which)| (value, label, Some(which))).collect();
    row(items, selected, on_select, tokens::rail, tokens::stage_muted, || false)
}

fn named<T>(items: Vec<(T, fn() -> SharedString)>) -> Vec<(T, fn() -> SharedString, Option<Icon>)> {
    items.into_iter().map(|(value, label)| (value, label, None)).collect()
}

/// The same on a panel (a setting with a few values).
pub fn choice<T: Copy + PartialEq + 'static>(
    items: Vec<(T, fn() -> SharedString)>,
    selected: impl Fn() -> T + Copy + 'static,
    on_select: impl Fn(T) + Copy + 'static,
    // Shown, but not to be changed.
    locked: impl Fn() -> bool + Copy + 'static,
) -> TabsElement {
    row(named(items), selected, on_select, || theme().secondary, || theme().muted_foreground, locked).self_start()
}

fn row<T: Copy + PartialEq + 'static>(
    items: Vec<(T, fn() -> SharedString, Option<Icon>)>,
    selected: impl Fn() -> T + Copy + 'static,
    on_select: impl Fn(T) + Copy + 'static,
    back: fn() -> AdaptiveColor,
    quiet: fn() -> AdaptiveColor,
    locked: impl Fn() -> bool + Copy + 'static,
) -> TabsElement {
    let mut row = tabs()
        .style_when(locked, |s| s.opacity(0.45))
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
    for (value, label, which) in items {
        let chosen = move || selected() == value;
        let ink = move || if chosen() { theme().foreground } else { quiet() };
        let mut choice = tab()
                .selected(chosen)
                .on_press(move |_: &()| on_select(value))
                .disabled(locked)
                .cursor_pointer()
                .h(px(38.0))
                .px(px(11.0))
                .style_when(compact, |s| s.px(px(8.0)))
                .items_center()
                .justify_center()
                .rounded(px(radius::INNER))
                .focus_visible(|s| s.outline(px(3.0)).outline_color(move || theme().ring));
        choice = match which {
            None => choice.child(
                text(label)
                    .font_weight(FontWeight::MEDIUM)
                    .whitespace_nowrap()
                    .transition_colors()
                    .eased(motion::FAST)
                    .text_color(ink),
            ),
            Some(which) => tip(choice.accessibility_label(move || Some(label())), move || label())
                .w(px(42.0))
                .child(icon(which).text_color(ink)),
        };
        row = row.child(choice);
    }
    row
}

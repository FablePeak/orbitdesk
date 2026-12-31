//! A list of parts beside what the chosen one shows (Settings), with one
//! background that slides to the chosen one.

use nsh_base::{TabsElement, tab, tabs, theme};
use nsh_core::geometry::Axis;
use nsh_core::prelude::*;

use super::{Eased, Icon, icon, motion, radius};

/// `axis` says whether the list runs down the side or along the top.
pub fn sections<T: Copy + PartialEq + 'static>(
    items: Vec<(T, Icon, fn() -> SharedString)>,
    axis: impl Fn() -> Axis + Copy + 'static,
    selected: impl Fn() -> T + Copy + 'static,
    on_select: impl Fn(T) + Copy + 'static,
) -> TabsElement {
    let down = move || axis() == Axis::Vertical;
    let mut list = tabs()
        .orientation(move || Some(axis()))
        .flex_none()
        .gap(px(2.0))
        .bg(move || theme().secondary)
        .style_when(down, |s| s.flex_col().w(px(200.0)).px_3().py_5())
        .style_when(move || !down(), |s| s.flex_row().flex_wrap().p_2())
        .indicator_style(move |s| {
            s.rounded(px(radius::CONTROL))
                .bg(move || theme().card)
                .eased(motion::BASE)
                .style_when(down, |s| s.left(px(12.0)).right(px(12.0)))
        });
    for (value, which, label) in items {
        let chosen = move || selected() == value;
        list = list.child(
            tab()
                .selected(chosen)
                .on_press(move |_: &()| on_select(value))
                .cursor_pointer()
                .flex_row()
                .flex_none()
                .items_center()
                .gap_3()
                .h(px(44.0))
                .px_3()
                .rounded(px(radius::CONTROL))
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || if chosen() { theme().foreground } else { theme().muted_foreground })
                .transition_colors()
                .eased(motion::FAST)
                .hover(|s| s.text_color(move || theme().foreground))
                .focus_visible(|s| s.outline(px(3.0)).outline_color(move || theme().ring))
                .child(icon(which))
                .child(text(label).truncate()),
        );
    }
    list
}

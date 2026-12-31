//! On or off.

use nsh_base::{SwitchElement, switch as base_switch, theme};
use nsh_core::prelude::*;

use super::{Eased, motion};

/// A switch showing `checked`; `on_change` hears what the user asks for.
/// `label` names it to screen readers.
pub fn switch(
    label: impl Fn() -> SharedString + 'static,
    checked: impl Fn() -> bool + 'static,
    on_change: impl Fn(bool) + 'static,
) -> SwitchElement {
    base_switch()
        .checked(checked)
        .on_change(move |next: &bool| on_change(*next))
        .accessibility_label(move || Some(label()))
        .flex_none()
        .cursor_pointer()
        // One that can't be turned looks it.
        .disabled_style(|s| s.opacity(0.45).cursor(Cursor::Default))
        .focus_visible(|s| s.outline(px(3.0)).outline_color(move || theme().ring).outline_offset(px(2.0)))
        .track_style(|s| {
            s.w(px(46.0))
                .h(px(26.0))
                .p(px(3.0))
                .rounded_full()
                .bg(move || theme().secondary)
                .border_1()
                .border_color(move || theme().border)
                .transition_colors()
                .eased(motion::FAST)
                .checked(|s| s.bg(move || theme().primary))
        })
        .thumb_style(|s| {
            s.size(px(18.0))
                .rounded_full()
                .bg(move || theme().card)
                .transition_transform()
                .eased(motion::FAST)
                .checked(|s| s.translate_x(px(20.0)))
        })
}

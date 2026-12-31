//! The app's button: a coral primary that sinks onto its lower edge, and the
//! soft, quiet and danger ones.

use nsh_base::{ButtonElement, button as base_button, theme};
use nsh_core::element::AdaptiveColor;
use nsh_core::prelude::*;

use super::{Eased, Icon, icon, motion, radius, theme as tokens};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    /// The screen's main action.
    Primary,
    /// A secondary action.
    Soft,
    /// One among many; no background until hovered.
    Quiet,
    /// Ends or removes something.
    Danger,
}

/// The height of a button and of anything that lines up with one.
pub const HEIGHT: f32 = 44.0;
/// The primary button's lower edge.
const EDGE: f32 = 3.0;

fn base(look: Look, on_press: impl Fn() + 'static) -> ButtonElement {
    let button = base_button()
        .on_press(on_press)
        // The pointing hand over everything that can be pressed, as
        // DESIGN.md has it.
        .cursor_pointer()
        .flex_row()
        .flex_none()
        .items_center()
        .justify_center()
        .gap_2()
        .rounded(px(radius::CONTROL))
        .text_size(px(15.0))
        .whitespace_nowrap()
        .focus_visible(|s| s.outline(px(3.0)).outline_color(move || theme().ring).outline_offset(px(2.0)))
        .disabled_style(|s| s.opacity(0.5).cursor(Cursor::Default))
        .transition_colors()
        .eased(motion::INSTANT);
    match look {
        Look::Primary => button
            .group()
            .h(px(HEIGHT + EDGE))
            .bg(move || theme().primary)
            .border_b(px(EDGE))
            .border_color(tokens::primary_edge)
            .text_color(move || theme().primary_foreground)
            .font_weight(FontWeight::SEMIBOLD)
            .hover(|s| s.bg(move || theme().primary.opacity(0.92)))
            .active(|s| s.h(px(HEIGHT)).mt(px(EDGE)).border_b(px(0.0)))
            // The light line along its top, as in the design.
            .child(
                view()
                    .absolute()
                    .top(px(0.0))
                    .left(px(radius::CONTROL))
                    .right(px(radius::CONTROL))
                    .h(px(1.0))
                    .bg(tokens::primary_highlight)
                    // No shine on one that can't be pressed.
                    .app_class(Some(SharedString::from("group-disabled:opacity-0"))),
            ),
        Look::Soft => button
            .h(px(HEIGHT))
            .bg(move || theme().secondary)
            .text_color(move || theme().secondary_foreground)
            .font_weight(FontWeight::MEDIUM)
            .hover(|s| s.bg(move || theme().secondary.opacity(0.75)))
            .active(|s| s.bg(move || theme().secondary.opacity(0.6))),
        Look::Quiet => button
            .h(px(HEIGHT))
            .text_color(move || theme().muted_foreground)
            .hover(|s| s.bg(move || theme().accent).text_color(move || theme().foreground))
            .active(|s| s.bg(move || theme().accent.opacity(0.7))),
        Look::Danger => button
            .h(px(HEIGHT))
            .bg(move || theme().secondary)
            .text_color(move || theme().destructive)
            .font_weight(FontWeight::SEMIBOLD)
            .hover(|s| s.bg(move || theme().destructive.opacity(0.14)))
            .active(|s| s.bg(move || theme().destructive.opacity(0.22))),
    }
}

/// A button that says what it does.
pub fn button(look: Look, label: impl IntoReactive<SharedString>, on_press: impl Fn() + 'static) -> ButtonElement {
    base(look, on_press).px_4().child(text(label))
}

/// The same, with an icon before the words.
pub fn icon_text_button(
    look: Look,
    which: Icon,
    label: impl IntoReactive<SharedString>,
    on_press: impl Fn() + 'static,
) -> ButtonElement {
    base(look, on_press)
        .px_3()
        .child(icon(which))
        .child(text(label).min_w(px(0.0)).flex_shrink(1.0).truncate())
}

/// An icon button on the petrol stage that stays lit while `on`; `label` is
/// what screen readers say.
pub fn stage_toggle<S: Into<SharedString>>(
    which: Icon,
    label: impl Fn() -> S + 'static,
    on: impl Fn() -> bool + Copy + 'static,
    on_press: impl Fn() + 'static,
) -> ButtonElement {
    base(Look::Quiet, on_press)
        .w(px(HEIGHT))
        .accessibility_label(move || Some(label().into()))
        .accessibility_state(move || AccessibilityState { selected: on(), ..Default::default() })
        .bg(move || if on() { tokens::rail_selected() } else { tokens::rail() })
        .text_color(move || if on() { tokens::stage_foreground() } else { tokens::stage_muted() })
        .hover(|s| s.bg(tokens::rail_selected).text_color(tokens::stage_foreground))
        .child(icon(which))
}

/// An icon button whose picture follows a state, such as play and pause; it
/// keeps the focus as the picture changes.
pub fn swap_button<S: Into<SharedString>>(
    look: Look,
    which: impl Fn() -> Icon + 'static,
    label: impl Fn() -> S + 'static,
    on_press: impl Fn() + 'static,
) -> ButtonElement {
    base(look, on_press).w(px(HEIGHT)).accessibility_label(move || Some(label().into())).child(dynamic(move || icon(which())))
}

/// An icon button that takes `lit`'s colors while `on`, its picture following
/// too; it stays the same button through both, and so keeps the focus.
pub fn lit_button<S: Into<SharedString>>(
    lit: Look,
    which: impl Fn() -> Icon + 'static,
    label: impl Fn() -> S + 'static,
    on: impl Fn() -> bool + Copy + 'static,
    on_press: impl Fn() + 'static,
) -> ButtonElement {
    let danger = move || on() && lit == Look::Danger;
    let soft = move || on() && lit == Look::Soft;
    let ink = move |otherwise: AdaptiveColor| {
        if danger() {
            theme().destructive
        } else if soft() {
            theme().secondary_foreground
        } else {
            otherwise
        }
    };
    swap_button(Look::Quiet, which, label, on_press)
        .bg(move || theme().secondary.opacity(if danger() || soft() { 1.0 } else { 0.0 }))
        .text_color(move || ink(theme().muted_foreground))
        .hover(move |s| {
            s.bg(move || {
                if danger() {
                    theme().destructive.opacity(0.14)
                } else if soft() {
                    theme().secondary.opacity(0.75)
                } else {
                    theme().accent
                }
            })
            .text_color(move || ink(theme().foreground))
        })
}

/// A square button with only an icon; `label` is what screen readers say.
pub fn icon_button<S: Into<SharedString>>(
    look: Look,
    which: Icon,
    label: impl Fn() -> S + 'static,
    on_press: impl Fn() + 'static,
) -> ButtonElement {
    base(look, on_press).w(px(HEIGHT)).accessibility_label(move || Some(label().into())).child(icon(which))
}

//! Text fields: 48 high.

use nsh_base::{Input, input, theme};
use nsh_core::prelude::*;

use super::{Eased, Icon, Look, icon_button, motion, radius};

/// A box for a password, with a button beside it that shows what is in it.
pub fn password_box(field: Input) -> View {
    let seen = signal(false);
    let eye = dynamic(move || {
        let (which, words) =
            if seen.get() { (Icon::EyeOff, "session.hidePassword") } else { (Icon::Eye, "session.showPassword") };
        icon_button(Look::Quiet, which, move || t!(words), move || seen.update(|s| *s = !*s))
    });
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .child(field.masked(move || !seen.get()).flex_1().min_w(px(0.0)))
        .child(eye)
}

/// The box to type in, bound to `value`.
pub fn text_box(value: Signal<String>) -> Input {
    input()
        .value(move || value.get())
        .on_change(move |typed: &str| value.set(typed.to_owned()))
        // The cursor stays after Return: to type the next line, or to mend
        // what was just refused.
        .submit_behavior(SubmitBehavior::Submit)
        // These hold names, IDs, addresses, notes and searches: nothing to
        // underline, and nothing to correct behind the person's back.
        .spell_check(false)
        .auto_correct(false)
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

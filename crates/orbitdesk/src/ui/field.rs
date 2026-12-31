//! Text fields: 48 high.

use nsh_base::{Input, input, theme};
use nsh_core::prelude::*;

use super::{Eased, motion, radius};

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

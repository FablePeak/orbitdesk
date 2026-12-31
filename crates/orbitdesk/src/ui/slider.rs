//! A place on a line, picked by pressing, dragging or the arrow keys.

use nsh_base::{SliderElement, SliderValue, slider as base_slider, theme};
use nsh_core::prelude::*;

/// A thin rail with a round thumb showing `value` of `max`, moved in steps of
/// `step`. `label` names it to screen readers.
pub fn slider(
    label: impl Fn() -> SharedString + 'static,
    value: impl Fn() -> f64 + 'static,
    max: impl Fn() -> f64 + 'static,
    step: f64,
    on_change: impl Fn(f64) + 'static,
) -> SliderElement {
    base_slider()
        .value(move || SliderValue::Single(value()))
        .max(max)
        .step(step)
        .accessibility_label(move || Some(label()))
        .on_change(move |v: &SliderValue| on_change(v.start()))
        .cursor_pointer()
        .track_style(|s| s.h(px(24.0)).justify_center())
        .indicator_style(|s| s.h(px(4.0)).rounded_full().bg(move || theme().border))
        .range_style(|s| s.rounded_full().bg(move || theme().primary))
        .thumb_style(|s| s.size(px(14.0)).rounded_full().bg(move || theme().primary))
        // The keyboard's ring: a thumb takes no focus style of its own, its
        // content follows it.
        .render_thumb(|_| {
            view()
                .size_full()
                .rounded_full()
                .group_focus_visible(|s| s.outline(px(3.0)).outline_color(move || theme().ring).outline_offset(px(2.0)))
        })
}

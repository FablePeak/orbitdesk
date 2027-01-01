//! A tag that narrows a list: a dot in its color and its name, lit while it
//! is picked. It lies on the stage.

use nsh_base::{ButtonElement, button as base_button, theme};
use nsh_core::color::rgb;
use nsh_core::prelude::*;

use super::{Eased, Icon, icon, motion, radius, theme as tokens};
use super::icon::sized;

/// The height of a chip.
const HEIGHT: f32 = 32.0;

/// A tag's color: the one `picked` for it, else one of its own by its place in
/// `all` (or by its name when it is not listed).
pub fn tag_color(tag: &str, all: &[String], picked: &[(String, u32)]) -> AdaptiveColor {
    if let Some((_, color)) = picked.iter().find(|(t, _)| t == tag) {
        return AdaptiveColor::from(rgb(*color));
    }
    let n = all.iter().position(|t| t == tag).unwrap_or_else(|| {
        tag.bytes().fold(0x811c_9dc5_u32, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193)) as usize
    });
    // Golden-ratio steps around the color wheel, starting at blue.
    let hue = (0.6 + n as f32 * 0.618_034).fract();
    AdaptiveColor::from(hsla(hue, 0.65, if n % 2 == 0 { 0.5 } else { 0.42 }, 1.0))
}

/// A color someone chose (0xRRGGBB), and the gray that stands for none.
pub fn chosen_color(color: Option<u32>) -> AdaptiveColor {
    AdaptiveColor::from(rgb(color.unwrap_or(0x8a8a8a)))
}

fn dot(color: AdaptiveColor, size: f32) -> View {
    view().size(px(size)).flex_none().rounded_full().bg(color)
}

/// One of the colors to choose from, on a panel: its dot and name, ticked
/// when it is the one.
pub fn color_option(
    label: impl Fn() -> SharedString + Clone + 'static,
    color: AdaptiveColor,
    chosen: bool,
    on_press: impl Fn() + 'static,
) -> ButtonElement {
    let named = label.clone();
    base_button()
        .on_press(on_press)
        .accessibility_label(move || Some(named()))
        .accessibility_state(move || AccessibilityState { selected: chosen, ..Default::default() })
        .cursor_pointer()
        .flex_row()
        .items_center()
        .gap_2()
        .h(px(38.0))
        .px(px(12.0))
        .rounded(px(radius::CONTROL))
        .border_1()
        .border_color(move || if chosen { theme().primary } else { theme().border })
        .text_color(move || theme().card_foreground)
        .hover(|s| s.bg(move || theme().accent))
        .focus_visible(|s| s.outline(px(3.0)).outline_color(move || theme().ring).outline_offset(px(2.0)))
        .transition_colors()
        .eased(motion::INSTANT)
        .child(dot(color, 14.0))
        .child(text(label).flex_1().whitespace_nowrap())
        .child(icon(Icon::Tick).text_color(tokens::tick).opacity(if chosen { 1.0_f32 } else { 0.0 }))
}

pub fn chip(
    label: impl Fn() -> SharedString + Clone + 'static,
    color: impl Fn() -> AdaptiveColor + 'static,
    on: impl Fn() -> bool + Copy + 'static,
    on_press: impl Fn() + 'static,
) -> ButtonElement {
    let named = label.clone();
    base_button()
        .on_press(on_press)
        .accessibility_label(move || Some(named()))
        .accessibility_state(move || AccessibilityState { selected: on(), ..Default::default() })
        .cursor_pointer()
        .flex_row()
        .flex_none()
        .items_center()
        .gap_2()
        .h(px(HEIGHT))
        .px(px(12.0))
        .rounded_full()
        .text_size(px(13.5))
        .bg(move || if on() { tokens::rail_selected() } else { tokens::rail() })
        .text_color(move || if on() { tokens::stage_foreground() } else { tokens::stage_muted() })
        .hover(|s| s.bg(tokens::rail_selected).text_color(tokens::stage_foreground))
        .focus_visible(|s| s.outline(px(3.0)).outline_color(move || theme().ring).outline_offset(px(2.0)))
        .transition_colors()
        .eased(motion::INSTANT)
        // A tick in the tag's color where the dot was, once it is picked.
        .child(view().size(px(12.0)).flex_none().items_center().justify_center().child(dynamic(move || {
            if on() {
                view().child(sized(Icon::Tick, 12.0, 3.2).text_color(color()))
            } else {
                dot(color(), 10.0)
            }
        })))
        .child(text(label).whitespace_nowrap())
}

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
    // In a narrow window the row takes the room there is, and a name too long
    // for its share goes onto a second line: nothing runs off the edge.
    row(named(items), selected, on_select, tokens::rail, tokens::stage_muted, || false, true)
        .flex_shrink(1.0)
        .min_w(px(0.0))
}

/// The same with a picture for each choice, where words don't fit; the words
/// name it to screen readers and show over it.
pub fn segmented_icons<T: Copy + PartialEq + 'static>(
    items: Vec<(T, fn() -> SharedString, Icon)>,
    selected: impl Fn() -> T + Copy + 'static,
    on_select: impl Fn(T) + Copy + 'static,
) -> TabsElement {
    let items = items.into_iter().map(|(value, label, which)| (value, label, Some(which))).collect();
    row(items, selected, on_select, tokens::rail, tokens::stage_muted, || false, false)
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
    row(named(items), selected, on_select, || theme().secondary, || theme().muted_foreground, locked, false).self_start()
}

fn row<T: Copy + PartialEq + 'static>(
    items: Vec<(T, fn() -> SharedString, Option<Icon>)>,
    selected: impl Fn() -> T + Copy + 'static,
    on_select: impl Fn(T) + Copy + 'static,
    back: fn() -> AdaptiveColor,
    quiet: fn() -> AdaptiveColor,
    locked: impl Fn() -> bool + Copy + 'static,
    // Words may take two lines.
    wraps: bool,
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
                .min_h(px(38.0))
                .px(px(11.0))
                .style_when(compact, |s| s.px(px(8.0)))
                .items_center()
                .justify_center()
                .rounded(px(radius::INNER))
                .focus_visible(|s| s.outline(px(3.0)).outline_color(move || theme().ring));
        choice = if wraps {
            // Only a name of several words has somewhere to break: a word on
            // its own keeps the room it needs, padding and all.
            choice.flex_shrink(0.0).style_when(move || label().contains(' '), |s| s.flex_shrink(1.0))
        } else {
            choice.h(px(38.0))
        };
        choice = match which {
            None => {
                let words = text(label).font_weight(FontWeight::MEDIUM).transition_colors().eased(motion::FAST).text_color(ink);
                choice.child(if wraps {
                    words.flex_shrink(1.0).text_center().line_height(px(17.0))
                } else {
                    words.whitespace_nowrap()
                })
            }
            Some(which) => tip(choice.accessibility_label(move || Some(label())), move || label())
                .w(px(42.0))
                .child(icon(which).text_color(ink)),
        };
        row = row.child(choice);
    }
    row
}

#[cfg(test)]
mod tests {
    use nsh_engine::{EngineConfig, Root};
    use nsh_testing::Headless;

    use super::*;

    /// The room Home's bar has in the smallest window.
    const ROOM: f32 = 454.0;

    #[component]
    fn Crowded() -> impl IntoElement {
        let names: Vec<(u8, fn() -> SharedString)> = vec![
            (0, || "Sesiones recientes".into()),
            (1, || "Favoritos".into()),
            (2, || "Descubiertos".into()),
            (3, || "Libreta de direcciones".into()),
        ];
        view().w(px(ROOM)).flex_row().flex_wrap().child(segmented(names, || 0, |_| {}))
    }

    #[test]
    fn names_too_long_for_the_row_take_two_lines() {
        let mut app = Headless::start(EngineConfig::new(Root::of::<Crowded>())).unwrap();
        app.wait_for("Favoritos").unwrap();
        app.settle();
        let of = |words: &str| app.screen().layout(words).unwrap().expect("a choice").bounds;
        let (short, last) = (of("Favoritos"), of("Libreta de direcciones"));
        assert!(last.origin.x + last.size.width <= px(ROOM), "{last:?}");
        assert!(last.size.height > short.size.height, "{short:?} {last:?}");
        // A name of one word isn't squeezed: there is padding round it still.
        for (nth, word) in [(1, "Favoritos"), (2, "Descubiertos")] {
            let (tab, word) = (of(&format!("role:tab >> nth={nth}")), of(word));
            assert!(tab.size.width >= word.size.width + px(16.0), "{tab:?} {word:?}");
        }
    }
}

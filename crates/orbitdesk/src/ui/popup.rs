//! The app's one popup, for every choice and every menu. It unfolds from the
//! edge it hangs on; nsh places it, flips it where there is no room, and
//! gives it the keyboard: arrows, Home, End, a first letter, Enter and Escape.
//! System dropdowns are not used.

use std::rc::Rc;

use nsh_base::{SelectElement, SelectEntry, SelectItem, context_menu as base_context, menu as base_menu, menu_item, menu_separator, select, theme};
use nsh_core::element::{StyleRefinement, TransformOrigin};
use nsh_core::prelude::*;

use super::{Eased, Icon, drop_shadow, icon, motion, radius, theme as tokens};

/// The panel of a popup.
fn surface(s: StyleRefinement) -> StyleRefinement {
    s.p(px(6.0))
        .gap(px(2.0))
        .min_w(px(200.0))
        .rounded(px(radius::POPUP))
        .bg(move || theme().popover)
        .text_color(move || theme().popover_foreground)
        .border_1()
        .border_color(move || theme().border)
        .shadow(drop_shadow())
        .transform_origin(TransformOrigin { x: relative(0.5), y: relative(0.0), z: px(0.0) })
        .transition_all()
        .eased(motion::FAST)
}

/// Where a popup unfolds from.
fn folded(s: StyleRefinement) -> StyleRefinement {
    if reduce_motion() {
        return s;
    }
    s.opacity(0.0).perspective(px(700.0)).rotate_x(deg(-38.0))
}

fn gone(s: StyleRefinement) -> StyleRefinement {
    s.opacity(0.0).duration(move || motion::ms(motion::INSTANT))
}

/// A popup's row.
const ROW: f32 = 42.0;

/// One of several: a button showing the chosen one, which opens the list.
pub fn pick(
    label: impl Fn() -> SharedString + 'static,
    items: impl Fn() -> Vec<(SharedString, SharedString)> + Clone + 'static,
    value: impl Fn() -> SharedString + Clone + 'static,
    on_change: impl Fn(&str) + 'static,
) -> SelectElement {
    let shown = {
        let (items, value) = (items.clone(), value.clone());
        move || {
            let now = value();
            items().into_iter().find(|(v, _)| *v == now).map(|(_, words)| words).unwrap_or(now)
        }
    };
    let current = value.clone();
    select()
        .items(move || items().into_iter().map(|(v, words)| SelectItem::new(v, words)).collect::<Vec<_>>())
        .value(move || Some(value()))
        .on_change(move |next: &Option<SharedString>| {
            if let Some(next) = next {
                on_change(next);
            }
        })
        .accessibility_label(move || Some(label()))
        .offset(px(8.0))
        // One that can't be opened looks it.
        .disabled_style(|s| s.opacity(0.45))
        .popup_style(|s| surface(s).max_h(px(360.0)))
        .popup_starting_style(folded)
        .popup_ending_style(gone)
        .item_class("rounded-[10px] focus:bg-accent selected:font-semibold")
        .render_item(move |item: &SelectEntry| {
            let (mine, now) = (item.value.clone(), current.clone());
            let chosen = {
                let (mine, now) = (mine.clone(), now.clone());
                move || now() == mine
            };
            view()
                .cursor_pointer()
                .flex_row()
                .items_center()
                .gap_3()
                .h(px(ROW))
                .px_3()
                // The weight is the words' own, so that the list is measured
                // with the letters it draws: the chosen one's are wider.
                .child(
                    text(item.title.clone())
                        .flex_1()
                        .whitespace_nowrap()
                        .style_when(chosen, |s| s.font_weight(FontWeight::SEMIBOLD)),
                )
                .child(icon(Icon::Tick).text_color(tokens::tick).opacity(move || if now() == mine { 1.0_f32 } else { 0.0 }))
        })
        .trigger(
            view()
                .cursor_pointer()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_3()
                .h(px(46.0))
                // Wider for a long choice, up to a point; then it is cut short.
                .min_w(px(220.0))
                .max_w(px(300.0))
                .pl(px(14.0))
                .pr(px(10.0))
                .rounded(px(radius::CONTROL))
                .border_1()
                .border_color(move || theme().input)
                .bg(move || theme().card)
                // Its own, as it may lie on the stage, whose words are light.
                .text_color(move || theme().card_foreground)
                .hover(|s| s.border_color(move || theme().muted_foreground))
                .focus_visible(|s| s.outline(px(3.0)).outline_color(move || theme().ring))
                .transition_colors()
                .eased(motion::INSTANT)
                .child(text(shown).flex_1().min_w(px(0.0)).font_weight(FontWeight::MEDIUM).truncate())
                .child(icon(Icon::Down).text_color(move || theme().muted_foreground)),
        )
}

/// A line of a menu.
pub enum Entry {
    Command {
        icon: Option<Icon>,
        label: SharedString,
        /// Ends or removes something.
        destructive: bool,
        /// A tick beside it; `None` for a command that isn't a choice.
        checked: Option<bool>,
        run: Rc<dyn Fn()>,
    },
    Separator,
    /// Words that are not a command.
    Note(SharedString),
}

impl Entry {
    pub fn new(which: Icon, label: impl Into<SharedString>, run: impl Fn() + 'static) -> Self {
        Entry::Command { icon: Some(which), label: label.into(), destructive: false, checked: None, run: Rc::new(run) }
    }

    /// A command among choices, which have no icons either.
    pub fn plain(label: impl Into<SharedString>, run: impl Fn() + 'static) -> Self {
        Entry::Command { icon: None, label: label.into(), destructive: false, checked: None, run: Rc::new(run) }
    }

    pub fn toggle(label: impl Into<SharedString>, checked: bool, run: impl Fn() + 'static) -> Self {
        Entry::Command { icon: None, label: label.into(), destructive: false, checked: Some(checked), run: Rc::new(run) }
    }

    pub fn destructive(mut self) -> Self {
        if let Entry::Command { destructive, .. } = &mut self {
            *destructive = true;
        }
        self
    }
}

/// Commands behind `trigger`. `entries` is read each time the menu opens.
pub fn menu(trigger: impl IntoElement, entries: impl Fn() -> Vec<Entry> + 'static) -> impl IntoElement {
    menu_then(trigger, entries, || {})
}

/// The same, with `closed` told each time it closes, however it does.
pub fn menu_then(
    trigger: impl IntoElement,
    entries: impl Fn() -> Vec<Entry> + 'static,
    closed: impl Fn() + 'static,
) -> impl IntoElement {
    let open = signal(false);
    base_menu()
        .trigger(trigger)
        .on_open_change(move |e: &nsh_base::MenuEvent| {
            if let nsh_base::MenuEvent::OpenChange(next, _) = e {
                open.set(*next);
                if !*next {
                    closed();
                }
            }
        })
        .offset(px(8.0))
        .popup_style(surface)
        .popup_starting_style(folded)
        .popup_ending_style(gone)
        .child(dynamic(move || {
            // Made anew on each opening, so it is what is true then.
            let list = if open.get() { entries() } else { Vec::new() };
            view().flex_col().gap(px(2.0)).children(list.into_iter().map(row))
        }))
}

/// The same commands on the secondary button over `trigger` (and on the
/// keyboard's menu key).
pub fn context(trigger: impl IntoElement + 'static, entries: impl Fn() -> Vec<Entry> + Clone + 'static) -> impl IntoElement {
    base_context()
        .trigger(trigger)
        .popup_style(surface)
        .popup_starting_style(folded)
        .popup_ending_style(gone)
        // Made anew on each opening, so it is what is true then.
        .child(dynamic({
            let entries = entries.clone();
            move || view().flex_col().gap(px(2.0)).children(entries().into_iter().map(row))
        }))
}

fn row(entry: Entry) -> AnyElement {
    match entry {
        Entry::Separator => menu_separator().h(px(1.0)).my_1().bg(move || theme().border).into_element(),
        Entry::Note(words) => view()
            .px_3()
            .py_1p5()
            .child(text(words).text_size(px(13.0)).text_color(move || theme().muted_foreground))
            .into_element(),
        Entry::Command { icon: which, label, destructive, checked, run } => {
            let ink = move || if destructive { theme().destructive } else { theme().popover_foreground };
            let mut item = menu_item()
                .on_select(move || run())
                .destructive(destructive)
                .cursor_pointer()
                .flex_row()
                .items_center()
                .gap_3()
                .h(px(ROW))
                .px_3()
                .rounded(px(radius::INNER))
                .text_color(ink)
                .font_weight(if checked == Some(true) { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                .hover(|s| s.bg(move || theme().accent))
                .focus(|s| s.bg(move || theme().accent));
            if let Some(on) = checked {
                item = item.checked(Some(on));
            }
            if let Some(which) = which {
                item = item.child(icon(which));
            }
            item.child(text(label).flex_1().whitespace_nowrap())
                .child(icon(Icon::Tick).text_color(tokens::tick).opacity(if checked == Some(true) { 1.0_f32 } else { 0.0 }))
                .into_element()
        }
    }
}

#[cfg(test)]
mod tests {
    use nsh_engine::{EngineConfig, Root};
    use nsh_testing::Headless;

    use super::*;

    const LONG: &str = "A shared book with a name far too long for the button that shows it";

    #[component]
    fn Picker() -> impl IntoElement {
        view()
            .flex_row()
            .child(pick(|| "Book".into(), || vec![("a".into(), LONG.into())], || "a".into(), |_| {}))
            .child(view().test_id("after").size(px(10.0)))
    }

    #[test]
    fn a_long_choice_stays_inside_its_button() {
        let mut app = Headless::start(EngineConfig::new(Root::of::<Picker>())).unwrap();
        app.wait_for(LONG).unwrap();
        app.settle();
        let words = app.screen().layout(LONG).unwrap().expect("the choice").bounds;
        let after = app.screen().layout("after").unwrap().expect("what follows").bounds;
        assert!(words.origin.x + words.size.width <= after.origin.x, "{words:?} {after:?}");
    }
}

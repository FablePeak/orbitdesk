//! The window: the rail, and the place it points at. Below 820 points wide
//! the rail moves to the bottom.

use std::time::Duration;

use nsh_base::{tab, tabs, theme};
use nsh_core::desktop::WindowMode;
use nsh_core::element::ImageSrc;
use nsh_core::element::desktop::current_window;
use nsh_core::ResizeMode;
use nsh_core::geometry::Axis;
use nsh_core::prelude::*;

use super::{
    brand,
    store::{Place, Store, store},
};
use crate::ui::{self, Eased, Icon, motion, radius};

/// Narrower than this, the rail lies along the bottom.
const NARROW: f32 = 820.0;

/// Whether the window is too narrow for the rail at its side.
pub fn narrow() -> bool {
    window_size().width < px(NARROW)
}

fn window_size() -> Size<Points> {
    nsh_core::element::window()
}

const PLACES: [(Place, Icon, &str); 6] = [
    (Place::Home, Icon::Home, "rail.home"),
    (Place::Sessions, Icon::Screens, "rail.sessions"),
    (Place::Files, Icon::Files, "rail.files"),
    (Place::Incoming, Icon::Ask, "rail.incoming"),
    (Place::Settings, Icon::Gear, "rail.settings"),
    (Place::SignIn, Icon::User, "rail.signIn"),
];

/// The place shown, turning in each time it changes.
fn view_turning(store: Store, places: impl Fn(Place) -> AnyElement + 'static) -> View {
    let enter = nsh_core::element::motion();
    let first = stored(true);
    effect(move || {
        store.place.get();
        if !first.replace(false) && !reduce_motion() {
            enter.play(motion::turn_in());
        }
    });
    view().flex_1().min_h(px(0.0)).bind_motion(&enter).child(dynamic(move || places(store.place.get())))
}

/// Gives the window back once a session's screen is no longer what it is full
/// of: nothing else of the app can be worked without the rail.
fn leave_full_screen(store: Store) {
    let window = current_window();
    effect({
        let window = window.clone();
        move || {
            let screen = store.place.get() == Place::Sessions && store.sessions.screen_in_front();
            if !screen && store.full_screen.get_untracked() {
                window.set_mode(WindowMode::Normal);
                // The flag is written once this has run: written from inside
                // it, everything that reads it would run within this run.
                let _ = set_timeout(Duration::ZERO, move || store.full_screen.set(false));
            }
        }
    });
    // The system can take the window out of it on its own.
    window.on_mode_change(move |mode, _| {
        if mode != WindowMode::FullScreen {
            store.full_screen.set(false);
        }
    });
}

fn rail() -> nsh_base::TabsElement {
    let store = store();
    let mut items = tabs()
        .orientation(move || Some(if narrow() { Axis::Horizontal } else { Axis::Vertical }))
        .flex_none()
        .items_center()
        .gap(px(6.0))
        .bg(ui::theme::rail)
        .style_when(narrow, |s| s.flex_row().h(px(62.0)).justify_around().px_1())
        // Wider where a language's longest word needs it.
        .style_when(move || !narrow(), |s| s.flex_col().min_w(px(72.0)).px(px(3.0)).py(px(14.0)))
        .indicator_style(|s| {
            s.rounded(px(radius::CONTROL))
                .bg(ui::theme::rail_selected)
                .eased(motion::BASE)
                .style_when(narrow, |s| s.top(px(4.0)).bottom(px(4.0)))
                .style_when(move || !narrow(), |s| s.left(px(3.0)).right(px(3.0)))
        });
    // The app's mark heads the rail, or the organization's logo, or its name
    // under the mark; along the bottom there is no room.
    let named = brand::logo().is_none().then(brand::custom_name).flatten();
    let mut head = view()
        .mb(px(8.0))
        .flex_col()
        .items_center()
        .gap_1()
        .style_when(narrow, |s| s.hidden())
        .child(
            image(brand::logo().unwrap_or_else(|| ImageSrc::svg_markup(ui::MARK)))
                .size(px(40.0))
                .object_fit(ResizeMode::Contain),
        );
    if let Some(name) = named {
        head = head.child(text(name).max_w(px(68.0)).truncate().text_size(px(10.0)).text_color(ui::theme::stage_foreground));
    }
    items = items.child(head);
    for (place, which, key) in PLACES {
        // Settings and Sign in sit at the far end.
        if place == Place::Settings {
            items = items.child(view().flex_1().style_when(narrow, |s| s.hidden()));
        }
        items = items.child(when(
            move || store.cfg.with(|c| place.there(c)),
            move || item(place, which, key),
        ));
    }
    items
}

fn item(place: Place, which: Icon, key: &'static str) -> impl IntoElement {
    let store = store();
    // The recordings are reached from Settings, and are part of them.
    let chosen = move || {
        let at = store.place.get();
        at == place || (at == Place::Recordings && place == Place::Settings)
    };
    let badge = move || match place {
        Place::Incoming => store.asking.get() + store.connected.get(),
        _ => 0,
    };
    let words = move || -> SharedString {
        if place == Place::SignIn && store.account.get().is_some() {
            t!("rail.account").into()
        } else {
            t!(key).into()
        }
    };
    tab()
        .selected(chosen)
        .on_press(move |_: &()| {
            if store.cfg.with_untracked(|c| place.opens(c)) {
                store.place.set(place);
            } else {
                store.toasts.say(t!("org.managed"));
            }
        })
        .cursor_pointer()
        .relative()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(2.0))
        .min_w(px(66.0))
        .px(px(4.0))
        .h(px(54.0))
        .rounded(px(radius::CONTROL))
        .text_color(move || if chosen() { ui::theme::stage_foreground() } else { ui::theme::stage_muted() })
        .transition_colors()
        .eased(motion::FAST)
        .hover(|s| s.text_color(ui::theme::stage_foreground))
        .focus_visible(|s| s.outline(px(3.0)).outline_color(move || theme().ring))
        .child(ui::icon(which))
        .child(text(words).text_size(px(11.5)).whitespace_nowrap())
        .child(when(
            move || badge() > 0,
            move || {
                view()
                    .absolute()
                    .top(px(4.0))
                    .right(px(6.0))
                    .min_w(px(17.0))
                    .h(px(17.0))
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(move || theme().primary)
                    .child(
                        text(move || badge().to_string())
                            .text_size(px(11.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(move || theme().primary_foreground),
                    )
            },
        ))
}

/// The rail and the current place beside it.
pub fn shell(places: impl Fn(Place) -> AnyElement + 'static) -> impl IntoElement {
    let store = store();
    leave_full_screen(store);
    let bare = move || store.full_screen.get();
    view()
        .flex_1()
        .bg(ui::theme::stage)
        .text_color(ui::theme::stage_foreground)
        .style_when(narrow, |s| s.flex_col_reverse())
        .style_when(move || !narrow(), |s| s.flex_row())
        .child(rail().style_when(bare, |s| s.hidden()))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .min_h(px(0.0))
                .child(when(
                    move || !bare() && !store.cfg.with(|c| c.flag("hide-help-cards")),
                    move || super::updates::banner(store),
                ))
                .child(
                    view()
                        .flex_1()
                        .min_h(px(0.0))
                        .relative()
                        .overflow_hidden()
                        .perspective(px(1400.0))
                        .child(view_turning(store, places)),
                ),
        )
}

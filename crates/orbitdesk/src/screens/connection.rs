//! Someone asking to connect, or connected: a small window at the bottom
//! right, so it is seen whatever the main window shows, hidden or not.

use std::time::Duration;

use nsh_core::desktop::{DisplayId, SizeToContent, WindowAttributes, WindowFrame, WindowLevel, WindowMode, WindowPosition};
use nsh_core::element::desktop::{WindowRef, current_window, displays, window};
use nsh_core::prelude::*;

use super::incoming::incoming;
use super::store::Store;
use crate::ui;

/// The height is a first guess, the card's when someone asks; the window then
/// follows its content.
const SIZE: (f32, f32) = (360.0, 320.0);
const MIN_SIZE: (f32, f32) = (320.0, 160.0);
/// Room left to the screen's right and lower edges.
const EDGE: f32 = 16.0;
/// Room for the title bar.
const TITLE: f32 = 32.0;
/// Long enough for a window just opened to have its size.
const SETTLED: Duration = Duration::from_millis(100);
/// Wider and taller than any screen (an 8K one is 7680 across).
const PAST_ANY_SCREEN: f32 = 8192.0;

/// The window while there is anyone to answer or to watch; nothing otherwise.
pub fn connection_window(store: Store) -> impl IntoElement {
    let busy = computed(move || {
        store.asking.get() + store.connected.get() > 0 || store.accepting.with(|a| a.is_some())
    });
    when(move || busy.get(), move || opened(store))
}

fn opened(store: Store) -> impl IntoElement {
    let attributes = move || {
        let mut attributes = WindowAttributes::default();
        attributes.min_size = Some(Some(size(px(MIN_SIZE.0), px(MIN_SIZE.1))));
        attributes.size_to_content = Some(SizeToContent::Height);
        // It stays until it is answered: a press on close only puts it away.
        attributes.close_on_press = Some(false);
        // It takes the keyboard from nobody: a key meant for another program
        // must not answer it. Over the others while someone waits, so that it
        // is seen all the same.
        attributes.activate = Some(false);
        attributes.level = Some(if store.asking.get() > 0 { WindowLevel::Floating } else { WindowLevel::Normal });
        attributes
    };
    let room = untracked(displays).into_iter().find(|d| d.primary).map(|d| d.visible_bounds);
    let lower = room.map(|r| r.origin.y.0 + r.size.height.0 - EDGE);
    // A card with every permission and the chat is taller than a small
    // screen: it scrolls there.
    let tallest = room.map_or(f32::MAX, |r| r.size.height.0 - TITLE - 2.0 * EDGE);
    let shown = window()
        .id("connection")
        .title(|| t!("window.connection", app = super::brand::name()).to_string())
        .default_size(size(px(SIZE.0), px(SIZE.1)))
        .attributes(attributes)
        .content(move || {
            let me = current_window();
            me.on_close_press({
                let me = me.clone();
                move |_| me.minimize()
            });
            if let Some(lower) = lower {
                keep_lower_edge(&me, lower);
            }
            view()
                .bg(ui::theme::stage)
                .text_color(ui::theme::stage_foreground)
                .font_family("Be Vietnam Pro")
                // The view is as tall as what is in it, which is what the
                // window fits. Maximised, or dragged taller, the stage still
                // goes to the window's edges: it reaches past any screen, as
                // `element::window()` is the main window's size, not this one's.
                .child(
                    view()
                        .absolute()
                        .top(px(0.0))
                        .left(px(0.0))
                        .size(px(PAST_ANY_SCREEN))
                        .bg(ui::theme::stage)
                        .test_id("connection-stage"),
                )
                .child(scroll().max_h(px(tallest)).child(incoming(true)))
        });
    match room {
        Some(room) => shown.default_position(WindowPosition::At(Point::new(
            room.origin.x + room.size.width - px(SIZE.0 + EDGE),
            room.origin.y + room.size.height - px(SIZE.1 + TITLE + EDGE),
        ))),
        None => shown,
    }
}

/// The window grows and shrinks at its top: its lower edge stays at `lower`,
/// or wherever the person has since dragged it, and growing never takes it
/// off the screen.
fn keep_lower_edge(me: &WindowRef, lower: f32) {
    let held = stored(Held { edge: lower, height: None, asked: None });
    let window = me.clone();
    let hold = move |b: Bounds<Points>| {
        let state = window.state();
        let parked = state.as_ref().is_some_and(|s| s.minimized || s.mode != WindowMode::Normal);
        let screen = usable(state.and_then(|s| s.display));
        let to = held.with(|held| held.follow(b.origin.y.0, b.size.height.0, parked, screen));
        if let Some(top) = to {
            window.set_bounds(WindowFrame { y: Some(px(top)), ..Default::default() });
        }
    };
    me.on_bounds_change(hold.clone());
    // The first fit happens before the window shows, and reports no change.
    let window = me.clone();
    let _ = set_timeout(SETTLED, move || {
        if let Some(state) = window.state() {
            hold(state.bounds);
        }
    });
}

/// Where the usable part of `display` begins and ends, top to bottom; the
/// primary one's when the window's isn't told.
fn usable(display: Option<DisplayId>) -> (f32, f32) {
    let all = untracked(displays);
    let on = all.iter().find(|d| Some(d.id) == display).or_else(|| all.iter().find(|d| d.primary));
    on.map_or((f32::MIN, f32::MAX), |d| {
        let room = d.visible_bounds;
        (room.origin.y.0, room.origin.y.0 + room.size.height.0)
    })
}

/// What is kept of the window between two reports of its bounds.
struct Held {
    /// The lower edge it keeps.
    edge: f32,
    /// The height last reported.
    height: Option<f32>,
    /// The top last asked for, so that its report isn't taken for a drag.
    asked: Option<f32>,
}

impl Held {
    /// Takes a report of the window at `top`, `height` tall, on a screen
    /// usable from `screen.0` down to `screen.1`; where its top should go
    /// instead, if anywhere.
    fn follow(&mut self, top: f32, height: f32, parked: bool, screen: (f32, f32)) -> Option<f32> {
        // Minimised, a window is reported off every screen, the size of its
        // icon; maximised, the size of the screen. Neither is a place it was
        // put: answering one would move it, and dragged back it would be lost.
        if parked {
            return None;
        }
        if self.height.is_some_and(|h| (h - height).abs() < 0.5) {
            // Moved and not resized: that was the person, unless it is where
            // it was just put.
            if !self.asked.take().is_some_and(|asked| (asked - top).abs() < 1.0) {
                self.edge = top + height;
            }
            return None;
        }
        self.height = Some(height);
        let to = (self.edge.min(screen.1) - height).max(screen.0);
        ((to - top).abs() >= 0.5).then(|| {
            self.asked = Some(to);
            to
        })
    }
}

#[cfg(test)]
mod tests {
    use super::Held;

    const SCREEN: (f32, f32) = (0.0, 1040.0);

    /// A window of 320 just opened, settled on a lower edge of 1024.
    fn opened() -> Held {
        let mut held = Held { edge: 1024.0, height: None, asked: None };
        assert_eq!(held.follow(700.0, 320.0, false, SCREEN), Some(704.0));
        assert_eq!(held.follow(704.0, 320.0, false, SCREEN), None);
        held
    }

    #[test]
    fn minimised_it_is_left_alone_and_comes_back_where_it_was() {
        let mut held = opened();
        assert_eq!(held.follow(-32000.0, 28.0, true, SCREEN), None);
        assert_eq!(held.follow(704.0, 320.0, false, SCREEN), None);
        // And it still grows from the same lower edge.
        assert_eq!(held.follow(704.0, 600.0, false, SCREEN), Some(424.0));
    }

    #[test]
    fn maximised_it_is_left_alone_and_comes_back_where_it_was() {
        let mut held = opened();
        assert_eq!(held.follow(0.0, 1040.0, true, SCREEN), None);
        assert_eq!(held.follow(704.0, 320.0, false, SCREEN), None);
        assert_eq!(held.follow(704.0, 600.0, false, SCREEN), Some(424.0));
    }

    #[test]
    fn dragged_up_it_grows_no_higher_than_the_screen() {
        let mut held = opened();
        assert_eq!(held.follow(10.0, 320.0, false, SCREEN), None);
        assert_eq!(held.follow(10.0, 689.0, false, SCREEN), Some(0.0));
        assert_eq!(held.follow(0.0, 689.0, false, SCREEN), None);
        // Smaller again, it is back where the person had put it.
        assert_eq!(held.follow(0.0, 320.0, false, SCREEN), Some(10.0));
    }

    #[test]
    fn dragged_below_the_screen_it_grows_upwards_into_it() {
        let mut held = opened();
        assert_eq!(held.follow(900.0, 320.0, false, SCREEN), None);
        assert_eq!(held.follow(900.0, 600.0, false, SCREEN), Some(440.0));
    }
}

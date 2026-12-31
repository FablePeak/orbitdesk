//! Someone asking to connect, or connected: a small window at the bottom
//! right, so it is seen whatever the main window shows, hidden or not.

use std::time::Duration;

use nsh_core::desktop::{SizeToContent, WindowAttributes, WindowFrame, WindowPosition};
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

/// The window while there is anyone to answer or to watch; nothing otherwise.
pub fn connection_window(store: Store) -> impl IntoElement {
    let busy = computed(move || {
        store.asking.get() + store.connected.get() > 0 || store.accepting.with(|a| a.is_some())
    });
    when(move || busy.get(), opened)
}

fn opened() -> impl IntoElement {
    let mut attributes = WindowAttributes::default();
    attributes.min_size = Some(Some(size(px(MIN_SIZE.0), px(MIN_SIZE.1))));
    attributes.size_to_content = Some(SizeToContent::Height);
    // It stays until it is answered: a press on close only puts it away.
    attributes.close_on_press = Some(false);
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
/// or wherever the person has since dragged it.
fn keep_lower_edge(me: &WindowRef, lower: f32) {
    // The height and the lower edge as last seen.
    let last = stored(None::<(f32, f32)>);
    let window = me.clone();
    let hold = move |b: Bounds<Points>| {
        let (top, height) = (b.origin.y.0, b.size.height.0);
        let edge = last.with(|last| {
            let edge = match *last {
                // Moved and not resized: that was the person.
                Some((before, _)) if (before - height).abs() < 0.5 => top + height,
                Some((_, edge)) => edge,
                None => lower,
            };
            *last = Some((height, edge));
            edge
        });
        if (edge - top - height).abs() >= 0.5 {
            window.set_bounds(WindowFrame { y: Some(px(edge - height)), ..Default::default() });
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

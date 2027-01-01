//! The other computer's screen in the window, with its pointer, scroll bars
//! and everything typed or clicked on it. Nothing here moves on its own: it
//! shows another computer live.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use nsh_core::element::{ContextMenuEvent, ImageSrc, MouseEvent, NativeEvent, PressEvent, WheelEvent, pixel_ratio};
use nsh_core::keyboard::{KeyCapture, KeyEvent};
use nsh_core::keymap::Keystroke;
use nsh_core::prelude::*;
use nsh_core::{MouseButton, WheelDelta};
use nsh_gpu::GpuViewExt;
use orbitdesk_proto::msg::MouseButton as Button;

use super::input::KeyIn;
use super::picture::{BAR, Fit, Picture, Placement, Renderer, fit, thumb};
use super::{Session, Sessions, soft};
use crate::config::{KeyboardMode, ScrollStyle, ViewStyle};
use crate::graphics::{self, Graphics};
use crate::screens::job::Jobs;
use crate::screens::store::Store;
use crate::ui::theme as tokens;

/// A scroll bar being dragged.
#[derive(Clone, Copy, PartialEq)]
struct Drag {
    down: bool,
    /// Where the mouse went down along the bar, and the pan then.
    start: f32,
    from: f32,
}

/// The arrow drawn for the other computer's pointer, on a 14 by 21 box whose
/// origin is at (1, 1).
const ARROW: &str = "M0 0V16L4.5 12L7.5 18.5L10 17.5L7 11H12Z";

fn arrow(paint: &str) -> Svg {
    let markup = format!("<svg xmlns='http://www.w3.org/2000/svg' viewBox='-1 -1 14 21' {paint}><path d='{ARROW}'/></svg>");
    svg(ImageSrc::svg_markup(&markup)).absolute().inset_0()
}

/// Keys taken from the window in translate mode: every one that isn't typing.
fn command_keys() -> KeyCapture {
    let names = ["tab", "enter", "escape", "backspace", "delete", "insert", "home", "end", "pageup", "pagedown", "up", "down", "left", "right"];
    let functions: Vec<String> = (1..=12).map(|n| format!("f{n}")).collect();
    let mods = ["", "shift+", "ctrl+", "ctrl+shift+", "alt+", "alt+shift+", "cmd+"];
    let os = nsh_core::element::os();
    KeyCapture::keys(
        names
            .iter()
            .copied()
            .chain(functions.iter().map(String::as_str))
            .flat_map(|key| mods.iter().filter_map(move |m| Keystroke::parse(&format!("{m}{key}"), os).ok())),
    )
}

fn key_in(e: &KeyEvent) -> KeyIn<'_> {
    KeyIn {
        key: &e.key,
        ctrl: e.modifiers.ctrl,
        alt: e.modifiers.alt,
        shift: e.modifiers.shift,
        cmd: e.modifiers.cmd,
        alt_graph: e.modifiers.alt_graph,
    }
}

fn button_of(button: MouseButton) -> Button {
    match button {
        MouseButton::Left => Button::Left,
        MouseButton::Right => Button::Right,
        MouseButton::Middle => Button::Middle,
        MouseButton::Back => Button::Back,
        MouseButton::Forward => Button::Forward,
    }
}

/// Original size and custom scales can be larger than the window.
fn movable(style: ViewStyle) -> bool {
    matches!(style, ViewStyle::Original | ViewStyle::Custom)
}

/// The screen of `session`, filling the room it is given. `on_move` hears
/// how far down the pointer is.
pub fn screen(sessions: Sessions, session: Session, on_move: impl Fn(f32) + Copy + 'static) -> View {
    let state = session.state;
    let area = signal((0.0_f32, 0.0_f32));
    let pointer = signal((0.0_f32, 0.0_f32));
    let pan = signal((0.0_f32, 0.0_f32));
    let drag = signal(None::<Drag>);

    let shape = computed(move || state.with(|s| (s.size, s.opts.style, s.opts.scale_factor(), s.opts.scroll)));
    // Following the pointer over there: the view keeps it in sight.
    let followed = computed(move || {
        state.with(|s| {
            let (w, h) = s.size;
            s.cursor
                .filter(|_| s.opts.follow_cursor && movable(s.opts.style))
                .map(|(x, y)| ((x as f32 / w.max(1) as f32).clamp(0.0, 1.0), (y as f32 / h.max(1) as f32).clamp(0.0, 1.0)))
        })
    });
    let fitted = computed(move || {
        let (size, style, custom, scroll) = shape.get();
        let room = area.get();
        let focus = match followed.get() {
            Some(at) => at,
            None if scroll == ScrollStyle::Bars => pan.get(),
            None if movable(style) => {
                let at = pointer.get();
                (at.0 / room.0.max(1.0), at.1 / room.1.max(1.0))
            }
            None => (0.0, 0.0),
        };
        fit(room, size, style, custom, pixel_ratio(), focus)
    });

    let picture = session.picture();
    sessions.await_picture(&picture);
    let place: Placement = Placement::default();
    let told = (picture.clone(), place.clone());
    effect(move || {
        let (at, room) = (fitted.get(), area.get());
        if room.0 > 0.0 && room.1 > 0.0 {
            *told.1.lock().unwrap() = [at.x / room.0, at.y / room.1, at.w / room.0, at.h / room.1];
            told.0.wake();
        }
    });

    let map = computed(move || state.with(|s| s.opts.keyboard == KeyboardMode::Map));
    let cursor = computed(move || state.with(|s| s.cursor.filter(|_| s.opts.show_remote_cursor)));
    let zoom = computed(move || state.with(|s| s.opts.zoom_cursor));
    let cursor_scale = move || if zoom.get() { (fitted.get().scale * pixel_ratio()).clamp(0.25, 8.0) } else { 1.0 };
    // A scroll bar for each way the screen is longer than the view.
    let bars = computed(move || {
        let (_, style, _, scroll) = shape.get();
        let (at, room) = (fitted.get(), area.get());
        let on = movable(style) && scroll == ScrollStyle::Bars;
        (on && at.w > room.0 + 0.5, on && at.h > room.1 + 0.5)
    });

    view()
        .flex_1()
        .min_h(px(0.0))
        .relative()
        .overflow_hidden()
        .bg(tokens::screen)
        .on_layout(move |b: &Bounds<Points>| area.set((b.size.width.0, b.size.height.0)))
        .on_mouse_move(move |e: &MouseEvent| {
            let at = (e.position.x.0, e.position.y.0);
            on_move(at.1);
            let Some(held) = drag.get_untracked() else { return };
            if e.pressed_button.is_none() {
                drag.set(None);
                return;
            }
            let (room, fitted) = (area.get_untracked(), fitted.get_untracked());
            let (room, len, now) = if held.down { (room.1, fitted.h, at.1) } else { (room.0, fitted.w, at.0) };
            let (_, travel) = thumb(room, len);
            let to = if travel > 0.0 { (held.from + (now - held.start) / travel).clamp(0.0, 1.0) } else { 0.0 };
            pan.update(|p| if held.down { p.1 = to } else { p.0 = to });
        })
        .on_mouse_up(move |_: &MouseEvent| drag.set(None))
        .child(surface(sessions, picture.clone(), place.clone(), area, fitted))
        .child(when(
            move || cursor.get().is_some(),
            move || {
                view()
                    .absolute()
                    .pointer_events(PointerEvents::None)
                    .left(move || px(cursor.get().map_or(0.0, |c| fitted.get().local(c.0, c.1).0) - cursor_scale()))
                    .top(move || px(cursor.get().map_or(0.0, |c| fitted.get().local(c.0, c.1).1) - cursor_scale()))
                    .w(move || px(14.0 * cursor_scale()))
                    .h(move || px(21.0 * cursor_scale()))
                    .child(arrow("fill='currentColor'").text_color(tokens::pointer))
                    .child(arrow("fill='none' stroke='currentColor' stroke-width='1'").text_color(tokens::pointer_edge))
            },
        ))
        .child(dynamic(move || input_view(session, map.get(), fitted, pointer)))
        .child(when(move || bars.get().0, move || bar(false, area, fitted, pan, drag)))
        .child(when(move || bars.get().1, move || bar(true, area, fitted, pan, drag)))
}

/// The picture itself: by the graphics card, or by the processor where there
/// is none to speak of.
fn surface(
    sessions: Sessions,
    picture: Arc<Picture>,
    place: Placement,
    area: Signal<(f32, f32)>,
    fitted: Memo<Fit>,
) -> impl IntoElement {
    let store = use_context::<Store>();
    let soft = computed(move || store.is_some_and(|s| s.graphics.get().by_processor()));
    let drawn = Arc::new(AtomicU64::new(0));
    if let Some(store) = store {
        watch(store, picture.clone(), drawn.clone());
    }
    dynamic(move || {
        let (picture, place, drawn) = (picture.clone(), place.clone(), drawn.clone());
        match (soft.get(), store) {
            (true, Some(store)) => soft::screen(
                picture,
                untracked(|| store.core()),
                move || {
                    let at = fitted.get_untracked();
                    [at.x, at.y, at.w, at.h]
                },
                move || area.get_untracked(),
                move || sessions.drawn(),
            )
            .into_element(),
            _ => gpu_view()
                .renderer(move || Renderer::new(Arc::clone(&picture), Arc::clone(&place)).counting(Arc::clone(&drawn)))
                .on_native_event(move |e: &NativeEvent| {
                    if &*e.name == "drawn" {
                        sessions.drawn();
                    }
                })
                .test_id("remote-picture")
                .absolute()
                .inset_0()
                .pointer_events(PointerEvents::None)
                .into_element(),
        }
    })
}

/// A picture that is due and stays undrawn while the window is in sight: the
/// card may be gone. Looked for again, and without one the processor draws.
fn watch(store: Store, picture: Arc<Picture>, drawn: Arc<AtomicU64>) {
    let jobs = Jobs::new();
    let last = stored((0_u64, 0_u32, None::<Instant>));
    let _ = set_interval(Duration::from_secs(1), move || {
        if store.graphics.get_untracked().by_processor() {
            return;
        }
        let now = drawn.load(Ordering::Relaxed);
        let due = !crate::screens::tray::out_of_sight() && picture.has_picture() && picture.version() > now;
        let look = last.with(|(before, stalls, looked)| {
            *stalls = if due && *before == now { *stalls + 1 } else { 0 };
            *before = now;
            let look = *stalls >= 2 && looked.is_none_or(|at| at.elapsed() > Duration::from_secs(30));
            if look {
                *looked = Some(Instant::now());
            }
            look
        });
        // Only the app that looked to begin with looks again.
        if look && store.core().graphics.get().is_some() {
            jobs.run(&store.core(), async { tokio::task::spawn_blocking(graphics::probe).await }, move |found| {
                if matches!(found, Some(Ok(found)) if found != Graphics::Card) {
                    store.graphics.set(Graphics::Nothing);
                }
            });
        }
    });
}

/// The layer that takes the keyboard and the mouse. Made anew when the
/// keyboard mode changes, since only translate mode listens for text.
fn input_view(session: Session, map: bool, fitted: Memo<Fit>, pointer: Signal<(f32, f32)>) -> View {
    let state = session.state;
    let focus = element_ref();
    // The keyboard is the screen's while nothing is asked over it.
    let wanted = computed(move || state.with(|s| s.connected && s.dialog.is_none() && !s.chat_open));
    effect(move || {
        if wanted.get() {
            focus.focus();
        }
    });
    // Sent back after a press over it: the picture's, unless the chat box was typing.
    session.on_keys_back(move || {
        if state.with_untracked(|s| s.connected && s.dialog.is_none() && !(s.chat_open && session.chatting.get())) {
            focus.focus();
        }
    });
    let at = move |x: f32, y: f32| fitted.get_untracked().remote(x, y);
    let layer = view()
        .absolute()
        .inset_0()
        .focusable(true)
        .element_ref(&focus)
        .test_id("remote-screen")
        .label(move || t!("window.remoteDesktop"))
        .capture_keys(if map { KeyCapture::All } else { command_keys() })
        .on_layout(move |_: &Bounds<Points>| {
            if wanted.get_untracked() {
                focus.focus();
            }
        })
        .on_key_down(move |e: &KeyEvent| {
            if !e.is_composing {
                session.key(key_in(e), true);
            }
        })
        .on_key_up(move |e: &KeyEvent| session.key(key_in(e), false))
        .on_focus(move || { session.chatting.replace(false); })
        .on_blur(move || session.release_all())
        .on_press_down(move |e: &PressEvent| {
            focus.focus();
            session.button(at(e.position.x.0, e.position.y.0), Button::Left, true);
        })
        .on_context_menu(move |e: &ContextMenuEvent| {
            // From the keyboard's menu key there is no release to follow.
            if e.pointer_type.is_some() {
                focus.focus();
                session.button(at(e.position.x.0, e.position.y.0), Button::Right, true);
            }
        })
        .on_mouse_up(move |e: &MouseEvent| {
            let Some(button) = e.button.map(button_of) else { return };
            let spot = at(e.position.x.0, e.position.y.0);
            // nsh says nothing when these go down (longbridge/nsh#9365), so a
            // click is all that reaches the other computer.
            if matches!(button, Button::Middle | Button::Back | Button::Forward) {
                session.button(spot, button, true);
            }
            session.button(spot, button, false);
        })
        .on_mouse_move(move |e: &MouseEvent| {
            pointer.set((e.position.x.0, e.position.y.0));
            if e.pressed_button.is_none() {
                session.lost_buttons();
            }
            if let Some(spot) = at(e.position.x.0, e.position.y.0) {
                session.pointer(spot);
            }
        })
        .on_wheel(move |e: &WheelEvent| {
            session.wheel(match e.delta {
                WheelDelta::Lines(l) => (l.x, l.y),
                WheelDelta::Points(p) => (p.x.0 / 40.0, p.y.0 / 40.0),
            });
        });
    if map { layer } else { layer.on_text_input(move |text: &str| session.text(text)) }
}

fn bar(down: bool, area: Signal<(f32, f32)>, fitted: Memo<Fit>, pan: Signal<(f32, f32)>, drag: Signal<Option<Drag>>) -> View {
    let lengths = move || {
        let (room, at) = (area.get(), fitted.get());
        if down { thumb(room.1, at.h) } else { thumb(room.0, at.w) }
    };
    let pos = move || if down { pan.get().1 } else { pan.get().0 };
    let knob = view().absolute().rounded_full().bg(tokens::screen_thumb);
    let knob = if down {
        knob.left(px(2.0)).w(px(BAR - 4.0)).top(move || px(pos() * lengths().1)).h(move || px(lengths().0))
    } else {
        knob.top(px(2.0)).h(px(BAR - 4.0)).left(move || px(pos() * lengths().1)).w(move || px(lengths().0))
    };
    let track = view().absolute().bg(tokens::screen_track).child(knob).on_press_down(move |e: &PressEvent| {
        let at = if down { e.position.y.0 } else { e.position.x.0 };
        let (length, travel) = lengths();
        let current = pos();
        let start = current * travel;
        // On the track beside the knob: jump there.
        let to = if at < start || at > start + length { ((at - length / 2.0) / travel.max(1.0)).clamp(0.0, 1.0) } else { current };
        pan.update(|p| if down { p.1 = to } else { p.0 = to });
        // The drag is followed across the whole view, whose origin differs
        // from the track's only across the bar.
        drag.set(Some(Drag { down, start: at, from: to }));
    });
    if down {
        track.top(px(0.0)).right(px(0.0)).bottom(px(BAR)).w(px(BAR))
    } else {
        track.left(px(0.0)).bottom(px(0.0)).right(px(BAR)).h(px(BAR))
    }
}

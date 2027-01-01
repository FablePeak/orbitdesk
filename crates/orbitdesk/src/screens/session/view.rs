//! The Sessions place: a tab for each open session, and the one in front
//! with the bar, the status, the chat and what it asks laid over it.

use std::time::Duration;

use nsh_base::{tab, tabs, theme};
use nsh_core::desktop::WindowAttributes;
use nsh_core::element::desktop::window;
use nsh_core::prelude::*;
use orbitdesk_proto::msg::SessionKind;

use super::{Call, Session, deck, dialogs, files, has_screen, screen, term, toolbar, tunnels};
use crate::screens::brand;
use crate::screens::store::{Place, Store, store};
use crate::ui::{self, Eased, Icon, Look, motion, radius, theme as tokens};

/// How far down the screen the bar reaches, with its hide button.
const BAR_ROOM: f32 = 140.0;
/// A session's own window as it opens, and the smallest it gets.
const OWN_SIZE: (f32, f32) = (1000.0, 700.0);
const OWN_MIN: (f32, f32) = (640.0, 440.0);

/// The Sessions place: every session.
pub fn sessions() -> View {
    place(None, "session.none", "session.noneHint")
}

/// The Files place: the file transfers among them.
pub fn file_sessions() -> View {
    place(Some(SessionKind::FileTransfer), "peer.transferFile", "files.noneHint")
}

/// The tabs of the sessions of one kind (or all) and the chosen one of them.
fn place(only: Option<SessionKind>, none_title: &'static str, none_hint: &'static str) -> View {
    let store = store();
    let all = store.sessions;
    let listed = computed(move || {
        let mut list = all.here();
        list.retain(|s| only.is_none_or(|kind| s.state.with_untracked(|state| state.kind) == kind));
        list
    });
    let none = computed(move || listed.with(|l| l.is_empty()));
    // The one in front, or the newest here when that is of another kind.
    let front = computed(move || {
        let id = all.front.get();
        listed.with(|l| l.iter().find(|s| s.id == id).or(l.last()).copied())
    });
    // The deck takes more than one.
    let decked = computed(move || all.deck.get() && listed.with(|l| l.len() > 1));
    // What is in front stays under the deck until that can be seen.
    let covered = computed(move || decked.get() && all.seen.get());
    // Stays with the window while the sessions and the places come and go.
    let on_top = store.on_top;
    view()
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .child(when(move || none.get(), move || empty(store, none_title, none_hint)))
        .child(when(
            move || !none.get(),
            move || strip(store, listed, front).style_when(move || store.full_screen.get(), |s| s.hidden()),
        ))
        .child(
            view()
                .flex_1()
                .min_h(px(0.0))
                .relative()
                // With no session, the words above have the whole place.
                .style_when(move || none.get(), |s| s.hidden())
                .child(dynamic(move || {
                    if covered.get() {
                        return view().into_element();
                    }
                    match front.get() {
                        Some(session) => in_front(store, session, on_top).into_element(),
                        None => view().into_element(),
                    }
                }))
                // Over the session while its pictures load, and for a moment
                // after it is left.
                .child(when(move || decked.get() || all.leaving.get(), move || deck::deck(store, listed, front))),
        )
}

fn empty(store: Store, title: &'static str, hint: &'static str) -> View {
    view().flex_1().items_center().justify_center().p_6().child(
        ui::panel()
            .test_id("empty-place")
            .w(px(400.0))
            .max_w(relative(1.0))
            .child(ui::title(move || t!(title)))
            .child(ui::note(move || t!(hint)))
            .child(
                view()
                    .flex_row()
                    .justify_end()
                    .child(ui::button(Look::Primary, || t!("rail.home"), move || store.place.set(Place::Home))),
            ),
    )
}

pub fn kind_icon(kind: SessionKind) -> Icon {
    match kind {
        SessionKind::Control => Icon::Screens,
        SessionKind::View => Icon::Eye,
        SessionKind::FileTransfer => Icon::Files,
        SessionKind::Terminal => Icon::Term,
        SessionKind::Tunnel => Icon::Tunnel,
        SessionKind::Camera => Icon::Cam,
    }
}

/// The tabs, with one background that slides to the one in front.
fn strip(store: Store, listed: Memo<Vec<Session>>, front: Memo<Option<Session>>) -> View {
    let row = tabs()
        .flex_row()
        .flex_none()
        .gap(px(4.0))
        .p(px(4.0))
        .rounded(px(14.0))
        .bg(tokens::rail)
        .indicator_style(|s| {
            s.top(px(4.0))
                .bottom(px(4.0))
                .rounded(px(radius::INNER))
                .bg(move || theme().card)
                .eased(motion::BASE)
        })
        .child(each(
            move || listed.get(),
            |s: &Session| s.id,
            move |item: ReadSignal<Session>, _| session_tab(store, item.get_untracked(), front),
        ));
    view()
        .flex_row()
        .flex_none()
        .items_center()
        .px(px(12.0))
        .py(px(8.0))
        .child(scroll().horizontal().flex_1().min_w(px(0.0)).child(row))
        .child(when(
            move || listed.with(|l| l.len() > 1),
            move || {
                let all = store.sessions;
                let button = ui::stage_toggle(
                    Icon::Screens,
                    || t!("session.all"),
                    move || all.deck.get(),
                    move || all.toggle_deck(),
                )
                .test_id("all-sessions");
                view().pl(px(8.0)).child(ui::tip(button, || t!("session.all").into()))
            },
        ))
}

fn session_tab(store: Store, session: Session, front: Memo<Option<Session>>) -> impl IntoElement {
    let all = store.sessions;
    let chosen = move || front.get().is_some_and(|s| s.id == session.id);
    let kind = session.state.with_untracked(|s| s.kind);
    let color = move || if chosen() { theme().foreground } else { tokens::stage_muted() };
    // The one in front is in sight, however many there are.
    let held = element_ref();
    let in_front = computed(chosen);
    effect(move || {
        if in_front.get() {
            after_answer(move || held.reveal(RevealOptions::default().vertical(ScrollAlignment::Nearest)));
        }
    });
    tab()
        .element_ref(&held)
        .selected(chosen)
        // Its own close button may have taken it already.
        .on_press(move |_: &()| {
            if all.get(session.id).is_some() {
                all.front.set(session.id);
                all.leave_deck();
                session.keys_back();
            }
        })
        .cursor_pointer()
        .flex_row()
        .flex_none()
        .items_center()
        .gap_2()
        .h(px(38.0))
        .pl(px(12.0))
        .pr(px(4.0))
        .rounded(px(radius::INNER))
        .focus_visible(|s| s.outline(px(3.0)).outline_color(move || theme().ring))
        .child(ui::icon::sized(kind_icon(kind), 16.0, 1.8).text_color(color))
        .child(
            text(move || session.label(store))
                .max_w(px(200.0))
                .truncate()
                .font_weight(FontWeight::MEDIUM)
                .transition_colors()
                .eased(motion::FAST)
                .text_color(color),
        )
        .child(
            ui::icon_button(Look::Quiet, Icon::X, || t!("common.close"), move || session.close(store))
                .w(px(30.0))
                .h(px(30.0)),
        )
}

/// A window for each session that has one of its own. Closing it closes the
/// session.
pub fn windows(store: Store) -> AnyElement {
    let all = store.sessions;
    each(
        move || {
            let apart = all.apart.get();
            let mut list = all.list.get();
            list.retain(|s| apart.contains(&s.id));
            list
        },
        |s: &Session| s.id,
        move |item: ReadSignal<Session>, _| own_window(store, item.get_untracked()),
    )
}

fn own_window(store: Store, session: Session) -> impl IntoElement {
    let mut attributes = WindowAttributes::default();
    attributes.min_size = Some(Some(size(px(OWN_MIN.0), px(OWN_MIN.1))));
    // A note may be wanted first.
    attributes.close_on_press = Some(false);
    window()
        .id(crate::screens::redraw::id(&format!("session-{}", session.id), store.redraws.get_untracked()))
        .title(move || format!("{} - {}", session.label(store), brand::name()))
        .default_size(size(px(OWN_SIZE.0), px(OWN_SIZE.1)))
        .attributes(attributes)
        .on_close_press(move |_| session.close(store))
        .content(move || {
            let on_top = signal(false);
            view()
                .flex_1()
                .relative()
                .bg(tokens::stage)
                .text_color(tokens::stage_foreground)
                .font_family("Be Vietnam Pro")
                .child(in_front(store, session, on_top))
                .child(session.toasts.layer())
        })
}

fn in_front(store: Store, session: Session, on_top: Signal<bool>) -> View {
    let state = session.state;
    let kind = state.with_untracked(|s| s.kind);
    let bar_open = signal(true);
    let live = computed(move || state.with(|s| s.connected && s.closed.is_none()));
    let chat = computed(move || state.with(|s| s.chat_open && s.connected));
    let on_move = move |y: f32| {
        if y > BAR_ROOM && bar_open.get_untracked() && store.cfg.with_untracked(|c| c.toolbar_unpinned) {
            bar_open.set(false);
        }
    };
    // What was asked over the session is gone: the keyboard goes back.
    let asked = computed(move || state.with(|s| (s.dialog.is_some(), s.chat_open)));
    let before = stored(asked.get_untracked());
    effect(move || {
        let now = asked.get();
        let was = before.replace(now);
        if (was.0 && !now.0) || (was.1 && !now.1) {
            session.keys_back();
        }
    });
    let body = match kind {
        _ if has_screen(kind) => screen::screen(store.sessions, session, on_move),
        SessionKind::FileTransfer => files::files_view(store, session),
        SessionKind::Terminal => term::terminal_view(session),
        // What is left: port forwarding.
        _ => tunnels::tunnels_view(session),
    };
    view()
        .flex_1()
        .min_h(px(0.0))
        .relative()
        .child(body)
        .child(when(
            move || has_screen(kind) && live.get(),
            move || toolbar::toolbar(store, session, bar_open, on_top),
        ))
        // Recording, the quality monitor and the like belong to a screen.
        .child(when(
            move || has_screen(kind),
            move || pills(session, move || live.get() && bar_open.get()),
        ))
        .child(key_warning(session))
        .child(when(move || chat.get(), move || chat_box(session)))
        .child(dialogs::connect_card(store, session))
        .child(dialogs::dialogs(store, session))
}

/// One thing true of the session now.
fn pill(which: Icon, words: impl Fn() -> String + 'static, color: fn() -> AdaptiveColor) -> View {
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .px(px(10.0))
        .py(px(5.0))
        .rounded_full()
        .bg(move || theme().card)
        .shadow(ui::drop_shadow())
        .child(ui::icon::sized(which, 14.0, 1.8).text_color(color))
        .child(text(words).text_size(px(13.0)).text_color(move || theme().card_foreground))
}

fn speed(bytes_per_sec: usize) -> String {
    if bytes_per_sec >= 1_000_000 {
        format!("{:.1} MB/s", bytes_per_sec as f32 / 1e6)
    } else {
        format!("{} KB/s", bytes_per_sec / 1000)
    }
}

fn danger() -> AdaptiveColor {
    theme().destructive
}

fn accent() -> AdaptiveColor {
    theme().primary
}

/// Recording, privacy, what is blocked, the call and the quality monitor,
/// top left, under the bar while it is shown.
fn pills(session: Session, under_bar: impl Fn() -> bool + 'static) -> View {
    let state = session.state;
    // Ticks once a second for the times and the rate.
    let tick = signal(0_u32);
    set_interval(Duration::from_secs(1), move || tick.update(|n| *n = n.wrapping_add(1)));
    let recording = computed(move || state.with(|s| s.recording.is_some()));
    let there = computed(move || state.with(|s| s.host_recording));
    let private = computed(move || state.with(|s| s.privacy));
    let blocked = computed(move || state.with(|s| s.blocked));
    let looking = computed(move || state.with(|s| s.opts.view_only && s.kind == SessionKind::Control));
    let call = computed(move || state.with(|s| s.call));
    let quiet = computed(move || state.with(|s| s.call_quiet));
    let monitor = computed(move || state.with(|s| s.opts.quality_monitor && s.connected));
    let numbers = move || {
        tick.get();
        state.with(|s| {
            // Nothing changed on that screen lately: no frames, no data.
            let idle = s.rate.at.is_none_or(|at| at.elapsed() > Duration::from_secs(2));
            let (fps, rate) = if idle { (0, 0) } else { (s.rate.fps, s.rate.bytes_per_sec) };
            let delay = s.delay.map(|d| format!("{d} ms")).unwrap_or_else(|| "…".into());
            t!("session.quality", fps = fps, speed = speed(rate), delay = delay, codec = toolbar::quality_words(s.quality)).to_string()
        })
    };
    view()
        .absolute()
        .top(move || px(if under_bar() { 96.0 } else { 10.0 }))
        .left(px(10.0))
        .items_start()
        .gap_2()
        .pointer_events(PointerEvents::None)
        .child(when(
            move || recording.get(),
            move || {
                pill(
                    Icon::Record,
                    move || {
                        tick.get();
                        let secs = state.with(|s| s.recording.as_ref().map_or(0, |(_, at)| at.elapsed().as_secs()));
                        t!("session.recordingFor", time = crate::recording::clock(secs as u32 * 1000)).to_string()
                    },
                    danger,
                )
            },
        ))
        .child(when(move || there.get(), move || pill(Icon::Record, || t!("session.recordedThere").to_string(), danger)))
        .child(when(move || private.get(), move || pill(Icon::ScreenOff, || t!("session.privacyPill").to_string(), accent)))
        .child(when(move || blocked.get(), move || pill(Icon::Keys, || t!("session.inputBlockedPill").to_string(), accent)))
        .child(when(move || looking.get(), move || pill(Icon::Eye, || t!("peer.viewOnly").to_string(), accent)))
        .child(when(
            move || call.get() != Call::None,
            move || {
                pill(
                    Icon::Mic,
                    move || if call.get() == Call::Calling { t!("session.calling") } else { t!("session.voiceCall") }.to_string(),
                    accent,
                )
            },
        ))
        // Why nothing else is heard from there.
        .child(when(move || call.get() == Call::On && quiet.get(), move || pill(Icon::Info, || t!("session.callQuiet").to_string(), accent)))
        .child(when(move || monitor.get(), move || pill(Icon::Info, numbers, accent)))
}

fn key_warning(session: Session) -> View {
    let state = session.state;
    let changed = computed(move || state.with(|s| s.key_changed && s.closed.is_none()));
    view().absolute().bottom(px(14.0)).left(px(14.0)).max_w(px(420.0)).pointer_events(PointerEvents::BoxNone).child(when(
        move || changed.get(),
        move || {
            ui::panel()
                .flex_row()
                .items_center()
                .p_3()
                .border_1()
                .border_color(move || theme().destructive)
                .child(ui::icon(Icon::Shield).text_color(move || theme().destructive))
                .child(text(|| t!("session.keyChanged")).flex_shrink(1.0))
        },
    ))
}

/// Text with the other person, bottom right.
fn chat_box(session: Session) -> View {
    let state = session.state;
    let draft = signal(String::new());
    let send = move || {
        session.say(draft.get_untracked());
        draft.set(String::new());
    };
    // It takes the keyboard as it appears.
    session.chatting.replace(true);
    let field = element_ref();
    session.on_keys_back(move || {
        if session.chatting.get() && state.with_untracked(|s| s.chat_open && s.dialog.is_none()) {
            field.focus();
        }
    });
    // The newest line is the one read.
    let end = element_ref();
    let lines = computed(move || state.with(|s| s.chat.len()));
    effect(move || {
        lines.get();
        after_answer(move || end.scroll_to_end(false));
    });
    let log = scroll()
        .element_ref(&end)
        .flex_1()
        .min_h(px(0.0))
        .child(when(
            move || state.with(|s| s.chat.is_empty()),
            || ui::note(|| t!("session.chatHint")).p_3(),
        ))
        .child(each(
            move || state.with(|s| s.chat.iter().cloned().enumerate().collect::<Vec<_>>()),
            |(i, _)| *i,
            move |item: ReadSignal<(usize, super::ChatLine)>, _| {
                let line = item.get_untracked().1;
                let mine = line.mine;
                view()
                    .flex_row()
                    .px_3()
                    .py(px(3.0))
                    .style_when(move || mine, |s| s.justify_end())
                    .child(
                        view()
                            .max_w(px(220.0))
                            .px_3()
                            .py(px(6.0))
                            .rounded(px(radius::CONTROL))
                            .bg(move || if mine { theme().primary } else { theme().secondary })
                            .child(
                                text(line.text)
                                    .text_color(move || if mine { theme().primary_foreground } else { theme().secondary_foreground }),
                            ),
                    )
            },
        ));
    view()
        .absolute()
        .bottom(px(16.0))
        .right(px(16.0))
        .w(px(300.0))
        .h(px(380.0))
        .max_h(relative(0.9))
        .rounded(px(radius::PANEL))
        .bg(move || theme().card)
        .text_color(move || theme().card_foreground)
        .shadow(ui::drop_shadow())
        .test_id("chat")
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .pl(px(14.0))
                .pr(px(4.0))
                .py(px(2.0))
                .child(ui::subtitle(|| t!("session.chat")))
                .child(ui::icon_button(Look::Quiet, Icon::X, || t!("common.close"), move || session.show_chat(false))),
        )
        .child(ui::separator())
        .child(log)
        .child(
            view().p_2().child(
                ui::text_box(draft)
                    .element_ref(&field)
                    .on_focus(move || { session.chatting.replace(true); })
                    .label(|| t!("session.typeMessage"))
                    .placeholder(|| t!("session.typeMessage"))
                    .auto_focus(true)
                    .test_id("chat-message")
                    .on_submit(move |_: &str| send())
                    // The chat stays, and the keyboard is the screen's again.
                    .on_key_press(move |key: &str| {
                        if key == "Escape" {
                            session.chatting.replace(false);
                            session.keys_back();
                        }
                    }),
            ),
        )
}

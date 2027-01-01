//! Who wants in and who is in: answer a request, take back permissions while
//! connected, chat, answer a call, disconnect. One tab per person.

use std::collections::HashMap;
use std::time::Duration;

use nsh_base::{checkbox, tab, tabs, theme};
use nsh_core::element::{LinkedSignal, linked_signal};
use nsh_core::prelude::*;
use orbitdesk_proto::msg::{Permissions, SessionKind};

use super::store::{Store, store};
use crate::core::{Call, CoreRef};
use crate::ui::{self, Eased, Icon, Look, motion, radius};

/// One person, asking or connected, as the screen reads them.
#[derive(Clone, PartialEq)]
pub(super) struct Person {
    pub(super) session: String,
    who: String,
    /// Their account on the server, which the server vouches for.
    user: Option<String>,
    kind: SessionKind,
    ask: bool,
    perms: Permissions,
    /// The most the session could do.
    allowed: Permissions,
    seconds: u64,
    /// Lines of chat: whether written here, and the words.
    chat: Vec<(bool, String)>,
    privacy: bool,
    blocked: bool,
    /// Recorded by them, and recorded here.
    recording: (bool, bool),
    call: Call,
}

/// Everyone asking or in; `accepting` is one let in and not listed yet.
fn people(core: &CoreRef, accepting: Option<Person>) -> Vec<Person> {
    let state = core.state.lock().unwrap();
    let asking = state.asks.iter().map(|a| Person {
        session: a.session.clone(),
        who: a.who.clone(),
        user: a.user.clone(),
        kind: a.kind,
        ask: true,
        perms: a.perms,
        allowed: Permissions::NONE,
        seconds: 0,
        chat: Vec::new(),
        privacy: false,
        blocked: false,
        recording: (false, false),
        call: Call::None,
    });
    let connected = state.incoming.iter().map(|i| Person {
        session: i.session.clone(),
        who: i.who.clone(),
        user: i.user.clone(),
        kind: i.kind,
        ask: false,
        perms: *i.perms.lock().unwrap(),
        allowed: i.allowed,
        seconds: i.started.elapsed().as_secs(),
        chat: i.chat.iter().map(|l| (l.mine, l.text.clone())).collect(),
        privacy: i.privacy,
        blocked: i.blocked,
        recording: (i.recording, i.host_recording),
        call: i.call,
    });
    let mut all: Vec<Person> = asking.chain(connected).collect();
    if let Some(person) = accepting.filter(|a| all.iter().all(|p| p.session != a.session)) {
        all.push(person);
    }
    all
}

type Field = fn(&mut Permissions) -> &mut bool;

/// The permissions the person here can give and take back while connected.
const PERMS: [(&str, Field); 10] = [
    ("perm.keyboardMouse", |p| &mut p.input),
    ("perm.clipboard", |p| &mut p.clipboard),
    ("perm.sound", |p| &mut p.audio),
    ("perm.files", |p| &mut p.file_transfer),
    ("perm.tunnel", |p| &mut p.tunnel),
    ("perm.recording", |p| &mut p.recording),
    ("perm.privacyMode", |p| &mut p.privacy),
    ("toolbar.blockInput", |p| &mut p.block_input),
    ("perm.printer", |p| &mut p.printer),
    ("perm.restart", |p| &mut p.actions),
];

fn has(mut perms: Permissions, field: Field) -> bool {
    *field(&mut perms)
}

/// Lets a column give way on a short page. A window that fits its content
/// needs every part at its full height, or it measures them as nothing.
fn gives_way(view: View, fitted: bool) -> View {
    if fitted { view } else { view.flex_shrink(1.0).min_h(px(0.0)) }
}

/// How many lines of chat the other side has written.
fn heard(p: &Person) -> usize {
    p.chat.iter().filter(|(mine, _)| !mine).count()
}

/// Who asks and who is in; `fitted` in a window as tall as this.
pub fn incoming(fitted: bool) -> View {
    let store = store();
    // Counts the seconds connected.
    let clock = signal(0u32);
    let _ = set_interval(Duration::from_secs(1), move || clock.update(|c| *c += 1));
    let list = computed(move || {
        let _ = (clock.get(), store.changes.get());
        people(&store.core(), store.accepting.get())
    });
    // A new request comes to the front, so it isn't missed behind another;
    // the one last asked about stays there once answered.
    let asked = stored(None::<String>);
    let newest_ask = computed(move || {
        if let Some(session) = list.with(|l| l.iter().rev().find(|p| p.ask).map(|p| p.session.clone())) {
            asked.with(|a| *a = Some(session));
        }
        asked.get()
    });
    let chosen = linked_signal(move || newest_ask.get());
    let shown = computed(move || {
        list.with(|l| {
            let pick = chosen.get();
            l.iter().find(|p| Some(&p.session) == pick.as_ref()).or_else(|| l.first()).map(|p| p.session.clone())
        })
    });
    let page = view();
    let page = if fitted {
        page
    } else {
        // With nobody there, the words stand in the middle like any empty place.
        page.flex_1().min_h(px(0.0)).style_when(move || list.with(|l| l.is_empty()), |s| s.justify_center())
    };
    // Whose chat box is being written in here.
    let seen = store.chat_seen;
    let typing = signal(None::<String>);
    effect(move || {
        let Some(session) = shown.get() else { return };
        let Some(lines) = list.with(|l| l.iter().find(|p| p.session == session).map(heard)) else { return };
        if seen.with_untracked(|s| s.get(&session) != Some(&lines)) {
            seen.update(|s| {
                s.insert(session, lines);
            });
        }
    });
    // A call or a message comes to the front as a request does, unless that
    // would take the card from someone writing in it: then its tab has a dot.
    let news = stored(HashMap::<String, (bool, usize)>::new());
    effect(move || {
        let now: Vec<_> = list.with(|l| l.iter().map(|p| (p.session.clone(), (p.call == Call::Ringing, heard(p)))).collect());
        for (session, (ringing, lines)) in now {
            // Opened anew, what hasn't been read yet is the news.
            let (rang, had) = news
                .with(|n| n.insert(session.clone(), (ringing, lines)))
                .unwrap_or_else(|| (false, seen.with_untracked(|s| s.get(&session).copied().unwrap_or(0))));
            let writing = typing.get_untracked().is_some_and(|in_use| shown.get_untracked() == Some(in_use));
            if (ringing && !rang || lines > had) && !writing {
                chosen.set(Some(session));
            }
        }
    });
    page.test_id(if fitted { "incoming-small" } else { "incoming-page" })
        .items_center()
        .p_5()
        .gap_3()
        .child(when(move || list.with(|l| l.len() > 1), move || people_tabs(list, shown, chosen, seen)))
        .child(when(
            move || list.with(|l| l.is_empty()),
            || {
                ui::panel()
                    .w(px(420.0))
                    .items_center()
                    .child(ui::icon(Icon::Ask))
                    .child(text(|| t!("incoming.nobody")).test_id("nobody"))
            },
        ))
        .child(dynamic(move || match shown.get() {
            Some(session) => person(store, list, session, fitted, typing).into_element(),
            None => view().into_element(),
        }))
}

fn people_tabs(
    list: Memo<Vec<Person>>,
    shown: Memo<Option<String>>,
    chosen: LinkedSignal<Option<String>>,
    seen: Signal<HashMap<String, usize>>,
) -> impl IntoElement {
    tabs().flex_row().flex_wrap().gap_1().child(each(
        move || list.get(),
        |p: &Person| p.session.clone(),
        move |p: ReadSignal<Person>, _| {
            let session = p.with_untracked(|p| p.session.clone());
            let selected = {
                let session = session.clone();
                move || shown.get().as_deref() == Some(session.as_str())
            };
            // "name (123 456 789)" shows as "name".
            let short = move || p.with(|p| p.who.split(" (").next().unwrap_or(&p.who).chars().take(16).collect::<String>());
            tab()
                .selected(selected.clone())
                .on_press(move |_: &()| chosen.set(Some(session.clone())))
                .cursor_pointer()
                .flex_row()
                .items_center()
                .gap_2()
                .h(px(38.0))
                .px_3()
                .rounded(px(radius::INNER))
                .bg(ui::theme::rail)
                .style_when(selected, |s| s.bg(move || theme().card).text_color(move || theme().foreground))
                .focus_visible(|s| s.outline(px(3.0)).outline_color(move || theme().ring))
                // Something there to answer or to read.
                .child(when(
                    move || p.with(|p| p.ask || p.call == Call::Ringing || heard(p) > seen.with(|s| s.get(&p.session).copied().unwrap_or(0))),
                    || view().size(px(7.0)).rounded_full().bg(move || theme().primary).test_id("tab-dot"),
                ))
                .child(text(short).whitespace_nowrap())
        },
    ))
}

/// What the person wants, or how long they have been in.
fn doing(p: &Person) -> String {
    if !p.ask {
        let s = p.seconds;
        return t!("incoming.connectedFor", time = format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60));
    }
    match p.kind {
        SessionKind::FileTransfer => t!("incoming.wants.files"),
        SessionKind::View => t!("incoming.wants.view"),
        SessionKind::Camera => t!("incoming.wants.camera"),
        SessionKind::Terminal => t!("incoming.wants.terminal"),
        SessionKind::Tunnel => t!("incoming.wants.tunnel"),
        _ => t!("incoming.wants.control"),
    }
}

/// What saying yes to the request would give away.
fn warning(p: &Person) -> String {
    match p.kind {
        SessionKind::FileTransfer => t!("incoming.warningFiles"),
        SessionKind::Terminal => t!("incoming.warningTerminal"),
        SessionKind::Tunnel => t!("incoming.warningTunnel"),
        SessionKind::Camera => t!("incoming.warningCamera"),
        SessionKind::Control if p.perms.input => t!("incoming.warningControl"),
        _ => t!("incoming.warning"),
    }
}

/// Keeps a press that may have come through a session from giving anything to
/// a session: the other side can work this window as well as the person here.
#[derive(Clone, Copy)]
struct Guard {
    store: Store,
    /// A press was just taken for theirs; the card says so.
    refused: Signal<bool>,
    owner: Owner,
}

impl Guard {
    /// Whether the press being handled is the person's here.
    fn own(self) -> bool {
        let theirs = self.store.core().pressed.lately();
        let refused = self.refused;
        refused.set(theirs);
        if theirs {
            self.owner.run(move || {
                let _ = set_timeout(Duration::from_secs(5), move || refused.set(false));
            });
        }
        !theirs
    }
}

/// The card of the person with `session`.
fn person(store: Store, list: Memo<Vec<Person>>, session: String, fitted: bool, typing: Signal<Option<String>>) -> impl IntoElement {
    let found = {
        let session = session.clone();
        computed(move || list.with(|l| l.iter().find(|p| p.session == session).cloned()))
    };
    let read = move |f: fn(&Person) -> String| move || found.with(|p| p.as_ref().map(f).unwrap_or_default());
    let is = move |f: fn(&Person) -> bool| move || found.with(|p| p.as_ref().is_some_and(f));
    let id = stored(session);
    let guard = Guard { store, refused: signal(false), owner: Owner::current() };
    // Said yes, and the session is on its way: nothing more to press.
    let let_in = move || store.accepting.with(|a| a.as_ref().is_some_and(|a| a.session == id.get()));
    gives_way(ui::panel(), fitted)
        .w(px(460.0))
        .max_w(relative(1.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_3()
                .child(
                    view()
                        .size(px(48.0))
                        .flex_none()
                        .rounded_full()
                        .items_center()
                        .justify_center()
                        .bg(move || theme().primary)
                        .child(
                            text(read(|p| {
                                p.who.chars().find(|c| c.is_alphanumeric()).map_or("?".into(), |c| c.to_uppercase().to_string())
                            }))
                            .text_size(px(21.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(move || theme().primary_foreground),
                        ),
                )
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.0))
                        // "name (123 456 789)": the ID gets its own line, or a
                        // long name pushes it out of sight.
                        .child(ui::subtitle(read(|p| p.who.split_once(" (").map_or(p.who.as_str(), |w| w.0).to_string())).truncate())
                        .child(when(is(|p| p.who.contains(" (")), move || {
                            ui::note(read(|p| p.who.split_once(" (").map_or("", |w| w.1.trim_end_matches(')')).to_string())).tabular_nums()
                        }))
                        .child(when(is(|p| p.user.is_some()), move || {
                            view().flex_row().items_center().gap_1().child(ui::icon(Icon::Shield)).child(ui::note(move || {
                                t!("incoming.signedInAs", user = found.with(|p| p.as_ref().and_then(|p| p.user.clone()).unwrap_or_default()))
                            }))
                        }))
                        .child(ui::note(read(doing)).tabular_nums().test_id("doing")),
                ),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_1()
                .child(when(is(|p| p.privacy), || chip(Icon::ScreenOff, || t!("incoming.privacyNotice"))))
                .child(when(is(|p| p.blocked), || chip(Icon::Keys, || t!("incoming.inputBlocked"))))
                .child(when(is(|p| p.recording.0), || chip(Icon::Record, || t!("incoming.theyRecord"))))
                .child(when(is(|p| p.recording.1), || chip(Icon::Record, || t!("incoming.recordedHere")))),
        )
        .child(when(is(|p| p.ask), move || {
            view()
                .gap_3()
                .child(ui::note(read(warning)))
                .child(
                    view()
                        .flex_row()
                        .gap_2()
                        .child(
                            ui::button(Look::Primary, || t!("incoming.accept"), move || {
                                if !guard.own() {
                                    return;
                                }
                                if let Some(person) = found.with_untracked(|p| p.clone()) {
                                    store.accept(person);
                                }
                                store.core().answer(&id.get(), true);
                                store.refresh();
                            })
                            .flex_1()
                            .disabled(let_in)
                            .test_id("accept"),
                        )
                        .child(
                            ui::button(Look::Danger, || t!("incoming.dismiss"), move || {
                                store.core().answer(&id.get(), false);
                                store.refresh();
                            })
                            .flex_1()
                            .disabled(let_in)
                            .test_id("dismiss"),
                        ),
                )
        }))
        .child(when(is(|p| !p.ask), move || connected(guard, found, id, fitted, typing)))
        .child(when(move || guard.refused.get(), || {
            ui::note(|| t!("incoming.pressAgain")).text_center().test_id("press-again")
        }))
        .child(ui::note(|| t!("incoming.encrypted")).self_center())
}

/// A state worth noticing.
fn chip(which: Icon, words: fn() -> String) -> View {
    view()
        .flex_row()
        .items_center()
        .gap_1()
        .px_2()
        .h(px(26.0))
        .rounded_full()
        .bg(move || theme().secondary)
        .child(ui::icon::sized(which, 14.0, 1.8).text_color(move || theme().primary))
        .child(text(words).text_size(px(12.0)))
}

/// Permissions, chat, the call and Disconnect.
fn connected(guard: Guard, found: Memo<Option<Person>>, id: Stored<String>, fitted: bool, typing: Signal<Option<String>>) -> View {
    let store = guard.store;
    let allowed = computed(move || found.with(|p| p.as_ref().map_or(Permissions::NONE, |p| p.allowed)));
    let grid = dynamic(move || {
        let allowed = allowed.get();
        // A terminal, say, has nothing here to give: no heading over nothing.
        if !PERMS.iter().any(|(_, f)| has(allowed, *f)) {
            return view().hidden();
        }
        let switches = view().flex_row().flex_wrap().gap_2().children(PERMS.into_iter().filter(move |(_, f)| has(allowed, *f)).map(
            move |(key, field)| {
                let on = move || found.with(|p| p.as_ref().is_some_and(|p| has(p.perms, field)));
                checkbox()
                    .cursor_pointer()
                    .checked(on)
                    .on_change(move |next: &bool| {
                        // Taking back is always done; giving only by the person here.
                        if *next && !guard.own() {
                            return;
                        }
                        let Some(mut perms) = found.with_untracked(|p| p.as_ref().map(|p| p.perms)) else { return };
                        *field(&mut perms) = *next;
                        store.core().set_perms(&id.get(), perms);
                        store.refresh();
                    })
                    .accessibility_label(move || Some(t!(key).into()))
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .h(px(36.0))
                    .px_3()
                    .rounded(px(radius::INNER))
                    .border_1()
                    .border_color(move || theme().border)
                    .style_when(on, |s| s.bg(move || theme().secondary))
                    .hover(|s| s.bg(move || theme().accent))
                    .focus_visible(|s| s.outline(px(3.0)).outline_color(move || theme().ring))
                    .transition_colors()
                    .eased(motion::FAST)
                    .child(ui::icon::sized(Icon::Tick, 14.0, 2.2).opacity(move || if on() { 1.0_f32 } else { 0.0 }))
                    .child(text(move || t!(key)).text_size(px(13.0)).whitespace_nowrap())
            },
        ));
        view().gap_3().child(ui::note(|| t!("perm.title"))).child(switches)
    });
    let call = move || found.with(|p| p.as_ref().map_or(Call::None, |p| p.call));
    let hang_up = move |accept: bool| {
        store.core().incoming_call(&id.get(), accept);
        store.refresh();
    };
    gives_way(view(), fitted)
        .gap_3()
        .child(grid)
        .child(when(move || allowed.get().chat(), move || chat(store, found, id, fitted, typing)))
        .child(when(move || call() != Call::None, move || {
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(ui::icon(Icon::Mic).text_color(move || theme().primary))
                .child(
                    text(move || {
                        if call() == Call::Ringing { t!("incoming.wantsCall") } else { t!("session.voiceCall") }
                    })
                    .flex_1(),
                )
                .child(when(move || call() == Call::Ringing, move || {
                    // Answering opens the microphone here to them.
                    ui::button(Look::Primary, || t!("incoming.answer"), move || {
                        if guard.own() {
                            hang_up(true);
                        }
                    })
                }))
                .child(ui::button(
                    Look::Danger,
                    move || if call() == Call::Ringing { t!("incoming.decline") } else { t!("incoming.hangUp") },
                    move || hang_up(false),
                ))
        }))
        .child(
            ui::button(Look::Danger, || t!("incoming.disconnect"), move || {
                let session = id.get();
                let core = store.core();
                let state = core.state.lock().unwrap();
                if let Some(i) = state.incoming.iter().find(|i| i.session == session) {
                    i.disconnect();
                }
            })
            .test_id("disconnect"),
        )
}

fn chat(store: Store, found: Memo<Option<Person>>, id: Stored<String>, fitted: bool, typing: Signal<Option<String>>) -> View {
    let typed = signal(String::new());
    let focused = signal(false);
    effect(move || {
        let writing = focused.get() || typed.with(|t| !t.trim().is_empty());
        typing.set(writing.then(|| id.get()));
    });
    let send = move || {
        let words = typed.get_untracked().trim().to_string();
        if words.is_empty() {
            return;
        }
        typed.set(String::new());
        store.core().incoming_chat(&id.get(), words);
        store.refresh();
    };
    let lines = computed(move || found.with(|p| p.as_ref().map(|p| p.chat.clone()).unwrap_or_default()));
    // The newest line is the one read.
    let end = element_ref();
    let count = computed(move || lines.with(|l| l.len()));
    effect(move || {
        count.get();
        after_answer(move || end.scroll_to_end(false));
    });
    gives_way(view(), fitted)
        .gap_2()
        .child(
            scroll().element_ref(&end).h(px(150.0)).flex_shrink(1.0).rounded(px(radius::CONTROL)).bg(move || theme().secondary).child(
                view()
                    .p_3()
                    .gap_2()
                    .child(when(
                        move || lines.with(|l| l.is_empty()),
                        || ui::note(|| t!("incoming.chatEmpty")),
                    ))
                    .child(dynamic(move || {
                        view().gap_2().children(lines.get().into_iter().map(|(mine, words)| {
                            view().flex_row().style_when(move || mine, |s| s.justify_end()).child(
                                text(words)
                                    .max_w(px(280.0))
                                    .px_3()
                                    .py(px(6.0))
                                    .rounded(px(radius::CONTROL))
                                    .bg(move || if mine { theme().primary } else { theme().card })
                                    .text_color(move || if mine { theme().primary_foreground } else { theme().foreground }),
                            )
                        }))
                    })),
            ),
        )
        .child(
            ui::text_box(typed)
                .label(|| t!("incoming.reply"))
                .placeholder(|| t!("incoming.reply"))
                .test_id("reply")
                .on_focus(move || focused.set(true))
                .on_blur(move || focused.set(false))
                .on_submit(move |_: &str| send()),
        )
}

//! Home: connect to a computer, this computer's ID and password, and the
//! computers known here.

use nsh_base::theme;
use nsh_core::animation::MotionSpec;
use nsh_core::element::set_clipboard_text;
use nsh_core::prelude::*;
use orbitdesk_proto::msg::{RemoteAction, SessionKind};

use super::browse;
use super::browse_view;
use super::job::Jobs;
use super::peers::{Computer, Tab, from_book, known, matching, tag_match};
use super::scene::{self, Body};
use super::store::{Place, Store, store};
use crate::books::Which;
use crate::config::{Accept, Config, SceneMode};
use crate::core::Link;
use crate::ui::Toasts;
use crate::ui::{self, Entry, Icon, Look, motion, radius, toasts};

/// The width of the two panels, narrower in a small window.
fn dock_width() -> Points {
    if nsh_core::element::window().width < px(1000.0) { px(300.0) } else { px(330.0) }
}

/// Below this the card is narrow and its other actions are icons only.
fn small() -> bool {
    let window = nsh_core::element::window();
    window.width < px(1000.0) || window.height < px(660.0)
}

/// Too short for the two panels at their usual spacing.
fn short() -> bool {
    nsh_core::element::window().height < px(660.0)
}

fn card_width() -> Points {
    if small() { px(252.0) } else { px(362.0) }
}

/// What Home was left with; the store keeps it.
#[derive(Clone, Copy)]
struct State {
    target: Signal<String>,
    query: Signal<String>,
    chosen: Signal<Option<String>>,
    /// The keyboard is on the plate.
    keyed: Signal<bool>,
    /// How far down the bar over the plate reaches.
    bar: Signal<f32>,
    /// The room the chosen one's card takes of the plate's corner.
    corner: Signal<(f32, f32)>,
}

pub fn home() -> View {
    let store = store();
    let browse = store.browse;
    let state = State {
        target: browse.target,
        query: browse.query,
        chosen: browse.chosen,
        keyed: signal(false),
        bar: signal(0.0),
        corner: signal((0.0, 0.0)),
    };
    // A custom client for one direction only has nothing of the other: one
    // that takes sessions, no computers to open; one that opens them, no ID
    // and password to give.
    let takes_only = computed(move || store.cfg.with(|c| !c.outgoing_allowed()));
    let opens_only = computed(move || store.cfg.with(|c| c.outgoing_only()));
    if !takes_only.get_untracked() {
        store.core().query_online();
    }
    let tab = store.browse.tab;
    if tab.get_untracked().hidden(&store.cfg.get_untracked()) {
        tab.set(Tab::Recent);
    }
    if tab.get_untracked() == Tab::Discovered && !takes_only.get_untracked() {
        browse::scan(store);
    }
    // The scene needs shaders and the setting; the list has the same actions.
    let drawable = scene::available();
    let can_orbit = computed(move || drawable && store.graphics.get().plate() && store.cfg.get().scene != SceneMode::Off);
    let orbit = computed(move || can_orbit.get() && store.orbit.get());
    let (id_dialog, change) = super::settings::change_id(store, Jobs::new(), toasts());
    // What is there when Home opens comes in with the page; only a change
    // between the plate and the list moves them by themselves.
    let switched = stored(false);
    Jobs::new().later(async move {
        switched.replace(true);
    });
    view()
        .flex_1()
        .relative()
        .style_when(super::shell::narrow, |s| s.flex_col())
        .style_when(|| !super::shell::narrow(), |s| s.flex_row())
        // By itself the column of panels stands in the middle.
        .style_when(move || takes_only.get(), |s| s.justify_center())
        // First, so the panels lie over it. In a narrow window it has its own
        // room under them instead.
        .perspective(px(1400.0))
        .child(when(
            move || orbit.get() && !super::shell::narrow() && !takes_only.get(),
            move || comes_in(view().absolute().inset_0().child(plate(state)), switched, motion::tilt_up()),
        ))
        .child(dock(state, change, takes_only, opens_only))
        .child(when(
            move || !takes_only.get(),
            move || computers(state, can_orbit, orbit, switched),
        ))
        // Over everything, while there is a question.
        .child(browse_view::dialogs(store))
        .child(id_dialog)
}

fn copy(toasts: Toasts, words: SharedString, said: &'static str) {
    let _ = set_clipboard_text(words.to_string());
    toasts.say(t!(said));
}

/// `id` as it can be dialed; says so when it can't.
fn dialable(store: Store, id: &str) -> Option<String> {
    let id = id.trim();
    if orbitdesk_proto::id::normalize(id).is_none() && crate::controller::parse_direct(id).is_none() {
        store.toasts.say(t!("id.enterIdOrIp"));
        return None;
    }
    Some(id.to_string())
}

/// Opens a session with `id`, or says what is wrong with it.
fn connect(store: Store, id: &str, kind: SessionKind) {
    if let Some(id) = dialable(store, id) {
        super::session::open(store, id, String::new(), kind);
    }
}

/// The kinds of session besides control, unless the organization hid them.
fn other_kinds(store: Store) -> Vec<(Icon, &'static str, SessionKind)> {
    let cfg = store.cfg.get_untracked();
    [
        (Icon::Files, "peer.transferFile", SessionKind::FileTransfer, ""),
        (Icon::Eye, "peer.viewOnly", SessionKind::View, ""),
        (Icon::Tunnel, "peer.tunneling", SessionKind::Tunnel, "hide-toolbar-tcp-tunneling"),
        (Icon::Term, "peer.terminal", SessionKind::Terminal, "hide-toolbar-terminal"),
        (Icon::Cam, "peer.camera", SessionKind::Camera, "hide-toolbar-view-camera"),
    ]
    .into_iter()
    .filter(|(_, _, _, flag)| flag.is_empty() || !cfg.flag(flag))
    .map(|(i, key, kind, _)| (i, key, kind))
    .collect()
}

/// The room the panels' shadows need beyond the dock's right padding.
const SHADE: f32 = 16.0;

fn dock(
    state: State,
    change: impl Fn() + Copy + 'static,
    takes_only: Memo<bool>,
    opens_only: Memo<bool>,
) -> impl IntoElement {
    // The plate lies under this column: where no panel is, the pointer goes
    // through to it. Beside the computers it reaches into their padding, or
    // it would cut the panels' shadows off.
    scroll()
        .test_id("dock")
        .flex_none()
        .pointer_events(PointerEvents::BoxNone)
        .style_when(|| !super::shell::narrow(), |s| s.w(px(dock_width().0 + SHADE)).mr(px(-SHADE)))
        .child(
            view()
                .p_5()
                .pr_2()
                .gap_3()
                // Closer together in a low window, so that the status line
                // under the panels is in sight.
                .style_when(short, |s| s.p_3().pr_2().gap_2())
                .style_when(|| !super::shell::narrow(), |s| s.pr(px(8.0 + SHADE)))
                .pointer_events(PointerEvents::BoxNone)
                .child(when(move || !takes_only.get(), move || control_panel(state)))
                .child(when(move || !opens_only.get(), move || desk_panel(change)))
                .child(status_line()),
        )
}

fn control_panel(state: State) -> impl IntoElement {
    let store = store();
    let target = state.target;
    let go = move || connect(store, &target.get_untracked(), SessionKind::Control);
    let more = ui::menu(
        ui::icon_button(Look::Soft, Icon::Down, || t!("home.moreWays"), || {}),
        move || {
            let mut entries: Vec<Entry> = other_kinds(store)
                .into_iter()
                .map(|(i, key, kind)| Entry::new(i, t!(key), move || connect(store, &target.get_untracked(), kind)))
                .collect();
            // Remote Desktop goes over a tunnel, so it is hidden with them.
            if !store.cfg.with_untracked(|c| c.flag("hide-toolbar-tcp-tunneling")) {
                entries.push(Entry::new(Icon::Screens, t!("peer.rdp"), move || {
                    if let Some(id) = dialable(store, &target.get_untracked()) {
                        super::session::open_remote_desktop(store, id, String::new());
                    }
                }));
            }
            entries
        },
    );
    ui::panel()
        .test_id("control-panel")
        .style_when(short, |s| s.p_4().gap_2())
        .child(ui::title(|| t!("home.control")))
        .child(
            ui::text_box(target)
                .placeholder(|| t!("home.enterRemoteId"))
                .label(|| t!("home.enterRemoteId"))
                .test_id("remote-id")
                .tabular_nums()
                .on_submit(move |_: &str| go()),
        )
        .child(
            view()
                .flex_row()
                .gap(px(6.0))
                .child(ui::button(Look::Primary, || t!("peer.connect"), go).flex_1().test_id("connect"))
                .child(more),
        )
}

fn labelled_value(label: &'static str) -> Text {
    ui::note(move || t!(label))
}

/// A name with its buttons beside it. The buttons reach a little past the line
/// into the empty room above and below, so that the two whole lines the values
/// now have don't push the status line out of a small window, and into the
/// panel's margin, which leaves a long name its one line. A name that is longer
/// still takes two, and keeps clear of what is above and under it.
fn head(name: &'static str, buttons: impl IntoElement) -> View {
    view()
        .flex_row()
        .items_center()
        .min_h(px(32.0))
        .mr(px(-8.0))
        .child(labelled_value(name).flex_1().py(px(4.0)))
        .child(view().flex_row().my(px(-6.0)).child(buttons))
}

fn desk_panel(change: impl Fn() + Copy + 'static) -> impl IntoElement {
    let store = store();
    let toasts = toasts();
    let pretty = move || {
        let id = store.id.get();
        if id.is_empty() { "…".into() } else { SharedString::from(orbitdesk_proto::id::pretty(&id)) }
    };
    // The ID and the password each have a whole line, so that neither is ever
    // cut; what can be done with them is beside their names. A long one is
    // smaller, and goes onto a second line if it is too wide even so.
    let big = |value: Box<dyn Fn() -> SharedString>, long: Box<dyn Fn() -> bool>| {
        text(value)
            .text_size(px(27.0))
            .font_weight(FontWeight::BOLD)
            .tabular_nums()
            .style_when(long, |s| s.text_size(px(22.0)))
    };
    // The one-time password a visitor can type: nothing when none is accepted.
    let otp = move || {
        let cfg = store.cfg.get();
        let accepted = cfg.accept_mode() != Accept::Click && cfg.verify.one_time();
        if accepted { store.otp.get() } else { SharedString::default() }
    };
    let menu = ui::menu(
        ui::icon_button(Look::Quiet, Icon::More, || t!("home.id"), || {}),
        move || {
            let cfg = store.cfg.get_untracked();
            let mut list = Vec::new();
            if !cfg.flag("disable-change-id") {
                list.push(Entry::new(Icon::Pencil, t!("home.changeId"), change));
            }
            if !cfg.settings_hidden() {
                list.push(Entry::new(Icon::Gear, t!("home.settings"), move || {
                    // Taken away while the menu was open.
                    if store.cfg.with_untracked(|c| Place::Settings.opens(c)) {
                        store.place.set(Place::Settings);
                    }
                }));
            }
            if cfg!(windows) {
                list.push(Entry::new(Icon::Shield, t!("home.runAsAdmin"), move || {
                    if let Err(e) = crate::actions::run(RemoteAction::Elevate) {
                        toasts.say(format!("{e:#}"));
                    }
                }));
            }
            list
        },
    );
    ui::panel()
        .gap_2()
        .style_when(short, |s| s.p_4())
        .child(ui::subtitle(|| t!("home.yourDesktop")))
        .child(
            view()
                .child(head(
                    "home.id",
                    view()
                        .flex_row()
                        .child(ui::icon_button(Look::Quiet, Icon::Copy, || t!("home.copyId"), move || {
                            copy(toasts, store.id.get_untracked(), "home.idCopied")
                        }))
                        .child(menu),
                ))
                .child(big(Box::new(pretty), Box::new(move || store.id.get().chars().count() > 12)).test_id("my-id")),
        )
        .child(
            view()
                .child(head(
                    "home.otp",
                    when(
                        move || !otp().is_empty(),
                        move || {
                            view()
                                .flex_row()
                                .child(ui::icon_button(Look::Quiet, Icon::Spin, || t!("settings.security.makeOtpNow"), move || {
                                    store.core().new_otp();
                                    store.refresh();
                                    toasts.say(t!("settings.security.otpMade"));
                                }))
                                .child(ui::icon_button(Look::Quiet, Icon::Copy, || t!("home.copyPassword"), move || {
                                    copy(toasts, store.otp.get_untracked(), "home.otpCopied")
                                }))
                        },
                    ),
                ))
                .child(
                    big(
                        Box::new(move || {
                            let otp = otp();
                            if otp.is_empty() { "-".into() } else { otp }
                        }),
                        Box::new(move || otp().chars().count() > 12),
                    )
                    .test_id("otp"),
                ),
        )
        // What a visitor needs, which is not the same when no one-time password
        // is accepted; the rule is the host's own.
        .child(ui::note(move || {
            let cfg = store.cfg.get();
            let typed = cfg.accept_mode() != Accept::Click;
            if typed && cfg.verify.one_time() && cfg.otp_length() > 0 {
                t!("home.yourDesktopHint")
            } else if takes_permanent(&cfg) {
                t!("home.hintPermanent")
            } else if cfg.accept_mode() != Accept::Password {
                t!("home.hintClick")
            } else {
                t!("home.hintNobody")
            }
        }))
        .child(when(
            move || takes_permanent(&store.cfg.get()),
            move || {
                ui::note(move || {
                    if store.cfg.get().permanent_managed { t!("home.permanentByOrg") } else { t!("home.permanentSet") }
                })
            },
        ))
        .child(when(
            move || !store.core().host_mode,
            move || ui::note(|| t!("home.sharedElsewhere", app = app_name())),
        ))
        .child(when(
            move || {
                let cfg = store.cfg.get();
                !cfg.incoming_allowed() && !cfg.flag("hide-help-cards")
            },
            move || ui::note(|| t!("home.incomingOffByOrg")).text_color(move || theme().destructive),
        ))
}

/// Whether a visitor can get in with the permanent password, by the host's
/// own rule.
fn takes_permanent(cfg: &Config) -> bool {
    cfg.accept_mode() != Accept::Click && (cfg.verify.permanent() || cfg.permanent_managed) && cfg.permanent.is_some()
}

fn app_name() -> String {
    super::brand::name()
}

fn status_line() -> impl IntoElement {
    let store = store();
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .px_1()
        .child(ui::stage_dot(move || store.link.get() == Link::Online))
        .child(
            text(move || match store.link.get() {
                Link::Online => t!("home.ready"),
                Link::Connecting => t!("home.connecting"),
                Link::Offline(why) => t!("home.notReady", reason = offline_reason(&why)),
            })
            .flex_1()
            .text_size(px(13.0))
            .test_id("status"),
        )
}

/// The engine's error as words for the person.
fn offline_reason(e: &str) -> String {
    let e = e.to_lowercase();
    let key = if e.contains("connection refused") || e.contains("os error 111") || e.contains("os error 10061") {
        "error.offline.noAnswer"
    } else if e.contains("timed out") || e.contains("timeout") {
        "error.offline.timeout"
    } else if e.contains("dns") || e.contains("resolve") || e.contains("lookup") {
        "error.offline.name"
    } else if e.contains("certificate") {
        "error.offline.certificate"
    } else if e.contains("unreachable") {
        "error.offline.noNetwork"
    } else {
        return e;
    };
    t!(key)
}

fn tab_label(tab: Tab) -> fn() -> SharedString {
    match tab {
        Tab::Recent => || t!("home.tabs.recent").into(),
        Tab::Favorites => || t!("home.tabs.favorites").into(),
        Tab::Discovered => || t!("home.tabs.discovered").into(),
        Tab::AddressBook => || t!("books.title").into(),
    }
}

/// The computers of the chosen tab that the search matches, in the chosen
/// order.
fn listed(state: State, store: Store) -> Vec<Computer> {
    let cfg = store.cfg.get();
    let browse = store.browse;
    let tab = browse.tab.get();
    let online = store.online.get();
    let mut entries = match tab {
        Tab::Recent | Tab::Favorites => known(&cfg, tab),
        Tab::Discovered => browse.found.get(),
        Tab::AddressBook => {
            let (picked, untagged) = (browse.picked.get(), browse.untagged.get());
            let mut entries = from_book(&cfg, &store.shown_book().1);
            entries.retain(|(_, p)| tag_match(&p.tags, &picked, untagged, cfg.tag_and));
            entries
        }
    };
    browse.sort.get().apply(&mut entries);
    matching(entries, &state.query.get())
        .into_iter()
        // One found on this network has just answered; the rest are as the
        // server last said.
        .map(|(id, peer)| Computer { online: tab == Tab::Discovered || online.contains(&id), id, peer })
        .collect()
}

fn computers(state: State, can_orbit: Memo<bool>, orbit: Memo<bool>, switched: Stored<bool>) -> impl IntoElement {
    let store = store();
    let offered = computed(move || {
        store.cfg.with(|c| Tab::ALL.into_iter().filter(|t| !t.hidden(c)).collect::<Vec<_>>())
    });
    let views: Vec<(bool, fn() -> SharedString, Icon)> = vec![
        (true, || t!("home.orbit").into(), Icon::Cube),
        (false, || t!("home.list.list").into(), Icon::List),
    ];
    let views = stored(views);
    let bar = view()
        .relative()
        .pointer_events(PointerEvents::BoxNone)
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(dynamic(move || {
            let tabs = offered.get().into_iter().map(|t| (t, tab_label(t))).collect();
            ui::segmented(tabs, move || store.browse.tab.get(), move |t| {
                store.browse.tab.set(t);
                if t == Tab::Discovered {
                    browse::scan(store);
                }
            })
        }));
    // The search and the buttons beside it move onto a second line together.
    let tools = view()
        .relative()
        .pointer_events(PointerEvents::BoxNone)
        .flex_row()
        // Its own width decides where the line breaks, so it never lies over
        // the tabs.
        .flex_grow(1.0)
        .items_center()
        .justify_end()
        .gap_2()
        .child(
            ui::text_box(state.query)
                .placeholder(|| t!("home.list.search"))
                .label(|| t!("home.list.search"))
                .test_id("search")
                .h(px(46.0))
                .flex_1()
                .min_w(px(120.0))
                .basis(px(120.0))
                .max_w(px(260.0)),
        )
        .child(browse_view::list_tools(store))
        .child(when(
            move || can_orbit.get(),
            move || {
                // In pictures where the words would push the bar onto two lines.
                dynamic(move || {
                    let (on, pick) = (move || orbit.get(), move |o| store.orbit.set(o));
                    if ui::compact() {
                        ui::segmented_icons(views.get(), on, pick)
                    } else {
                        ui::segmented(views.get().into_iter().map(|(v, words, _)| (v, words)).collect(), on, pick)
                    }
                })
            },
        ));
    view()
        .flex_1()
        .relative()
        .min_h(px(0.0))
        .p_5()
        .pl_3()
        .gap_3()
        // Empty room lets the pointer through to the plate behind.
        .pointer_events(PointerEvents::BoxNone)
        .perspective(px(1400.0))
        .child(when(
            move || orbit.get() && super::shell::narrow(),
            move || comes_in(view().flex_1().min_h(px(0.0)).child(plate(state)), switched, motion::tilt_up()),
        ))
        .child(bar.child(tools).on_layout(move |b: &Bounds<Points>| state.bar.set(b.origin.y.0 + b.size.height.0)))
        .child(when(
            move || store.browse.tab.get() == Tab::AddressBook,
            move || browse_view::book_bar(store),
        ))
        // Here in the Tab order: after what chooses the computers, before the
        // chosen one's card.
        .child(when(move || orbit.get(), move || plate_keys(state)))
        .child(when(
            move || !orbit.get(),
            move || {
                let list = view()
                    .flex_1()
                    .min_h(px(0.0))
                    .flex_row()
                    .gap_3()
                    .child(peer_list(state))
                    .child(chosen_card(state, computed(move || state.chosen.get())));
                comes_in(list, switched, motion::unfold())
            },
        ))
        .child(when(
            move || orbit.get(),
            move || {
                // The card, and above it the word that there are more: one
                // corner for both, so that neither lies on the other.
                view()
                    .absolute()
                    .right(px(20.0))
                    .bottom(px(20.0))
                    .items_end()
                    .gap_2()
                    .pointer_events(PointerEvents::BoxNone)
                    // In a narrow window the plate ends where the card does.
                    .on_layout(move |b: &Bounds<Points>| {
                        let beyond = if super::shell::narrow() { 0.0 } else { 20.0 };
                        state.corner.set((b.size.width.0 + beyond, b.size.height.0 + beyond));
                    })
                    .child(not_on_plate(state))
                    // In a box of its own: the card keeps to the start of
                    // whatever holds it, and the words above can be wider.
                    .child(view().child(chosen_card(state, front(state))))
            },
        ))
}

/// Says how many computers the plate has no room for, and opens the list,
/// where they all are.
fn not_on_plate(state: State) -> impl IntoElement {
    let store = store();
    let rest = computed(move || listed(state, store).len().saturating_sub(scene::MOST));
    when(
        move || rest.get() > 0,
        move || {
            ui::icon_text_button(
                Look::Soft,
                Icon::List,
                move || t!("home.morePlate", count = rest.get()),
                move || store.orbit.set(false),
            )
            .test_id("more-on-list")
        },
    )
}

/// `view` moving in as `spec` says, once Home has been shown: faintly
/// appearing only when motion is off.
fn comes_in(view: View, switched: Stored<bool>, spec: MotionSpec) -> View {
    if !switched.with(|s| *s) || reduce_motion() {
        return view;
    }
    let enter = nsh_core::element::motion();
    Jobs::new().later(async move {
        enter.play(spec);
    });
    view.bind_motion(&enter)
}

/// The computer at the front of the plate: the one picked, or the first.
fn front(state: State) -> Memo<Option<String>> {
    let store = store();
    computed(move || {
        let list = listed(state, store);
        state.chosen.get().filter(|id| list.iter().any(|c| &c.id == id)).or_else(|| list.first().map(|c| c.id.clone()))
    })
}

/// What stands on the plate for the computers listed.
fn bodies(state: State) -> Memo<Vec<Body>> {
    let store = store();
    computed(move || {
        listed(state, store)
            .into_iter()
            // One nothing is known of is drawn as the others are, not dimmed.
            .map(|c| Body { id: c.id.clone(), name: c.name().to_string(), online: c.online || c.unknown(), open: false })
            .collect()
    })
}

fn plate_keys(state: State) -> impl IntoElement {
    let (bodies, pick) = (bodies(state), front(state));
    scene::keys(move || bodies.get(), move || pick.get(), state.keyed, move |id| state.chosen.set(Some(id)))
}

/// The computers standing on the plate; one is always chosen.
fn plate(state: State) -> impl IntoElement {
    let store = store();
    let (computers, pick) = (bodies(state), front(state));
    scene::scene(
        move || computers.get(),
        move || pick.get(),
        // In a narrow window the panels and the bar are not over it.
        move || {
            let beside = !super::shell::narrow();
            scene::Covered {
                left: if beside { dock_width().0 } else { 0.0 },
                top: if beside { state.bar.get() } else { 0.0 },
                corner: state.corner.get(),
            }
        },
        move || store.cfg.get().scene == SceneMode::Still,
        move |id| state.chosen.set(Some(id)),
        move || store.orbit.set(false),
        state.keyed,
    )
}

fn peer_list(state: State) -> impl IntoElement {
    let store = store();
    let computers = computed(move || listed(state, store));
    ui::panel().flex_1().min_w(px(0.0)).p_2().gap_0().child(
        scroll().flex_1().child(
            view()
                .child(each(
                    move || computers.get(),
                    |c: &Computer| c.id.clone(),
                    move |item: ReadSignal<Computer>, _| row(state, item),
                ))
                .child(when(
                    move || computers.with(|c| c.is_empty()),
                    move || {
                        ui::note(move || match store.browse.tab.get() {
                            Tab::Favorites => t!("home.list.favoritesEmpty"),
                            Tab::Discovered if store.browse.scanning.get() => t!("home.list.searching"),
                            Tab::Discovered => t!("home.list.noneAnswered", app = app_name()),
                            Tab::AddressBook => {
                                let (which, _, writable) = store.shown_book();
                                let narrowed = !store.browse.picked.with(|p| p.is_empty()) || store.browse.untagged.get();
                                if narrowed {
                                    t!("home.list.noTagMatch")
                                } else if which != Which::Local && !writable {
                                    t!("books.sharedEmpty")
                                } else {
                                    t!("books.empty")
                                }
                            }
                            Tab::Recent => t!("home.list.recentEmpty"),
                        })
                        .p_4()
                    },
                )),
        ),
    )
}

/// A small screen in a color the ID picks.
fn chip(id: &str, online: bool) -> View {
    let hue = id.bytes().fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32)) % 360;
    view().w(px(34.0)).h(px(24.0)).flex_none().rounded(px(5.0)).bg(ui::theme::computer(hue, online))
}

fn row(state: State, item: ReadSignal<Computer>) -> impl IntoElement {
    let id = item.with_untracked(|c| c.id.clone());
    let chosen = {
        let id = id.clone();
        move || state.chosen.get().as_deref() == Some(id.as_str())
    };
    let pick = {
        let id = id.clone();
        move || state.chosen.set(Some(id.clone()))
    };
    let store = store();
    let menu_id = id.clone();
    let button = nsh_base::button()
        .on_press(pick)
        .cursor_pointer()
        .accessibility_label(move || Some(item.with(|c| c.name()).into()))
        .flex_row()
        .items_center()
        .gap_3()
        .min_h(px(58.0))
        .px_3()
        .rounded(px(radius::INNER))
        .hover(|s| s.bg(move || theme().accent))
        .focus_visible(|s| s.outline(px(3.0)).outline_color(move || theme().ring))
        .style_when(chosen, |s| s.bg(move || theme().secondary))
        .child(dynamic(move || item.with(|c| chip(&c.id, c.online || c.unknown()))))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .child(text(move || item.with(|c| c.name())).font_weight(FontWeight::SEMIBOLD).truncate())
                .child(ui::note(move || {
                    let hide_user = store.cfg.get().flag("hide-username-on-card");
                    item.with(|c| {
                        let mut words = orbitdesk_proto::id::pretty(&c.id);
                        for more in [c.who(hide_user), c.peer.os.clone()] {
                            if !more.is_empty() {
                                words = format!("{words} · {more}");
                            }
                        }
                        words
                    })
                })
                .tabular_nums()
                .truncate()),
        )
        .child(when(
            move || !item.with(Computer::unknown),
            move || ui::dot(move || item.with(|c| c.online)),
        ));
    ui::context(button, move || browse::peer_menu(store, menu_id.clone()))
}

/// The card of the computer picked from the list.
fn chosen_card(state: State, current: Memo<Option<String>>) -> impl IntoElement {
    let store = store();
    let card = computed(move || {
        let id = current.get()?;
        listed(state, store).into_iter().find(|c| c.id == id)
    });
    when(
        move || card.with(|c| c.is_some()),
        move || {
            let name = move || card.with(|c| c.as_ref().map(|c| c.name()).unwrap_or_default());
            let id = move || card.with(|c| c.as_ref().map(|c| c.id.clone()).unwrap_or_default());
            let favorite = move || card.with(|c| c.as_ref().is_some_and(|c| c.peer.favorite));
            let online = move || card.with(|c| c.as_ref().is_some_and(|c| c.online));
            let unknown = move || card.with(|c| c.as_ref().is_some_and(Computer::unknown));
            let open = move |kind| {
                if let Some(id) = current.get_untracked() {
                    if let Some(id) = dialable(store, &id) {
                        let password = browse::book_password(store, &id);
                        super::session::open(store, id, password, kind);
                    }
                }
            };
            let who = move || {
                let hide_user = store.cfg.get().flag("hide-username-on-card");
                card.with(|c| c.as_ref().map(|c| c.who(hide_user)).unwrap_or_default())
            };
            let menu = ui::menu(
                ui::icon_button(Look::Quiet, Icon::More, || t!("home.moreWays"), || {}).test_id("card-more"),
                move || current.get_untracked().map(|id| browse::peer_menu(store, id)).unwrap_or_default(),
            );
            ui::panel()
                .w(card_width())
                .flex_none()
                .self_start()
                .child(
                    view()
                        .flex_row()
                        .items_start()
                        .gap_1()
                        .child(
                            view()
                                .flex_1()
                                .min_w(px(0.0))
                                .child(ui::subtitle(name))
                                .child(ui::note(move || orbitdesk_proto::id::pretty(&id())).tabular_nums())
                                .child(when(
                                    move || !who().is_empty(),
                                    move || ui::note(who).truncate(),
                                )),
                        )
                        // Side by side and out into the panel's padding, so that
                        // a short name keeps to one line on the small card.
                        .child(
                            view()
                                .flex_row()
                                .flex_none()
                                .mr(px(-8.0))
                                .child(
                                    ui::icon_button(
                                        Look::Quiet,
                                        Icon::Star,
                                        move || if favorite() { t!("peer.unfavorite") } else { t!("peer.favorite") },
                                        move || {
                                            let Some(id) = current.get_untracked() else { return };
                                            store.change(|c| {
                                                let p = c.peers.entry(id).or_default();
                                                p.favorite = !p.favorite;
                                            });
                                        },
                                    )
                                    .style_when(favorite, |s| s.text_color(move || theme().primary)),
                                )
                                .child(menu),
                        ),
                )
                .child(when(
                    move || !unknown(),
                    move || {
                        view()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(ui::dot(online))
                            .child(ui::note(move || if online() { t!("home.online") } else { t!("home.offline") }))
                    },
                ))
                .child(ui::button(Look::Primary, || t!("peer.connect"), move || open(SessionKind::Control)).test_id("card-connect"))
                .child(dynamic(move || {
                    let narrow = small();
                    let kinds = other_kinds(store);
                    // Where only their pictures show, all of them in one row.
                    let columns = if narrow { kinds.len().max(1) } else { 2 };
                    view().gap_2().children(kinds.chunks(columns).map(move |row| {
                        let cells = row.iter().map(|&(i, key, kind)| {
                            let press = move || open(kind);
                            let button = if narrow {
                                ui::icon_button(Look::Soft, i, move || t!(key), press)
                            } else {
                                ui::icon_text_button(Look::Soft, i, move || t!(key), press)
                                    .justify_start()
                                    .px(px(9.0))
                                    .text_size(px(13.5))
                            };
                            view().flex_1().basis(px(0.0)).min_w(px(0.0)).child(button.w(relative(1.0)))
                        });
                        // Empty cells keep a short last row's buttons as wide as the others.
                        let empty = (row.len()..columns).map(|_| view().flex_1().basis(px(0.0)));
                        view().flex_row().gap_2().children(cells.chain(empty).collect::<Vec<_>>())
                    }).collect::<Vec<_>>())
                }))
        },
    )
}

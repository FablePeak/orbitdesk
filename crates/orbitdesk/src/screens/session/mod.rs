//! The sessions opened from here: each one's connection, what its screen
//! shows and what the user does to it. The views are in `view`, `screen`,
//! `toolbar` and `dialogs`.

mod deck;
mod dialogs;
mod files;
mod input;
mod model;
pub(crate) mod picture;
mod screen;
pub(crate) mod soft;
mod term;
mod toolbar;
mod tunnels;
mod view;

use std::sync::Arc;
use std::time::{Duration, Instant};

use nsh_core::element::create_root;
use nsh_core::prelude::*;
use orbitdesk_proto::msg::{Key, MouseButton, Msg, RemoteAction, SessionKind};
use orbitdesk_proto::rendezvous::{AuditEvent, ToServer};
use tokio::sync::Notify;

use self::files::{Files, Side};
use self::input::{Held, KeyIn};
pub use self::model::{AskKind, Call, ChatLine, Dialog, State, engine_words};
use self::model::{Effect, Setup, apply};
use self::picture::Picture;
use self::term::Terminal;
use self::tunnels::Tunnels;
pub use self::files::size_words;
pub use self::view::{file_sessions, sessions, windows};
use super::job::Jobs;
use super::store::{Place, Store};
use crate::ui::{Toasts, motion};
use crate::config::ViewOpts;
use crate::tunnel::Forward;
use crate::controller::{self, Event, FileCmd, TunnelCmd};

/// What a session holds that no screen reads as it is.
struct Live {
    target: String,
    password: String,
    /// The password is the one from before connecting again: nobody has typed
    /// it for this try.
    carried: bool,
    handle: Option<controller::Handle>,
    /// Rung by the engine after each event.
    ring: Arc<Notify>,
    picture: Arc<Picture>,
    setup: Setup,
    held: Held,
    /// Frames and bytes since then.
    meter: (Instant, u32, usize),
}

/// One session. A handle: copies are the same session.
#[derive(Clone, Copy)]
pub struct Session {
    pub id: u64,
    owner: Owner,
    pub state: Signal<State>,
    /// The two folders and the transfers of a file transfer session.
    files: Signal<Files>,
    /// A terminal session's screen, and a count of the changes to it.
    terminal: Stored<Terminal>,
    term_version: Signal<u64>,
    /// The forwards of a tunnel session.
    tunnels: Signal<Tunnels>,
    live: Stored<Live>,
    /// What is said in its own window, when it has one.
    toasts: Toasts,
    /// Counts the times the keyboard was sent back to where it types.
    keys: Signal<u64>,
    /// The chat box had it last, so that is where it goes back to.
    chatting: Stored<bool>,
}

impl PartialEq for Session {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

/// Every session open from here.
#[derive(Clone, Copy)]
pub struct Sessions {
    pub list: Signal<Vec<Session>>,
    pub front: Signal<u64>,
    /// All of them side by side instead of the front one.
    pub deck: Signal<bool>,
    /// The deck was just left: it is still over the session, while its card
    /// grows into place and the screen under it draws.
    pub leaving: Signal<bool>,
    /// The deck's cards have their pictures: it is seen, and what was under
    /// it can go.
    pub seen: Signal<bool>,
    /// What still holds the left deck over the session.
    cover: Stored<Cover>,
    /// The ones in windows of their own.
    pub apart: Signal<Vec<u64>>,
    next: Stored<u64>,
    /// Where the store was made, for what outlives the view that asked.
    owner: Owner,
}

/// How long the deck waits for a picture that doesn't come.
const PICTURE_WAIT: Duration = Duration::from_millis(600);

/// What the deck, once left, still waits for before it goes.
#[derive(Clone, Copy, Default)]
struct Cover {
    /// Which leaving this is: what an earlier one set going is not heeded.
    turn: u64,
    /// The chosen card to fill the place.
    growing: bool,
    /// The screen under it to have drawn its picture.
    undrawn: bool,
}

impl Sessions {
    pub fn new() -> Self {
        Sessions {
            list: signal(Vec::new()),
            front: signal(0),
            deck: signal(false),
            leaving: signal(false),
            seen: signal(false),
            cover: stored(Cover::default()),
            apart: signal(Vec::new()),
            next: stored(0),
            owner: Owner::current(),
        }
    }

    pub fn toggle_deck(&self) {
        if self.deck.get_untracked() {
            self.leave_deck();
        } else {
            self.leaving.set(false);
            self.deck.set(true);
        }
    }

    /// From the deck to the session in front. The deck stays over it while
    /// the chosen card grows to fill the place and until the screen under it
    /// has drawn its picture: taken off sooner, that shows black.
    pub fn leave_deck(&self) {
        // Never seen: what was there still is.
        if self.seen.get_untracked() {
            let turn = self.cover.with(|c| {
                *c = Cover { turn: c.turn + 1, growing: true, undrawn: false };
                c.turn
            });
            self.leaving.set(true);
            let grow = Duration::from_millis(if reduce_motion() { 0 } else { motion::SLOW as u64 });
            let all = *self;
            self.owner.run(move || {
                let _ = set_timeout(grow, move || all.uncover(turn, |c| c.growing = false));
                let _ = set_timeout(grow + PICTURE_WAIT, move || all.uncover(turn, |c| c.undrawn = false));
            });
        }
        self.deck.set(false);
    }

    /// One thing the cover of leaving `turn` waited for is so.
    fn uncover(&self, turn: u64, so: impl FnOnce(&mut Cover)) {
        let done = self.cover.with(|c| {
            if c.turn != turn {
                return false;
            }
            so(c);
            !c.growing && !c.undrawn
        });
        if done {
            self.leaving.set(false);
        }
    }

    /// A screen's view was made. Under the deck just left, the deck waits for
    /// it to draw, when there is a picture to draw.
    fn await_picture(&self, picture: &Picture) {
        if self.leaving.get_untracked() && picture.has_picture() {
            self.cover.with(|c| c.undrawn = true);
        }
    }

    /// A screen has drawn its picture.
    fn drawn(&self) {
        if !self.leaving.get_untracked() {
            return;
        }
        let turn = self.cover.with(|c| c.turn);
        let all = *self;
        self.owner.run(move || {
            // It is on the screen from the next frame.
            let _ = request_animation_frame(move |_| all.uncover(turn, |c| c.undrawn = false));
        });
    }

    pub fn get(&self, id: u64) -> Option<Session> {
        self.list.with_untracked(|list| list.iter().find(|s| s.id == id).copied())
    }

    fn is_apart(&self, id: u64) -> bool {
        self.apart.with_untracked(|apart| apart.contains(&id))
    }

    /// The ones in the main window.
    fn here(&self) -> Vec<Session> {
        let mut list = self.list.get();
        self.apart.with(|apart| list.retain(|s| !apart.contains(&s.id)));
        list
    }

    /// Whether what the Sessions place shows is another computer's screen.
    pub fn screen_in_front(&self) -> bool {
        let here = self.here();
        let front = self.front.get();
        let decked = self.deck.get() && here.len() > 1;
        let shown = here.iter().find(|s| s.id == front).or(here.last());
        !decked && shown.is_some_and(|s| has_screen(s.state.with_untracked(|s| s.kind)))
    }

    /// The one that was in front left the main window: the newest there is
    /// now, and Home when there is none.
    fn left(&self, store: Store, id: u64) {
        let here = self.list.with_untracked(|list| {
            self.apart.with_untracked(|apart| list.iter().rev().find(|s| !apart.contains(&s.id)).map(|s| s.id))
        });
        if self.front.get_untracked() == id {
            self.front.set(here.unwrap_or(0));
        }
        if here.is_none() && store.place.get_untracked() == Place::Sessions {
            store.place.set(Place::Home);
        }
    }
}

/// Opens a session with `target` in front (`password` when one is already
/// known).
pub fn open(store: Store, target: String, password: String, kind: SessionKind) {
    open_on(store, target, password, kind, None);
}

/// A tunnel session that forwards the other computer's Remote Desktop and
/// starts the client here on it.
pub fn open_remote_desktop(store: Store, target: String, password: String) {
    let session = open_on(store, target, password, SessionKind::Tunnel, None);
    session.tunnels.update(|t| t.remote_desktop = true);
}

fn open_on(store: Store, target: String, password: String, kind: SessionKind, display: Option<u8>) -> Session {
    let cfg = store.core().cfg();
    let sessions = store.sessions;
    let id = sessions.next.with(|n| {
        *n += 1;
        *n
    });
    let opts = cfg.peers.get(&target).map(|p| p.view).unwrap_or_default();
    let setup = Setup { split_displays: cfg.displays_in_windows, want_display: display, ask_for_note: cfg.ask_for_note() };
    let ring = Arc::new(Notify::new());
    let rung = ring.clone();
    let (owner, (state, files, terminal, term_version, tunnels, live, toasts, keys, chatting)) = create_root(move || {
        let live = Live {
            target,
            password,
            carried: false,
            handle: None,
            ring,
            picture: Arc::default(),
            setup,
            held: Held::default(),
            meter: (Instant::now(), 0, 0),
        };
        let files = if kind == SessionKind::FileTransfer { Files::new() } else { Files::default() };
        let state = signal(State::new(kind, cfg.quality, cfg.codec, opts));
        let (terminal, term_version) = (stored(Terminal::default()), signal(0_u64));
        (state, signal(files), terminal, term_version, signal(Tunnels::default()), stored(live), Toasts::new(), signal(0_u64), stored(false))
    });
    let session = Session { id, owner, state, files, terminal, term_version, tunnels, live, toasts, keys, chatting };
    session.connect(store);
    owner.run(move || {
        spawn(async move {
            loop {
                rung.notified().await;
                session.drain(store);
            }
        });
    });
    // A screen gets a window of its own when that is asked for, and a display
    // split off from another always does. The rest stay in the main window.
    if has_screen(kind) && (cfg.new_window || display.is_some()) {
        // Before it is listed, so the main window never draws it.
        sessions.apart.update(|apart| apart.push(id));
        sessions.list.update(|list| list.push(session));
        return session;
    }
    sessions.list.update(|list| list.push(session));
    sessions.front.set(id);
    sessions.deck.set(false);
    store.place.set(Place::Sessions);
    session
}

/// Whether sessions of this kind show the other computer's screen.
fn has_screen(kind: SessionKind) -> bool {
    matches!(kind, SessionKind::Control | SessionKind::View | SessionKind::Camera)
}

impl Session {
    pub fn target(&self) -> String {
        self.live.with(|l| l.target.clone())
    }

    /// The name its tab shows: the alias given here, or the ID.
    pub fn label(&self, store: Store) -> String {
        let target = self.target();
        let alias = store.cfg.with(|c| c.peers.get(&target).map(|p| p.alias.clone()).unwrap_or_default());
        if alias.is_empty() { orbitdesk_proto::id::pretty(&target) } else { alias }
    }

    fn picture(&self) -> Arc<Picture> {
        self.live.with(|l| l.picture.clone())
    }

    /// What was pressed over the session has had its turn, or what was asked
    /// over it is gone: the keyboard goes back to the picture, the shell or
    /// the chat box, whichever was typing.
    pub fn keys_back(&self) {
        let keys = self.keys;
        // After the press, and after the popup's own giving back.
        self.owner.run(move || after_answer(move || keys.update(|n| *n = n.wrapping_add(1))));
    }

    /// Runs `take` each time the keyboard is sent back.
    fn on_keys_back(&self, take: impl Fn() + 'static) {
        let keys = self.keys;
        let seen = stored(keys.get_untracked());
        effect(move || {
            let now = keys.get();
            if seen.replace(now) != now {
                untracked(&take);
            }
        });
    }

    pub fn send(&self, msg: Msg) {
        self.live.with(|l| {
            if let Some(handle) = &l.handle {
                let _ = handle.to_host.send(msg);
            }
        });
    }

    fn connect(&self, store: Store) {
        let core = store.core();
        let (target, password, ring) = self.live.with(|l| (l.target.clone(), l.password.clone(), l.ring.clone()));
        let (kind, no_clipboard) = self.state.with_untracked(|s| (s.kind, s.opts.no_clipboard));
        let handle = controller::start(core, target, password, kind, true, move || ring.notify_one());
        handle.clipboard.store(!no_clipboard, std::sync::atomic::Ordering::Relaxed);
        self.live.with(|l| l.handle = Some(handle));
    }

    fn hang_up(&self) {
        self.send(Msg::Bye("closed".into()));
        self.tunnels.update(Tunnels::closed);
        self.live.with(|l| {
            l.handle = None;
            l.picture.clear();
            l.held = Held::default();
        });
    }

    /// Takes in what the engine sent since last time.
    fn drain(&self, store: Store) {
        let events: Vec<Event> = self.live.with(|l| l.handle.as_ref().map(|h| h.events.try_iter().collect()).unwrap_or_default());
        if events.is_empty() {
            return;
        }
        let now = Instant::now();
        let mut state = self.state.get_untracked();
        let retry_before = state.retry_at;
        let setup = self.live.with(|l| l.setup);
        let mut effects = Vec::new();
        for event in events {
            // A carried password that is refused is asked for plainly, not
            // called wrong to someone who typed nothing, and isn't tried again.
            let event = match event {
                Event::NeedPassword { waiting, error } if self.live.with(|l| l.carried) => {
                    self.live.with(|l| l.password.clear());
                    Event::NeedPassword { waiting, error: error.filter(|e| e != "Wrong password") }
                }
                other => other,
            };
            match event {
                Event::Frame { size, patches, bytes, .. } => {
                    self.live.with(|l| {
                        l.picture.paint(size, &patches);
                        l.meter.1 += 1;
                        l.meter.2 += bytes;
                        let secs = now.duration_since(l.meter.0).as_secs_f32();
                        if secs >= 1.0 {
                            state.rate = model::Rate {
                                fps: (l.meter.1 as f32 / secs).round() as u32,
                                bytes_per_sec: (l.meter.2 as f32 / secs) as usize,
                                at: Some(now),
                            };
                            l.meter = (now, 0, 0);
                        }
                    });
                    state.size = size;
                }
                Event::Fs(m) => self.browse(|f| f.answered(m)),
                Event::Term(data) => self.terminal(|t| t.feed(&data)),
                Event::TermExit { code, error } => {
                    let words = match (error, code) {
                        (Some(error), _) => t!("session.terminalClosed", error = error),
                        (None, Some(code)) => t!("session.shellExit", code = code),
                        (None, None) => t!("session.shellEnded"),
                    };
                    self.terminal(|t| {
                        t.ended = Some(words.to_string());
                        None
                    });
                }
                Event::Transfer { xfer, file, bytes, done, error } => {
                    self.browse(|f| f.progress(xfer, file, bytes, done, error))
                }
                Event::Forward { fwd, bound, error } => self.forwarded(store, fwd, bound, error),
                Event::Tunnels(open) => self.tunnels.update(|t| t.connections = open),
                other => {
                    match &other {
                        Event::Connected { info, .. } if state.kind == SessionKind::FileTransfer => {
                            let windows = info.as_ref().is_some_and(|i| i.os == "windows");
                            self.browse(|f| Some(f.connected(windows)));
                        }
                        Event::Connected { .. } if state.kind == SessionKind::Terminal => {
                            self.terminal(Terminal::connected)
                        }
                        Event::Connected { perms, .. } if state.kind == SessionKind::Tunnel && perms.tunnel => {
                            if let Some(fwd) = self.tunnels.with_untracked(Tunnels::wanted) {
                                self.forward(fwd);
                            }
                        }
                        Event::Closed(_) => {
                            self.browse(|f| {
                                f.ended();
                                None
                            });
                            self.tunnels.update(Tunnels::closed);
                            self.terminal(|t| {
                                t.disconnected();
                                None
                            });
                        }
                        _ => {}
                    }
                    effects.extend(apply(&mut state, &setup, now, other))
                }
            }
        }
        let retry = state.retry_at;
        // Written only when something on screen changed: frames come often.
        self.state.set(state);
        if let Some(at) = retry.filter(|_| retry != retry_before) {
            let session = *self;
            let _ = set_timeout(at.saturating_duration_since(now), move || session.redial(store));
        }
        for effect in effects {
            match effect {
                Effect::Send(msg) => self.send(msg),
                Effect::Toast(words) => self.notice(store, words),
                Effect::Split(displays) => {
                    let (target, password) = self.live.with(|l| (l.target.clone(), l.password.clone()));
                    let kind = self.state.with_untracked(|s| s.kind);
                    for display in displays {
                        open_on(store, target.clone(), password.clone(), kind, Some(display));
                    }
                    if !store.sessions.is_apart(self.id) {
                        store.sessions.front.set(self.id);
                    }
                }
            }
        }
    }

    /// Says `words` in the window the session is in.
    fn notice(&self, store: Store, words: impl Into<SharedString>) {
        if store.sessions.is_apart(self.id) { self.toasts.say(words) } else { store.toasts.say(words) }
    }

    /// Takes it out of the main window into one of its own.
    pub fn move_out(&self, store: Store) {
        let sessions = store.sessions;
        let id = self.id;
        if sessions.is_apart(id) {
            return;
        }
        self.release_all();
        sessions.apart.update(|apart| apart.push(id));
        sessions.left(store, id);
    }

    /// Does something with the folders and sends what that asks.
    fn browse(&self, f: impl FnOnce(&mut Files) -> Option<Msg>) {
        let mut files = self.files.get_untracked();
        let msg = f(&mut files);
        self.files.set(files);
        if let Some(msg) = msg {
            self.send(msg);
        }
    }

    /// Does something with the terminal, sends what that asks and redraws it.
    fn terminal(&self, f: impl FnOnce(&mut Terminal) -> Option<Msg>) {
        let msg = self.terminal.with(f);
        self.term_version.update(|n| *n += 1);
        if let Some(msg) = msg {
            self.send(msg);
        }
    }

    fn lines(&self) -> Vec<Vec<term::Run>> {
        self.terminal.with(|t| t.lines())
    }

    fn cell_width(&self) -> f32 {
        self.terminal.with(|t| t.cell())
    }

    fn ended(&self) -> Option<String> {
        self.terminal.with(|t| t.ended.clone())
    }

    /// Asks to listen for a forward.
    fn forward(&self, fwd: Forward) {
        self.tunnel_command(TunnelCmd::Add(fwd));
    }

    fn stop_forward(&self, bound: u16) {
        self.tunnel_command(TunnelCmd::Remove(bound));
        self.tunnels.update(|t| t.remove(bound));
    }

    fn tunnel_command(&self, cmd: TunnelCmd) {
        self.live.with(|l| {
            if let Some(handle) = &l.handle {
                let _ = handle.tunnels.send(cmd);
            }
        });
    }

    /// A forward was made or refused; Remote Desktop's starts the client.
    fn forwarded(&self, store: Store, fwd: Forward, bound: Option<u16>, error: Option<String>) {
        let mut next = self.tunnels.get_untracked();
        let error = error.unwrap_or_else(|| t!("tunnels.failed").to_string());
        if let Some(port) = next.answered(fwd, bound, error) {
            let address = format!("127.0.0.1:{port}");
            let (table, asked) = (self.tunnels, address.clone());
            Jobs::of(self.owner).run(
                &store.core(),
                async move { tokio::task::spawn_blocking(move || tunnels::start_client(&asked)).await },
                move |started| {
                    if !matches!(started, Some(Ok(true))) {
                        table.update(|t| t.error = Some(t!("tunnels.noRdp", address = address).to_string()));
                    }
                },
            );
        }
        self.tunnels.set(next);
    }

    /// Sends what is selected on one side to the other.
    fn transfer(&self, from: Side) {
        let mut files = self.files.get_untracked();
        let Some(cmd) = files.transfer(from) else { return };
        self.files.set(files);
        self.file_command(cmd);
    }

    fn stop_transfer(&self, xfer: u32) {
        self.file_command(FileCmd::Cancel(xfer));
    }

    fn file_command(&self, cmd: FileCmd) {
        self.live.with(|l| {
            if let Some(handle) = &l.handle {
                let _ = handle.files.send(cmd);
            }
        });
    }

    /// Tries again while the other computer restarts.
    fn redial(&self, store: Store) {
        if self.state.with_untracked(|s| s.retry_at.is_none()) {
            return;
        }
        self.hang_up();
        let was = self.state.get_untracked();
        self.live.with(|l| {
            l.setup = l.setup.again(&was);
            l.carried = true;
        });
        self.state.update(|s| {
            s.retry_at = None;
            s.closed = None;
            s.connected = false;
            s.ask = None;
        });
        self.connect(store);
    }

    /// Starts over, as the Reconnect button asks.
    pub fn reconnect(&self, store: Store) {
        self.hang_up();
        self.terminal(|t| {
            t.reset();
            None
        });
        let cfg = store.core().cfg();
        let old = self.state.get_untracked();
        self.live.with(|l| {
            l.setup = l.setup.again(&old);
            l.carried = true;
        });
        self.state.set(State::new(old.kind, cfg.quality, cfg.codec, old.opts));
        self.connect(store);
    }

    /// Closes it, after its note when one is wanted.
    pub fn close(&self, store: Store) {
        let wanted = self.live.with(|l| l.setup.ask_for_note);
        let mut state = self.state.get_untracked();
        if state.connected && state.ask_note(wanted, true) {
            self.state.set(state);
            if !store.sessions.is_apart(self.id) {
                store.sessions.front.set(self.id);
            }
            return;
        }
        self.remove(store);
    }

    fn remove(&self, store: Store) {
        if let Some(ask) = self.state.get_untracked().lock_at_hang_up() {
            self.send(ask);
        }
        self.hang_up();
        let sessions = store.sessions;
        let id = self.id;
        // Unlisted first: its window closes before it could show in the main one.
        sessions.list.update(|list| list.retain(|s| s.id != id));
        sessions.apart.update(|apart| apart.retain(|other| *other != id));
        sessions.left(store, id);
        // Once the views that read it are gone.
        let owner = self.owner;
        Owner::detached().run(move || {
            spawn(async move { owner.dispose() });
        });
    }

    /// Answers the password, code or Linux sign-in box. `remember` is
    /// "Remember password", or "Trust this device" for a code.
    pub fn answer(&self, user: String, secret: String, remember: bool) {
        let Some(ask) = self.state.with_untracked(|s| s.ask.clone()) else { return };
        if secret.is_empty() {
            return;
        }
        let secret_line = match ask.kind {
            AskKind::Linux => format!("{}\n{secret}", user.trim()),
            _ => secret.clone(),
        };
        self.live.with(|l| {
            if matches!(ask.kind, AskKind::Password { .. }) {
                l.password = secret;
                l.carried = false;
            }
            if let Some(handle) = &l.handle {
                let _ = handle.password.send((secret_line, remember && ask.kind != AskKind::Linux));
            }
        });
        self.state.update(|s| {
            s.status = match ask.kind {
                AskKind::Linux => t!("session.startingDesktop"),
                AskKind::Code => t!("session.checkingCode"),
                AskKind::Password { .. } => t!("signin.loggingIn"),
            }
            .to_string();
            // The box stays while someone there may still click Accept.
            match (&mut s.ask, ask.kind) {
                (Some(open), AskKind::Password { waiting: true }) => open.error = None,
                _ => s.ask = None,
            }
        });
    }

    /// Types the other computer's own sign-in password there, then Enter.
    pub fn type_os_password(&self, secret: String) {
        self.close_dialog();
        if secret.is_empty() || !self.state.with_untracked(|s| s.connected) {
            return;
        }
        self.send(Msg::Text(secret));
        self.send(Msg::Key { key: Key::Enter, down: true });
        self.send(Msg::Key { key: Key::Enter, down: false });
    }

    /// Types what this computer's clipboard holds there, as keystrokes.
    pub fn type_clipboard(&self, store: Store) {
        let session = *self;
        // The session's own task: what asks is a menu, gone in a moment, and
        // its tasks with it.
        self.owner.run(move || {
            spawn(async move {
                let words = clipboard_text().await;
                if words.is_empty() {
                    session.notice(store, t!("toolbar.clipboardEmpty"));
                } else {
                    session.send(Msg::Text(words));
                }
            });
        });
    }

    /// Puts what this computer's clipboard holds into the shell there.
    pub fn paste_terminal(&self, store: Store) {
        let session = *self;
        // The session's own task, as for typing it: a menu that asks is gone
        // in a moment, and its tasks with it.
        self.owner.run(move || {
            spawn(async move {
                let words = clipboard_text().await;
                if words.len() > crate::clipboard::MAX_TEXT {
                    session.notice(store, t!("session.pasteTooBig"));
                } else {
                    session.terminal(|t| t.paste(&words));
                }
            });
        });
    }

    pub fn close_dialog(&self) {
        self.state.update(|s| s.dialog = None);
    }

    /// Changes a display or input option and remembers it for this computer.
    pub fn set_opts(&self, store: Store, f: impl FnOnce(&mut ViewOpts)) {
        let mut opts = self.state.with_untracked(|s| s.opts);
        let locked_after = opts.lock_after;
        f(&mut opts);
        self.state.update(|s| s.opts = opts);
        if opts.lock_after != locked_after {
            if let Some(wish) = self.state.get_untracked().lock_wish() {
                self.send(wish);
            }
        }
        self.live.with(|l| {
            if let Some(handle) = &l.handle {
                handle.clipboard.store(!opts.no_clipboard, std::sync::atomic::Ordering::Relaxed);
            }
        });
        let (connected, kind) = self.state.with_untracked(|s| (s.connected, s.kind));
        if connected && kind == SessionKind::Control {
            self.send(Msg::SetFollow { cursor: opts.follow_cursor, window: opts.follow_window });
        }
        let target = self.target();
        store.change(move |c| c.peers.entry(target).or_default().view = opts);
    }

    pub fn show_display(&self, display: u8) {
        self.state.update(|s| {
            s.display = display;
            s.cursor = None;
        });
        self.send(Msg::SelectDisplay(display));
    }

    pub fn record(&self) {
        let start = self.state.with_untracked(|s| s.recording.is_none());
        self.live.with(|l| {
            if let Some(handle) = &l.handle {
                let _ = handle.record.send(start);
            }
        });
    }

    pub fn voice_call(&self) {
        let calling = self.state.with_untracked(|s| s.call != Call::None);
        self.send(Msg::VoiceCall(!calling));
        self.state.update(|s| s.call = if calling { Call::None } else { Call::Calling });
    }

    pub fn sound(&self) {
        let on = self.state.with_untracked(|s| !s.sound);
        self.send(Msg::AudioOn(on));
        // Shown at once; the session confirms or says why not.
        self.state.update(|s| s.sound = on);
    }

    pub fn say(&self, text: String) {
        let text = text.trim().to_string();
        if text.is_empty() {
            return;
        }
        self.send(Msg::Chat(text.clone()));
        self.state.update(|s| s.chat.push(ChatLine { mine: true, text }));
    }

    pub fn show_chat(&self, open: bool) {
        self.state.update(|s| {
            s.chat_open = open;
            s.unread = 0;
        });
    }

    pub fn restart(&self) {
        self.state.update(|s| {
            s.dialog = None;
            s.restart_asked = Some(Instant::now());
        });
        self.send(Msg::Action(RemoteAction::Restart));
    }

    /// Saves (or skips) the session's note, then closes it if that was asked.
    pub fn note(&self, store: Store, text: String) {
        let Some(Dialog::Note { then_close }) = self.state.with_untracked(|s| s.dialog) else { return };
        let text = text.trim().to_string();
        if !text.is_empty() {
            if let Some(session) = self.state.with_untracked(|s| s.server_session.clone()) {
                store.core().send(ToServer::Audit(AuditEvent::Note { session, note: text }));
                if !then_close {
                    self.notice(store, t!("session.noteSaved"));
                }
            }
        }
        self.close_dialog();
        if then_close {
            self.remove(store);
        }
    }

    /// Saves what the other computer's screen shows now as a PNG in
    /// Pictures/Orbitdesk, and says where.
    pub fn screenshot(&self, store: Store) {
        let Some((w, h, rgba)) = self.picture().snapshot() else { return };
        let dir = dirs::picture_dir().or_else(dirs::home_dir).unwrap_or_else(|| std::path::PathBuf::from(".")).join("Orbitdesk");
        let base = format!("{} {}", crate::recording::stamp(crate::recording::now_unix()), crate::recording::safe_name(&self.target()));
        // Two in the same second get files of their own.
        let saved = std::fs::create_dir_all(&dir).map_err(|e| e.to_string()).and_then(|_| {
            let image = image::RgbaImage::from_raw(w as u32, h as u32, rgba).ok_or_else(|| "bad size".to_string())?;
            let (file, path) = crate::recording::create_unique(&dir, &base, "png").map_err(|e| e.to_string())?;
            let mut out = std::io::BufWriter::new(file);
            let written = image
                .write_to(&mut out, image::ImageFormat::Png)
                .map_err(|e| e.to_string())
                .and_then(|_| std::io::Write::flush(&mut out).map_err(|e| e.to_string()));
            if written.is_err() {
                drop(out);
                let _ = std::fs::remove_file(&path);
            }
            written.map(|_| path)
        });
        self.notice(store, match saved {
            Ok(path) => t!("session.screenshotSaved", path = path.display().to_string()),
            Err(e) => t!("session.screenshotFailed", error = e),
        });
    }

    /// Asks the other computer to control this one instead, then closes this
    /// session once it has connected back.
    pub fn switch_sides(&self, store: Store) {
        let core = store.core();
        let token = orbitdesk_proto::crypto::random_password(32);
        let from = self.state.with_untracked(|s| s.info.as_ref().map(|h| h.id.clone()).filter(|id| !id.is_empty()));
        core.state.lock().unwrap().switch_tokens.push(crate::core::SwitchToken { token: token.clone(), from, at: Instant::now() });
        self.send(Msg::SwitchSides(token.clone()));
        self.state.update(|s| s.switching = Some((token, Instant::now())));
        self.notice(store, t!("session.waitingSwitch"));
        let session = *self;
        self.owner.run(move || {
            spawn(async move {
                loop {
                    timer(Duration::from_millis(400)).await;
                    let Some((token, at)) = session.state.with_untracked(|s| s.switching.clone()) else { break };
                    let waiting = core.state.lock().unwrap().switch_tokens.iter().any(|t| t.token == token);
                    if at.elapsed() >= Duration::from_secs(crate::core::SWITCH_SECONDS) {
                        core.state.lock().unwrap().switch_tokens.retain(|t| t.token != token);
                        session.state.update(|s| s.switching = None);
                        session.notice(store, t!("session.switchFailed"));
                        break;
                    }
                    if !waiting {
                        // Used: the other computer is in control now.
                        session.state.update(|s| s.opts.lock_after = false);
                        if let Some(wish) = session.state.get_untracked().lock_wish() {
                            session.send(wish);
                        }
                        session.remove(store);
                        break;
                    }
                }
            });
        });
    }

    // --- input ---------------------------------------------------------------

    fn input(&self, f: impl FnOnce(&mut Held) -> Vec<Msg>) {
        if !self.state.with_untracked(State::input_on) {
            return;
        }
        let messages = self.live.with(|l| f(&mut l.held));
        for msg in messages {
            self.send(msg);
        }
    }

    pub fn key(&self, key: KeyIn, down: bool) {
        let (mode, host_mac) = self.state.with_untracked(|s| (s.opts.keyboard, s.info.as_ref().is_some_and(|i| i.os == "macos")));
        let command_is_ctrl = cfg!(target_os = "macos") && !host_mac;
        self.input(|held| held.key(key, down, mode, command_is_ctrl));
    }

    pub fn text(&self, text: &str) {
        if !text.is_empty() && !text.chars().any(char::is_control) {
            self.input(|_| vec![Msg::Text(text.to_owned())]);
        }
    }

    pub fn pointer(&self, at: (i32, i32)) {
        self.input(|held| held.moved(at).into_iter().collect());
    }

    pub fn button(&self, at: Option<(i32, i32)>, button: MouseButton, down: bool) {
        let swapped = self.state.with_untracked(|s| s.opts.swap_buttons);
        self.input(|held| held.button(at, button, down, swapped));
    }

    /// Buttons let go where the view didn't see it.
    pub fn lost_buttons(&self) {
        if self.live.with(|l| l.held.holds_button()) {
            self.input(Held::release_buttons);
        }
    }

    pub fn wheel(&self, lines: (f32, f32)) {
        let reversed = self.state.with_untracked(|s| s.opts.reverse_wheel);
        self.input(|held| held.wheel(lines, reversed).into_iter().collect());
    }

    pub fn release_all(&self) {
        let messages = self.live.with(|l| l.held.release_all());
        for msg in messages {
            self.send(msg);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use nsh_engine::Root;
    use nsh_testing::Headless;

    use super::*;
    use crate::graphics::Graphics;
    use crate::screens::testing::{NOWHERE, core, desktop, start};
    use crate::ui;

    /// Opens a session from Home, as a user does.
    fn connect(app: &mut Headless) {
        app.type_text("remote-id", "123456789").unwrap();
        app.press("connect").unwrap();
    }

    #[test]
    fn a_session_stays_in_the_main_window() {
        let mut app = start(core(NOWHERE, |_| {}));
        connect(&mut app);
        app.wait_for("text:123 456 789").unwrap();
        assert_eq!(app.window_ids().unwrap(), ["main"]);
    }

    #[test]
    fn a_session_gets_its_own_window_when_asked_for() {
        let mut app = start(core(NOWHERE, |c| c.new_window = true));
        connect(&mut app);
        app.settle();
        assert_eq!(app.window_ids().unwrap(), ["main", "session-1"]);
        // The main window stays where it was.
        app.wait_for("remote-id").unwrap();
        app.press_window_close("session-1").unwrap();
        app.settle();
        assert_eq!(app.window_ids().unwrap(), ["main"]);
    }

    /// The Sessions place beside the sessions' own windows, and a way to move
    /// the first one out (the session's menu needs a live connection).
    #[component]
    fn Apart() -> impl IntoElement {
        let toasts = ui::Toasts::new();
        let store = Store::new(core(NOWHERE, |_| {}), toasts);
        provide_context(store);
        provide_context(toasts);
        open(store, "111111111".into(), String::new(), SessionKind::Control);
        open(store, "222222222".into(), String::new(), SessionKind::Control);
        dynamic(move || {
            let main = nsh_core::element::desktop::window().id("main").content(move || {
                view()
                    .flex_1()
                    .child(ui::button(ui::Look::Soft, || "move", move || {
                        store.sessions.list.get_untracked()[0].move_out(store)
                    }))
                    .child(sessions())
            });
            vec![main.into_element(), windows(store)]
        })
    }

    #[test]
    fn a_session_moves_to_a_window_of_its_own() {
        let mut app = desktop(Root::of::<Apart>());
        app.wait_for("text:111 111 111").unwrap();
        app.press("text:move").unwrap();
        app.settle();
        assert_eq!(app.window_ids().unwrap(), ["main", "session-1"]);
        app.press_window_close("session-1").unwrap();
        app.settle();
        assert_eq!(app.window_ids().unwrap(), ["main"]);
        // The other one is where it was.
        app.wait_for("text:222 222 222").unwrap();
    }

    /// Long enough for a popup or a dialog to have gone.
    const GONE: Duration = Duration::from_secs(5);

    /// Two sessions made to look connected, for what only shows then, and a
    /// button for each thing a session can ask.
    #[component]
    fn Connected() -> impl IntoElement {
        let toasts = ui::Toasts::new();
        let store = Store::new(core(NOWHERE, |_| {}), toasts);
        provide_context(store);
        provide_context(toasts);
        for id in ["111111111", "222222222"] {
            open(store, id.into(), String::new(), SessionKind::Control);
        }
        for session in store.sessions.list.get_untracked() {
            // No engine behind them: nothing more is heard from there.
            session.live.with(|l| l.handle = None);
            session.state.update(|s| {
                s.connected = true;
                s.perms = orbitdesk_proto::msg::Permissions::ALL;
                s.size = (1280, 800);
                s.displays = vec![orbitdesk_proto::msg::DisplayInfo { index: 0, width: 1280, height: 800, name: String::new(), primary: true }];
                s.resolutions.insert(0, ((1280, 800), vec![(1280, 800), (1024, 768)]));
            });
        }
        // The one in front.
        let second = store.sessions.list.get_untracked()[1];
        let asks = move |words: &'static str, set: fn(&mut State)| {
            ui::button(ui::Look::Soft, move || words, move || second.state.update(set))
        };
        dynamic(move || {
            let main = nsh_core::element::desktop::window().id("main").content(move || {
                view()
                    .flex_1()
                    .child(
                        view()
                            .flex_row()
                            .child(asks("ask-password", |s| {
                                s.ask = Some(model::Ask { kind: AskKind::Password { waiting: false }, error: None })
                            }))
                            .child(asks("ask-quality", |s| s.dialog = Some(Dialog::Quality(50, 30))))
                            .child(asks("ask-restart", |s| s.dialog = Some(Dialog::Restart)))
                            .child(asks("ask-note", |s| s.dialog = Some(Dialog::Note { then_close: true })))
                            .child(ui::button(ui::Look::Soft, || "ask-picture", move || {
                                let dot = controller::Patch { x: 0, y: 0, w: 1, h: 1, rgba: vec![9, 9, 9, 255] };
                                second.picture().paint((4, 4), &[dot]);
                            }))
                            .child(ui::button(ui::Look::Soft, || "say-drawn", move || store.sessions.drawn()))
                            // No adapter at all, or Windows' own for a computer without a card.
                            .child(ui::button(ui::Look::Soft, || "no-card", move || store.graphics.set(if cfg!(windows) { Graphics::Processor } else { Graphics::Nothing })))
                    )
                    .child(sessions())
            });
            vec![main.into_element(), windows(store)]
        })
    }

    /// A session made to look connected whose words to the other computer can
    /// be read.
    #[component]
    fn Heard() -> impl IntoElement {
        let toasts = ui::Toasts::new();
        let store = Store::new(core(NOWHERE, |_| {}), toasts);
        provide_context(store);
        provide_context(toasts);
        open(store, "111111111".into(), String::new(), SessionKind::Control);
        let session = store.sessions.list.get_untracked()[0];
        let (to_host, said) = tokio::sync::mpsc::unbounded_channel();
        let (password, _) = tokio::sync::mpsc::unbounded_channel();
        let (files, _) = tokio::sync::mpsc::unbounded_channel();
        let (tunnels, _) = tokio::sync::mpsc::unbounded_channel();
        let (record, _) = tokio::sync::mpsc::unbounded_channel();
        let (_, events) = std::sync::mpsc::channel();
        session.live.with(|l| {
            let clipboard = Arc::default();
            l.handle = Some(controller::Handle { to_host, password, files, tunnels, record, clipboard, events });
        });
        session.state.update(|s| {
            s.connected = true;
            s.perms = orbitdesk_proto::msg::Permissions::ALL;
        });
        let said = stored(said);
        let heard = signal(String::new());
        dynamic(move || {
            let main = nsh_core::element::desktop::window().id("main").content(move || {
                view()
                    .flex_1()
                    .child(ui::button(ui::Look::Soft, || "listen", move || {
                        // What was said since the last time, or nothing.
                        let mut now = String::new();
                        said.with(|said| {
                            while let Ok(msg) = said.try_recv() {
                                match msg {
                                    Msg::Text(words) => now = words,
                                    Msg::Key { key, down: true } => now = format!("{key:?}"),
                                    _ => {}
                                }
                            }
                        });
                        heard.set(now);
                    }))
                    .child(ui::button(ui::Look::Soft, || "move", move || session.move_out(store)))
                    .child(text(move || format!("heard [{}]", heard.get())))
                    .child(sessions())
            });
            vec![main.into_element(), windows(store)]
        })
    }

    #[test]
    fn the_clipboard_is_typed_from_the_actions_menu() {
        let mut app = desktop(Root::of::<Heard>());
        app.set_clipboard(Some("typed over there".into()));
        app.wait_for("label:en-US.toolbar.actions").unwrap();
        app.press("label:en-US.toolbar.actions").unwrap();
        app.press("role:menu >> text:en-US.toolbar.typeClipboard").unwrap();
        app.wait_for_gone("role:menu", GONE).unwrap();
        app.settle();
        app.press("text:listen").unwrap();
        app.wait_for("text:heard [typed over there]").unwrap();
    }

    /// Whether a key typed now reaches the other computer. F5 is nothing to
    /// anything here, so it says where the keyboard is.
    fn reaches(app: &mut Headless) -> bool {
        app.press_key("f5").unwrap();
        app.settle();
        app.press("text:listen").unwrap();
        app.settle();
        app.screen().layout("text:heard [F(5)]").unwrap().is_some()
    }

    #[test]
    fn the_keyboard_goes_back_to_the_picture_after_the_bar() {
        let mut app = desktop(Root::of::<Heard>());
        app.wait_for("label:en-US.toolbar.actions").unwrap();
        app.settle();
        // Each check below starts from the picture, which what was done
        // before it gave the keyboard back to: `listen` takes it away.
        let press = |app: &mut Headless, what: &str| {
            app.press(what).unwrap();
            app.settle();
        };
        for button in ["label:en-US.toolbar.playSound", "label:en-US.toolbar.unpin", "label:en-US.toolbar.hide"] {
            press(&mut app, button);
            assert!(reaches(&mut app), "after {button}");
        }
        press(&mut app, "label:en-US.toolbar.show");
        assert!(reaches(&mut app), "after showing the bar");
        // A menu left without choosing, and one chosen from.
        press(&mut app, "label:en-US.toolbar.actions");
        app.press_key("Escape").unwrap();
        app.wait_for_gone("role:menu", GONE).unwrap();
        app.settle();
        assert!(reaches(&mut app), "after Escape in a menu");
        press(&mut app, "label:en-US.toolbar.actions");
        press(&mut app, "role:menu >> text:en-US.toolbar.restart");
        press(&mut app, "text:en-US.common.cancel");
        assert!(reaches(&mut app), "after a question");
        // Walked to with Tab, a button keeps the keyboard until Escape. From
        // `listen`, the first stop, going back comes to the end of the bar.
        app.press_key("shift+tab").unwrap();
        app.settle();
        app.press_key("f5").unwrap();
        app.settle();
        app.press_key("Escape").unwrap();
        app.settle();
        app.press_key("f6").unwrap();
        app.settle();
        app.press("text:listen").unwrap();
        app.wait_for("text:heard [F(6)]").unwrap();
        // And what is done with it from the keyboard gives it back too.
        app.press_key("shift+tab").unwrap();
        app.press_key("enter").unwrap();
        app.settle();
        assert!(reaches(&mut app), "after a button used from the keyboard");
        press(&mut app, "label:en-US.toolbar.show");
        // Escape in the chat box leaves the chat open and gives it back.
        press(&mut app, "label:en-US.session.chat");
        app.press_key("Escape").unwrap();
        app.settle();
        assert!(app.screen().layout("chat").unwrap().is_some(), "Escape closed the chat");
        assert!(reaches(&mut app), "after Escape in the chat box");
        press(&mut app, "chat >> label:en-US.common.close");
        // The chat box keeps it while it is what was typed in.
        press(&mut app, "label:en-US.session.chat");
        press(&mut app, "label:en-US.toolbar.muteSound");
        app.press_key("f7").unwrap();
        app.settle();
        app.press("text:listen").unwrap();
        app.settle();
        assert!(app.screen().layout("text:heard [F(7)]").unwrap().is_none(), "taken from the chat box");
        // Typed on the screen again, the screen is what it goes back to.
        app.right_click("remote-screen").unwrap();
        app.settle();
        press(&mut app, "label:en-US.toolbar.playSound");
        assert!(reaches(&mut app), "with the chat open beside");
        press(&mut app, "chat >> label:en-US.common.close");
        assert!(reaches(&mut app), "after the chat closed");
    }

    #[test]
    fn so_it_does_in_a_window_of_the_session_s_own() {
        let mut app = desktop(Root::of::<Heard>());
        app.wait_for("text:move").unwrap();
        app.press("text:move").unwrap();
        app.settle();
        assert_eq!(app.window_ids().unwrap(), ["main", "session-1"]);
        for button in ["label:en-US.toolbar.playSound", "label:en-US.toolbar.unpin"] {
            app.press(button).unwrap();
            app.settle();
            assert!(reaches(&mut app), "after {button}");
        }
        app.press("label:en-US.toolbar.actions").unwrap();
        app.press_key("Escape").unwrap();
        app.wait_for_gone("role:menu", GONE).unwrap();
        app.settle();
        assert!(reaches(&mut app), "after Escape in a menu");
        app.press("label:en-US.session.chat").unwrap();
        app.settle();
        app.press_key("Escape").unwrap();
        app.settle();
        assert!(reaches(&mut app), "after Escape in the chat box");
    }

    /// The one button of the bar that takes its session with it: nothing is
    /// left to give the keyboard back to.
    #[test]
    fn disconnect_on_the_bar_ends_the_session() {
        let mut app = desktop(Root::of::<Heard>());
        app.wait_for("label:en-US.toolbar.disconnect").unwrap();
        app.press("label:en-US.toolbar.disconnect").unwrap();
        app.wait_for_gone("label:en-US.toolbar.disconnect", GONE).unwrap();
        app.settle();
        app.press("text:listen").unwrap();
        app.wait_for("text:heard []").unwrap();
    }

    /// A terminal session, up, whose words to the shell can be read.
    #[component]
    fn HeardShell() -> impl IntoElement {
        let toasts = ui::Toasts::new();
        let store = Store::new(core(NOWHERE, |_| {}), toasts);
        provide_context(store);
        provide_context(toasts);
        open(store, "111111111".into(), String::new(), SessionKind::Terminal);
        let session = store.sessions.list.get_untracked()[0];
        let (to_host, said) = tokio::sync::mpsc::unbounded_channel();
        let (password, _) = tokio::sync::mpsc::unbounded_channel();
        let (files, _) = tokio::sync::mpsc::unbounded_channel();
        let (tunnels, _) = tokio::sync::mpsc::unbounded_channel();
        let (record, _) = tokio::sync::mpsc::unbounded_channel();
        let (_, events) = std::sync::mpsc::channel();
        session.live.with(|l| {
            let clipboard = Arc::default();
            l.handle = Some(controller::Handle { to_host, password, files, tunnels, record, clipboard, events });
        });
        session.state.update(|s| s.connected = true);
        session.terminal(|t| t.connected());
        let said = stored(said);
        let heard = signal(String::new());
        dynamic(move || {
            let main = nsh_core::element::desktop::window().id("main").content(move || {
                view()
                    .flex_1()
                    .child(ui::button(ui::Look::Soft, || "listen", move || {
                        said.with(|said| {
                            while let Ok(msg) = said.try_recv() {
                                if let Msg::TermData(bytes) = msg {
                                    heard.set(String::from_utf8_lossy(&bytes).replace('\r', "/"));
                                }
                            }
                        })
                    }))
                    .child(text(move || format!("heard [{}]", heard.get())))
                    .child(sessions())
                    .child(toasts.layer())
            });
            vec![main.into_element(), windows(store)]
        })
    }

    #[test]
    fn the_clipboard_is_pasted_into_the_terminal() {
        let mut app = desktop(Root::of::<HeardShell>());
        app.set_clipboard(Some("dir\r\nexit".into()));
        app.wait_for("terminal").unwrap();
        app.settle();
        // The terminal has the keyboard as soon as it is up.
        app.press_key("ctrl+v").unwrap();
        app.settle();
        app.press("text:listen").unwrap();
        app.wait_for("text:heard [dir/exit]").unwrap();
        // And from its menu, for who doesn't know the chord.
        app.set_clipboard(Some("whoami".into()));
        app.long_press("terminal-lines").unwrap();
        app.press("role:menu >> text:en-US.session.paste").unwrap();
        app.wait_for_gone("role:menu", GONE).unwrap();
        app.settle();
        // The terminal has the keyboard again: Return runs what was pasted.
        app.press_key("enter").unwrap();
        app.settle();
        app.press("text:listen").unwrap();
        app.wait_for("text:heard [/]").unwrap();
    }

    #[test]
    fn a_text_too_big_to_paste_is_said_not_typed() {
        let mut app = desktop(Root::of::<HeardShell>());
        app.set_clipboard(Some("x".repeat(crate::clipboard::MAX_TEXT + 1)));
        app.wait_for("terminal").unwrap();
        app.settle();
        app.press_key("ctrl+v").unwrap();
        app.wait_for("text:en-US.session.pasteTooBig").unwrap();
        app.press("text:listen").unwrap();
        app.wait_for("text:heard []").unwrap();
    }

    /// What the engine of [`Asked`] says is sent here, and then rung.
    static ENGINE: std::sync::Mutex<Option<(std::sync::mpsc::Sender<Event>, Arc<Notify>)>> = std::sync::Mutex::new(None);

    /// A session with an engine behind it that the test speaks for.
    #[component]
    fn Asked() -> impl IntoElement {
        let toasts = ui::Toasts::new();
        let store = Store::new(core(NOWHERE, |_| {}), toasts);
        provide_context(store);
        provide_context(toasts);
        open(store, "111111111".into(), String::new(), SessionKind::Control);
        let session = store.sessions.list.get_untracked()[0];
        let (to_host, _) = tokio::sync::mpsc::unbounded_channel();
        let (password, typed) = tokio::sync::mpsc::unbounded_channel();
        let (files, _) = tokio::sync::mpsc::unbounded_channel();
        let (tunnels, _) = tokio::sync::mpsc::unbounded_channel();
        let (record, _) = tokio::sync::mpsc::unbounded_channel();
        let (says, events) = std::sync::mpsc::channel();
        stored(typed);
        session.live.with(|l| {
            let clipboard = Arc::default();
            l.handle = Some(controller::Handle { to_host, password, files, tunnels, record, clipboard, events });
            *ENGINE.lock().unwrap() = Some((says, l.ring.clone()));
        });
        dynamic(move || {
            let main = nsh_core::element::desktop::window().id("main").content(sessions);
            vec![main.into_element(), windows(store)]
        })
    }

    fn engine_says(event: Event) {
        let engine = ENGINE.lock().unwrap();
        let (says, ring) = engine.as_ref().unwrap();
        says.send(event).unwrap();
        ring.notify_one();
    }

    #[test]
    fn the_cursor_goes_to_the_two_step_code_box() {
        let mut app = desktop(Root::of::<Asked>());
        app.settle();
        // With a click there also awaited, the password box stays until the
        // code is asked for; without, the card says it is checking. The
        // password goes by Enter or by the button.
        for (waiting, by_button) in [(true, false), (false, false), (true, true), (false, true)] {
            engine_says(Event::NeedPassword { waiting, error: None });
            app.wait_for("label:en-US.settings.security.password").unwrap();
            app.type_text("secret", "pw").unwrap();
            if by_button {
                app.press("text:en-US.common.ok").unwrap();
            } else {
                app.press_key("Enter").unwrap();
            }
            app.settle();
            engine_says(Event::NeedCode { error: None });
            app.wait_for("label:en-US.signin.verificationCode").unwrap();
            app.settle();
            app.press_char("7").unwrap();
            let typed = app.screen().input_text("secret").unwrap();
            assert_eq!(typed, Some("7"), "waiting: {waiting}, by button: {by_button}");
        }
    }

    /// Its own engine: the tests run side by side.
    static SENDS: std::sync::Mutex<Option<(std::sync::mpsc::Sender<Event>, Arc<Notify>)>> = std::sync::Mutex::new(None);

    /// A file session, up, with a file on its way.
    #[component]
    fn Sending() -> impl IntoElement {
        let toasts = ui::Toasts::new();
        let store = Store::new(core(NOWHERE, |_| {}), toasts);
        provide_context(store);
        provide_context(toasts);
        open(store, "111111111".into(), String::new(), SessionKind::FileTransfer);
        let session = store.sessions.list.get_untracked()[0];
        let (to_host, _) = tokio::sync::mpsc::unbounded_channel();
        let (password, _) = tokio::sync::mpsc::unbounded_channel();
        let (files, _) = tokio::sync::mpsc::unbounded_channel();
        let (tunnels, _) = tokio::sync::mpsc::unbounded_channel();
        let (record, _) = tokio::sync::mpsc::unbounded_channel();
        let (says, events) = std::sync::mpsc::channel();
        session.live.with(|l| {
            let clipboard = Arc::default();
            l.handle = Some(controller::Handle { to_host, password, files, tunnels, record, clipboard, events });
            *SENDS.lock().unwrap() = Some((says, l.ring.clone()));
        });
        session.state.update(|s| s.connected = true);
        session.browse(|f| {
            let row = files::Transfer { xfer: 1, up: true, name: "up.bin".into(), file: String::new(), bytes: 1, total: Some(2), done: false, error: None };
            f.transfers.push(row);
            None
        });
        dynamic(move || {
            let main = nsh_core::element::desktop::window().id("main").content(sessions);
            vec![main.into_element(), windows(store)]
        })
    }

    #[test]
    fn a_transfer_stops_with_its_session() {
        let mut app = desktop(Root::of::<Sending>());
        app.wait_for("label:en-US.files.stop").unwrap();
        {
            let engine = SENDS.lock().unwrap();
            let (says, ring) = engine.as_ref().unwrap();
            says.send(Event::Closed("session ended".into())).unwrap();
            ring.notify_one();
        }
        app.wait_for_gone("label:en-US.files.stop", GONE).unwrap();
    }

    /// The deck is seen only once its cards have their pictures, and once left
    /// stays over the screen until that has drawn its own: gone sooner, either
    /// shows black. Neither waits for ever.
    #[test]
    fn the_deck_covers_until_there_is_something_to_see() {
        let soon = Duration::from_secs(3);
        let mut app = two_connected();
        app.press("text:ask-picture").unwrap();
        app.press("all-sessions").unwrap();
        // The card's picture hasn't loaded: what was there is still there.
        assert!(app.screen().layout("remote-picture").unwrap().is_some(), "taken away before the deck can be seen");
        app.wait_for_gone("remote-picture", soon).unwrap();
        app.press_key("Escape").unwrap();
        // The card has grown, but nothing is drawn under it.
        app.wait(Duration::from_millis(motion::SLOW as u64 + 100)).unwrap();
        assert!(app.screen().layout("deck").unwrap().is_some(), "uncovered before anything was drawn");
        // As its renderer says, which headless has none of.
        app.press("text:say-drawn").unwrap();
        app.wait_for_gone("deck", Duration::from_millis(200)).unwrap();
        // And with no word from it, the deck still goes.
        app.press("all-sessions").unwrap();
        app.wait_for_gone("remote-picture", soon).unwrap();
        app.press_key("Escape").unwrap();
        app.wait_for_gone("deck", soon).unwrap();
    }

    /// Which engine [`Ruled`] runs over.
    static RULED: std::sync::Mutex<Option<crate::core::CoreRef>> = std::sync::Mutex::new(None);

    /// A session made to look connected, over the engine the test names.
    #[component]
    fn Ruled() -> impl IntoElement {
        let core = RULED.lock().unwrap().clone().expect("the test names the engine");
        let toasts = ui::Toasts::new();
        let store = Store::new(core, toasts);
        provide_context(store);
        provide_context(toasts);
        store.watch();
        open(store, "111111111".into(), String::new(), SessionKind::Control);
        let session = store.sessions.list.get_untracked()[0];
        session.live.with(|l| l.handle = None);
        session.state.update(|s| {
            s.connected = true;
            s.perms = orbitdesk_proto::msg::Permissions::ALL;
            s.size = (1280, 800);
            s.displays = vec![orbitdesk_proto::msg::DisplayInfo { index: 0, width: 1280, height: 800, name: String::new(), primary: true }];
            s.info = Some(orbitdesk_proto::msg::HostInfo {
                id: "111111111".into(),
                hostname: "desk-pc".into(),
                os: "linux".into(),
                username: "ana".into(),
                version: "0.1.2".into(),
            });
        });
        dynamic(move || {
            let main = nsh_core::element::desktop::window().id("main").content(move || view().flex_1().child(sessions()));
            vec![main.into_element(), windows(store)]
        })
    }

    #[test]
    fn an_organization_takes_tools_off_a_sessions_bar() {
        use crate::screens::testing::sharing;

        const ON_THE_BAR: [(&str, &str); 4] = [
            ("hide-toolbar-display-settings", "label:en-US.toolbar.picture"),
            ("hide-toolbar-keyboard-settings", "label:en-US.toolbar.keyboard"),
            ("hide-toolbar-voice-call", "label:en-US.toolbar.call"),
            ("hide-recording-button", "label:en-US.toolbar.record"),
        ];
        const IN_THE_MENU: [(&str, &str); 5] = [
            ("hide-toolbar-tcp-tunneling", "en-US.peer.tunneling"),
            ("hide-toolbar-os-password", "en-US.toolbar.osPassword"),
            ("hide-toolbar-send-clipboard-keystrokes", "en-US.toolbar.typeClipboard"),
            ("hide-toolbar-screenshot", "en-US.toolbar.screenshot"),
            ("hide-toolbar-switch-sides", "en-US.toolbar.switchSides"),
        ];
        let flags = || -> orbitdesk_proto::options::Options {
            ON_THE_BAR.iter().chain(&IN_THE_MENU).map(|(flag, _)| (flag.to_string(), "Y".to_string())).collect()
        };
        let told = |engine: &crate::core::CoreRef, hide: bool| {
            let mut strategy = engine.cfg().managed;
            strategy.options = Some(if hide { flags() } else { Default::default() });
            engine.state.lock().unwrap().cfg.apply_strategy(strategy);
            engine.changed();
        };
        let there = |app: &Headless, selector: &str| app.screen().layout(selector).unwrap().is_some_and(|l| !l.hidden);
        let check = |app: &mut Headless, hidden: bool| {
            for (flag, button) in ON_THE_BAR {
                app.wait_until(flag, GONE, |s| s.layout(button).unwrap().is_some() != hidden).unwrap();
            }
            app.press("label:en-US.toolbar.actions").unwrap();
            app.wait_for("role:menu >> text:en-US.toolbar.lock").unwrap();
            for (flag, entry) in IN_THE_MENU {
                assert_eq!(there(app, &format!("role:menu >> text:{entry}")), !hidden, "{flag}");
            }
            app.press_key("Escape").unwrap();
            app.wait_for_gone("role:menu", GONE).unwrap();
        };
        // From the start, and while the session is up.
        for hidden_first in [true, false] {
            let engine = sharing(|c| {
                if hidden_first {
                    c.managed.options = Some(flags());
                }
            });
            *RULED.lock().unwrap() = Some(engine.clone());
            let mut app = desktop(Root::of::<Ruled>());
            app.wait_for("label:en-US.toolbar.actions").unwrap();
            check(&mut app, hidden_first);
            told(&engine, !hidden_first);
            check(&mut app, !hidden_first);
        }
    }

    fn two_connected() -> Headless {
        let mut app = desktop(Root::of::<Connected>());
        app.wait_for("text:ask-note").unwrap();
        app
    }

    /// Headless has no graphics card, so nothing draws on the card's surface:
    /// the processor's way is seen whole.
    #[test]
    fn without_a_graphics_card_the_processor_draws_the_screen() {
        let mut app = two_connected();
        assert!(app.screen().layout("soft-picture").unwrap().is_none(), "drawn by the processor with a card");
        app.press("text:no-card").unwrap();
        app.wait_for("soft-picture").unwrap();
        assert!(app.screen().layout("remote-picture").unwrap().is_none(), "asked the card");
        app.press("text:ask-picture").unwrap();
        // The picture goes up in one of the two images, over the screen's room.
        let up = (0..100).any(|_| {
            app.wait(Duration::from_millis(100)).unwrap();
            std::thread::sleep(Duration::from_millis(10));
            ["soft-below", "soft-above"].iter().any(|image| {
                let at = app.screen().layout(image).unwrap();
                at.is_some_and(|at| at.bounds.size.width > nsh_core::geometry::px(500.0))
            })
        });
        assert!(up, "nothing was drawn");
    }

    #[test]
    fn a_session_moves_out_from_its_menu() {
        let mut app = two_connected();
        app.press("label:en-US.toolbar.picture").unwrap();
        app.press("role:menu >> text:en-US.toolbar.newWindow").unwrap();
        app.settle();
        assert_eq!(app.window_ids().unwrap(), ["main", "session-2"]);
    }

    #[test]
    fn the_session_bar_menus_choose() {
        let mut app = two_connected();
        // The displays, with the sizes the one shown can switch to.
        app.press("label:en-US.toolbar.displays").unwrap();
        app.wait_for("role:menu >> text:en-US.toolbar.resolution").unwrap();
        app.press_key("Escape").unwrap();
        app.wait_for_gone("role:menu", GONE).unwrap();
        // Only looking takes the sizes away.
        app.press("label:en-US.toolbar.keyboard").unwrap();
        app.press("role:menu >> text:en-US.peer.viewOnly").unwrap();
        app.wait_for_gone("role:menu", GONE).unwrap();
        app.press("label:en-US.toolbar.displays").unwrap();
        app.wait_for("role:menu").unwrap();
        app.wait_for_gone("role:menu >> text:en-US.toolbar.resolution", GONE).unwrap();
        app.press_key("Escape").unwrap();
        app.wait_for_gone("role:menu", GONE).unwrap();
        // An action that asks first opens its dialog.
        app.press("label:en-US.toolbar.actions").unwrap();
        app.press("role:menu >> text:en-US.toolbar.restart").unwrap();
        app.press("text:en-US.common.cancel").unwrap();
        app.wait_for_gone("text:en-US.common.cancel", GONE).unwrap();
    }

    #[test]
    fn what_a_session_asks_is_answered_or_put_away() {
        let mut app = two_connected();
        // The quality picker steps, and Escape puts it away.
        app.press("text:ask-quality").unwrap();
        app.wait_for("text:50%").unwrap();
        app.press("label:+ en-US.dialog.quality.image").unwrap();
        app.wait_for("text:55%").unwrap();
        app.press_key("Escape").unwrap();
        app.wait_for_gone("text:55%", GONE).unwrap();
        // Restarting the other computer can be called off.
        app.press("text:ask-restart").unwrap();
        app.press("text:en-US.common.cancel").unwrap();
        app.wait_for_gone("text:en-US.common.cancel", GONE).unwrap();
        // A password is typed and sent.
        app.press("text:ask-password").unwrap();
        app.type_text("secret", "not-a-real-one").unwrap();
        app.press_key("Enter").unwrap();
        app.wait_for_gone("secret", GONE).unwrap();
        // The note closes the session once it is skipped.
        app.press("text:ask-note").unwrap();
        app.wait_for("note").unwrap();
        app.press_key("Escape").unwrap();
        app.wait_for_gone("text:222 222 222", GONE).unwrap();
        app.wait_for("text:111 111 111").unwrap();
    }


    /// A file transfer made to look connected, and a button that asks to delete.
    #[component]
    fn Deleting() -> impl IntoElement {
        let toasts = ui::Toasts::new();
        let store = Store::new(core(NOWHERE, |_| {}), toasts);
        provide_context(store);
        provide_context(toasts);
        open(store, "111111111".into(), String::new(), SessionKind::FileTransfer);
        let session = store.sessions.list.get_untracked()[0];
        session.live.with(|l| l.handle = None);
        session.state.update(|s| s.connected = true);
        nsh_core::element::desktop::window().id("main").content(move || {
            view()
                .flex_1()
                .child(ui::button(ui::Look::Soft, || "ask-delete", move || {
                    session.files.update(|f| f.local.confirm = true)
                }))
                .child(file_sessions())
        })
    }

    #[test]
    fn deleting_a_file_is_asked_first_and_can_be_called_off() {
        let mut app = desktop(Root::of::<Deleting>());
        app.wait_for("text:ask-delete").unwrap();
        app.press("text:ask-delete").unwrap();
        app.wait_for("text:en-US.files.confirmDelete").unwrap();
        app.press("text:en-US.common.cancel").unwrap();
        app.wait_for_gone("text:en-US.files.confirmDelete", GONE).unwrap();
    }


    /// A bar button that lights while it is on.
    #[component]
    fn Lit() -> impl IntoElement {
        let on = signal(false);
        nsh_core::element::desktop::window().id("main").content(move || {
            view().child(ui::lit_button(
                ui::Look::Danger,
                || ui::Icon::Mic,
                move || if on.get() { "lit" } else { "unlit" },
                move || on.get(),
                move || on.update(|o| *o = !*o),
            ))
        })
    }

    #[test]
    fn a_bar_button_keeps_the_keyboard_as_it_changes() {
        let mut app = desktop(Root::of::<Lit>());
        app.wait_for("label:unlit").unwrap();
        app.press_key("Tab").unwrap();
        app.press_key("Enter").unwrap();
        app.wait_for("label:lit").unwrap();
        app.press_key("Enter").unwrap();
        app.wait_for("label:unlit").unwrap();
    }

}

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
pub use self::model::{AskKind, Call, ChatLine, Dialog, State};
use self::model::{Effect, Setup, apply};
use self::picture::Picture;
use self::term::Terminal;
use self::tunnels::Tunnels;
pub use self::files::size_words;
pub use self::view::{file_sessions, sessions};
use super::store::{Place, Store};
use crate::config::ViewOpts;
use crate::tunnel::Forward;
use crate::controller::{self, Event, FileCmd, TunnelCmd};

/// What a session holds that no screen reads as it is.
struct Live {
    target: String,
    password: String,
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
    next: Stored<u64>,
}

impl Sessions {
    pub fn new() -> Self {
        Sessions { list: signal(Vec::new()), front: signal(0), deck: signal(false), next: stored(0) }
    }

    pub fn get(&self, id: u64) -> Option<Session> {
        self.list.with_untracked(|list| list.iter().find(|s| s.id == id).copied())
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
    let (owner, (state, files, terminal, term_version, tunnels, live)) = create_root(move || {
        let live = Live {
            target,
            password,
            handle: None,
            ring,
            picture: Arc::default(),
            setup,
            held: Held::default(),
            meter: (Instant::now(), 0, 0),
        };
        let files = if kind == SessionKind::FileTransfer { Files::new() } else { Files::default() };
        let state = signal(State::new(kind, cfg.quality, cfg.codec, opts));
        (state, signal(files), stored(Terminal::default()), signal(0_u64), signal(Tunnels::default()), stored(live))
    });
    let session = Session { id, owner, state, files, terminal, term_version, tunnels, live };
    session.connect(store);
    owner.run(move || {
        spawn(async move {
            loop {
                rung.notified().await;
                session.drain(store);
            }
        });
    });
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
                Event::Forward { fwd, bound, error } => self.forwarded(fwd, bound, error),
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
                Effect::Toast(words) => store.toasts.say(words),
                Effect::Split(displays) => {
                    let (target, password) = self.live.with(|l| (l.target.clone(), l.password.clone()));
                    let kind = self.state.with_untracked(|s| s.kind);
                    for display in displays {
                        open_on(store, target.clone(), password.clone(), kind, Some(display));
                    }
                    store.sessions.front.set(self.id);
                }
            }
        }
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
    fn forwarded(&self, fwd: Forward, bound: Option<u16>, error: Option<String>) {
        let mut next = self.tunnels.get_untracked();
        let error = error.unwrap_or_else(|| t!("tunnels.failed").to_string());
        if let Some(port) = next.answered(fwd, bound, error) {
            let address = format!("127.0.0.1:{port}");
            if !tunnels::start_client(&address) {
                next.error = Some(t!("tunnels.noRdp", address = address).to_string());
            }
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
        self.state.set(State::new(old.kind, cfg.quality, cfg.codec, old.opts));
        self.connect(store);
    }

    /// Closes it, after its note when one is wanted.
    pub fn close(&self, store: Store) {
        let wanted = self.live.with(|l| l.setup.ask_for_note);
        let mut state = self.state.get_untracked();
        if state.connected && state.ask_note(wanted, true) {
            self.state.set(state);
            store.sessions.front.set(self.id);
            return;
        }
        self.remove(store);
    }

    fn remove(&self, store: Store) {
        let state = self.state.get_untracked();
        if state.connected && state.opts.lock_after && state.perms.input && state.kind == SessionKind::Control {
            self.send(Msg::Action(RemoteAction::LockScreen));
        }
        self.hang_up();
        let sessions = store.sessions;
        let id = self.id;
        sessions.list.update(|list| list.retain(|s| s.id != id));
        if sessions.front.get_untracked() == id {
            sessions.front.set(sessions.list.with_untracked(|list| list.last().map(|s| s.id).unwrap_or(0)));
        }
        if sessions.list.with_untracked(|list| list.is_empty()) && store.place.get_untracked() == Place::Sessions {
            store.place.set(Place::Home);
        }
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

    pub fn close_dialog(&self) {
        self.state.update(|s| s.dialog = None);
    }

    /// Changes a display or input option and remembers it for this computer.
    pub fn set_opts(&self, store: Store, f: impl FnOnce(&mut ViewOpts)) {
        let mut opts = self.state.with_untracked(|s| s.opts);
        f(&mut opts);
        self.state.update(|s| s.opts = opts);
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
                    store.toasts.say(t!("session.noteSaved"));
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
        store.toasts.say(match saved {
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
        store.toasts.say(t!("session.waitingSwitch"));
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
                        store.toasts.say(t!("session.switchFailed"));
                        break;
                    }
                    if !waiting {
                        // Used: the other computer is in control now.
                        session.state.update(|s| s.opts.lock_after = false);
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

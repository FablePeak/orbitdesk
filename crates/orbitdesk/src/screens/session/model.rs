//! What a session's screen shows, and how the engine's events change it. No
//! interface here: `apply` takes a state and an event and says what else to do.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use nsh_core::prelude::*;
use orbitdesk_proto::msg::{DisplayInfo, HostInfo, LOCKS_AT_END, Msg, Permissions, RemoteAction, SessionKind};

use crate::config::{CodecPref, Quality, ViewOpts};
use crate::controller::Event;

/// Words in the app's language. The language is named, so this needs no
/// screen to ask which one it is.
macro_rules! words {
    ($key:expr $(, $name:ident = $value:expr)*) => {
        t!($key, locale = crate::i18n::current() $(, $name = $value)*)
    };
}

/// How long to keep trying after the other computer restarts.
pub const RESTART_WAIT: Duration = Duration::from_secs(600);

#[derive(Clone, PartialEq, Debug)]
pub struct ChatLine {
    pub mine: bool,
    pub text: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Call {
    #[default]
    None,
    Calling,
    On,
}

/// What the other computer wants before it lets the session in.
#[derive(Clone, PartialEq, Debug)]
pub struct Ask {
    pub kind: AskKind,
    /// The engine's word on what was wrong with the last try.
    pub error: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AskKind {
    /// `waiting`: the person there was also asked to click Accept.
    Password { waiting: bool },
    /// A code from an authenticator app.
    Code,
    /// A Linux account, to start a desktop.
    Linux,
}

/// A question or short form of the session, one at a time.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dialog {
    Note { then_close: bool },
    /// Image quality and frames per second being picked.
    Quality(u8, u16),
    /// The custom scale being picked, in percent.
    Scale(u16),
    OsPassword,
    Restart,
}

/// Frames and bytes of the last second.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Rate {
    pub fps: u32,
    pub bytes_per_sec: usize,
    /// When it was measured; older than a couple of seconds means idle.
    pub at: Option<Instant>,
}

#[derive(Clone, PartialEq)]
pub struct State {
    pub kind: SessionKind,
    /// What is happening while not connected.
    pub status: String,
    pub connected: bool,
    pub closed: Option<String>,
    /// It had connected before it closed: it ended rather than failed.
    pub was_on: bool,
    pub ask: Option<Ask>,
    pub displays: Vec<DisplayInfo>,
    pub display: u8,
    /// The remote screen's size in its pixels.
    pub size: (usize, usize),
    pub perms: Permissions,
    pub info: Option<HostInfo>,
    pub key_changed: bool,
    /// The server's name for this session (relay sessions only): notes go to
    /// the audit log under it.
    pub server_session: Option<String>,
    pub quality: Quality,
    /// Image quality and frames per second, when picked over the presets.
    pub custom_quality: Option<(u8, u16)>,
    pub codec: CodecPref,
    /// Sizes each display over there can switch to, and its size now.
    pub resolutions: BTreeMap<u8, ((u32, u32), Vec<(u32, u32)>)>,
    /// Display and input options, remembered for this computer.
    pub opts: ViewOpts,
    /// The other computer's pointer, in its screen's pixels.
    pub cursor: Option<(i32, i32)>,
    pub chat: Vec<ChatLine>,
    pub chat_open: bool,
    pub unread: usize,
    /// This side records the session: the file and when it started.
    pub recording: Option<(PathBuf, Instant)>,
    /// The other computer records the session itself.
    pub host_recording: bool,
    /// The other computer's sound plays here.
    pub sound: bool,
    pub privacy: bool,
    /// The other computer's mouse and keyboard are blocked.
    pub blocked: bool,
    pub call: Call,
    /// The other computer sends none of its sound while this call is on.
    pub call_quiet: bool,
    pub delay: Option<u32>,
    pub rate: Rate,
    /// Restart was asked for then: the session ending soon after is expected.
    pub restart_asked: Option<Instant>,
    /// The other computer is restarting: reconnecting since then.
    pub restarting: Option<Instant>,
    /// When to try connecting again while it restarts.
    pub retry_at: Option<Instant>,
    /// "Switch sides" was asked with this token at this time.
    pub switching: Option<(String, Instant)>,
    /// The end-of-session note was asked for already.
    pub note_asked: bool,
    pub dialog: Option<Dialog>,
}

impl State {
    pub fn new(kind: SessionKind, quality: Quality, codec: CodecPref, opts: ViewOpts) -> Self {
        State {
            kind,
            status: words!("session.connecting").to_string(),
            connected: false,
            closed: None,
            was_on: false,
            ask: None,
            displays: Vec::new(),
            display: 0,
            size: (0, 0),
            perms: Permissions::NONE,
            info: None,
            key_changed: false,
            server_session: None,
            quality,
            custom_quality: None,
            codec,
            resolutions: BTreeMap::new(),
            opts,
            cursor: None,
            chat: Vec::new(),
            chat_open: false,
            unread: 0,
            recording: None,
            host_recording: false,
            sound: false,
            privacy: false,
            blocked: false,
            call: Call::None,
            call_quiet: false,
            delay: None,
            rate: Rate::default(),
            restart_asked: None,
            restarting: None,
            retry_at: None,
            switching: None,
            note_asked: false,
            dialog: None,
        }
    }

    /// The other computer locks by itself when the session ends, once told to.
    fn host_locks_itself(&self) -> bool {
        self.info.as_ref().is_some_and(|i| i.version.ends_with(LOCKS_AT_END))
    }

    /// What such a computer is to know of "Lock the computer when the session
    /// ends": sent when the session connects with it on, and at every change.
    pub fn lock_wish(&self) -> Option<Msg> {
        (self.connected && self.kind == SessionKind::Control && self.host_locks_itself()).then_some(Msg::LockAtEnd(self.opts.lock_after))
    }

    /// What to ask at hang-up of one that can't be told (0.1.2). Only this way
    /// of ending reaches it.
    pub fn lock_at_hang_up(&self) -> Option<Msg> {
        let wanted = self.connected && self.kind == SessionKind::Control && self.opts.lock_after && self.perms.input;
        (wanted && !self.host_locks_itself()).then_some(Msg::Action(RemoteAction::LockScreen))
    }

    /// Mouse and keyboard go to the other computer.
    pub fn input_on(&self) -> bool {
        self.connected && self.perms.input && self.kind == SessionKind::Control && !self.opts.view_only
    }

    /// The name the other computer gives itself.
    pub fn host_name(&self) -> Option<String> {
        self.info.as_ref().map(|i| i.hostname.clone()).filter(|h| !h.is_empty())
    }

    /// Asks for the end-of-session note, once, when this app asks for notes
    /// and the server knows the session.
    pub fn ask_note(&mut self, wanted: bool, then_close: bool) -> bool {
        if self.note_asked || self.server_session.is_none() || !wanted {
            return false;
        }
        self.note_asked = true;
        self.dialog = Some(Dialog::Note { then_close });
        true
    }
}

/// What the app's settings and the way the session was opened decide.
#[derive(Clone, Copy, Debug, Default)]
pub struct Setup {
    /// Show each display of the other computer in a window of its own.
    pub split_displays: bool,
    /// The display this session was opened for.
    pub want_display: Option<u8>,
    pub ask_for_note: bool,
}

impl Setup {
    /// For another go at the session that `was`: on the display it showed, and
    /// without opening the others again.
    pub fn again(self, was: &State) -> Setup {
        if was.displays.is_empty() { self } else { Setup { want_display: Some(was.display), ..self } }
    }
}

/// What an event asks for beyond the new state.
#[derive(Debug, PartialEq)]
pub enum Effect {
    Send(Msg),
    /// A line to show briefly.
    Toast(String),
    /// Open these displays in sessions of their own.
    Split(Vec<u8>),
}

/// What the engine, the other computer and the server say, and the key that
/// says it in the app's language.
const SAID: &[(&str, &str)] = &[
    ("Connecting…", "session.connecting"),
    ("Connecting directly…", "status.direct"),
    ("Asking the server…", "status.asking"),
    ("Waiting for the other person to accept…", "status.waiting"),
    ("Starting the desktop on the other computer…", "session.startingDesktop"),
    ("Wrong password", "error.wrongPassword"),
    ("wrong password", "error.wrongPassword"),
    ("Wrong code", "settings.twoStep.wrongCode"),
    ("disconnected", "session.disconnected"),
    ("This app only takes incoming sessions", "error.connect.incomingOnlyApp"),
    ("this app only takes incoming sessions", "error.connect.incomingOnlyApp"),
    ("that doesn't look like an ID or an IP address", "error.connect.notAnId"),
    ("that computer is offline", "error.connect.offline"),
    ("no computer has that ID", "error.connect.unknownId"),
    ("access denied", "error.connect.denied"),
    ("the other side hung up", "error.connect.hungUp"),
    ("that computer only lets people in when someone there clicks Accept, and nobody is there", "error.connect.nobodyToAccept"),
    ("the other computer did not answer", "error.connect.noAnswer"),
    ("lost the server connection", "error.connect.serverLost"),
    ("not connected to the server", "error.connect.noServer"),
    ("the server did not answer", "error.connect.serverSilent"),
    ("the other side closed the session", "error.connect.closedThere"),
    ("session ended", "error.connect.closedThere"),
    ("Wrong username or password", "error.signin.wrong"),
    ("Too many failed logins. Try again in 15 minutes.", "error.signin.locked"),
    ("The directory server couldn't check that. Try again later, or ask your admin.", "error.signin.directoryDown"),
    ("This account is disabled", "error.signin.disabled"),
    ("This server sends a code by email at login, but your account has no confirmed email address. Ask your admin.", "error.signin.noEmail"),
    ("That code no longer works. Send a new one.", "error.signin.codeGone"),
    ("Your admin requires two-step verification: log in to the web console once and set it up first", "error.signin.must2fa"),
    ("Log in to the web console once and choose a new password first", "error.signin.mustChange"),
    ("Sign in by email isn't turned on on this server", "error.signin.emailOff"),
    ("That email address isn't valid", "error.signin.badAddress"),
    ("That address can't sign in by email here. Ask your admin.", "error.signin.notHere"),
    ("Your account couldn't be made. Try again later, or ask your admin.", "error.signin.noAccount"),
    ("Your account couldn't be made in Orbitdesk. Ask your admin.", "error.signin.noAccount"),
    ("this device isn't registered with the server yet", "error.signin.deviceUnknown"),
    ("This sign-in has ended. Start again.", "error.signin.ssoEnded"),
    (crate::core::SIGN_IN_REFUSED, "settings.lockedWhileControlled"),
    ("The sign-in didn't work", "error.signin.ssoFailed"),
    ("Too many codes were sent. Wait a few minutes and try again.", "error.signin.tooManyCodes"),
    ("The email couldn't be sent. Try again later, or ask your admin.", "error.signin.notSent"),
    ("Too many attempts from this address; wait a few minutes", "error.server.tooManyAttempts"),
    ("that is this device", "error.server.thisDevice"),
    ("that computer's user is disabled on the server", "error.server.ownerDisabled"),
    ("that computer doesn't take incoming sessions", "error.server.noIncoming"),
    ("that device is disabled", "error.server.deviceDisabled"),
    ("that device doesn't accept incoming sessions (set by the server's admin)", "error.server.adminNoIncoming"),
    ("that device only lets in people logged in to this server; log in under Settings › Account", "error.server.loginRequired"),
    ("your account is disabled", "error.server.accountDisabled"),
    ("your account has no access to that device (ask an admin for an access rule)", "error.server.noAccess"),
    ("that computer has too many session requests waiting; try again in a moment", "error.server.queueFull"),
    ("the device did not answer", "error.server.deviceSilent"),
    ("your control role doesn't allow seeing the screen", "error.role.screen"),
    ("your control role doesn't allow file transfer", "error.role.files"),
    ("your control role doesn't allow TCP tunnels", "error.role.tunnel"),
    ("your control role doesn't allow the terminal", "error.role.terminal"),
    ("your control role doesn't allow the camera", "error.role.camera"),
    ("this computer doesn't accept incoming sessions (managed by its organization)", "error.host.managedNoIncoming"),
    ("your IP address isn't on this computer's whitelist", "error.host.ip"),
    ("this computer only lets in people logged in to its server", "error.host.loginRequired"),
    ("this computer only lets people in while its Orbitdesk window is open", "error.host.windowClosed"),
    ("seeing the screen isn't allowed on this computer", "error.host.screen"),
    ("file transfer isn't allowed on this computer", "error.host.files"),
    ("file transfer isn't allowed in this session", "error.host.files"),
    ("cancelled", "files.cancelled"),
    ("TCP tunnels aren't allowed on this computer", "error.host.tunnel"),
    ("the terminal isn't allowed on this computer", "error.host.terminal"),
    ("the camera isn't allowed on this computer", "error.host.camera"),
    ("the other person didn't accept", "error.host.notAccepted"),
    ("the other person didn't answer", "error.host.notAnswered"),
    ("took too long", "error.host.tookTooLong"),
    ("nobody is at that computer to accept", "error.host.nobodyThere"),
    ("too many wrong passwords", "error.host.tooManyWrong"),
    ("too many wrong passwords, try again in a minute", "error.host.tooManyWrongWait"),
    ("a password is needed", "error.host.passwordNeeded"),
    ("no Linux account was given", "error.host.noLinuxAccount"),
    ("couldn't sign in to that Linux account", "error.host.linuxSignInFailed"),
    ("this computer has no camera", "error.host.noCamera"),
    (crate::camera::NO_PICTURE, "error.host.noPicture"),
    ("the screen didn't lock", "error.host.notLocked"),
    ("the computer was asked to lock but doesn't say whether it did", "error.host.lockUnknown"),
    ("switching sides needs control of this computer", "error.switch.needsControl"),
    ("nobody is at the other computer to see the switched session", "error.switch.nobodyThere"),
    ("this session came straight over the network, without an ID to connect back to", "error.switch.noId"),
    ("that switch request isn't valid", "error.switch.invalid"),
    ("voice calls aren't allowed in this session", "error.voice.notAllowed"),
    ("nobody is at that computer to answer", "error.voice.nobodyThere"),
];

/// The engine, the other computer and the server speak English; this says
/// what they say in the app's language. Anything it doesn't know stays as it
/// is, starting in upper case.
pub fn engine_words(english: &str) -> String {
    if let Some(address) = english.strip_suffix(" didn't answer. Direct access may be off on that computer") {
        return words!("error.connect.directNoAnswer", address = address).to_string();
    }
    if let Some((address, error)) = english.strip_prefix("can't reach ").and_then(|rest| rest.split_once(": ")) {
        return words!("error.connect.unreachable", address = address, error = error).to_string();
    }
    if let Some(minutes) = english.strip_prefix("closed after ").and_then(|rest| rest.strip_suffix(" minutes without activity")) {
        return words!("error.host.idle", minutes = minutes).to_string();
    }
    // What is wrong with an address typed into the whitelist.
    if let Some(rest) = english.strip_prefix('"') {
        if let Some(entry) = rest.strip_suffix("\" isn't an IP address or range") {
            return words!("error.whitelist.notAnAddress", entry = entry).to_string();
        }
        if let Some(entry) = rest.strip_suffix("\" has a bad range size") {
            return words!("error.whitelist.badRange", entry = entry).to_string();
        }
    }
    let said = || SAID.iter().find(|(words, _)| *words == english).map(|(_, key)| *key);
    let key = if english == crate::controller::KEY_CHANGED { Some("session.keyChanged") } else { said() };
    let Some(key) = key else { return capitalize(english) };
    words!(key).to_string()
}

/// The first letter in upper case: the engine's errors start in lower case.
pub fn capitalize(words: &str) -> String {
    let mut chars = words.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

/// Applies one event. Frames are not events here: their pixels go to the
/// picture.
pub fn apply(s: &mut State, setup: &Setup, now: Instant, event: Event) -> Vec<Effect> {
    let mut out = Vec::new();
    let toast = |words: String, out: &mut Vec<Effect>| out.push(Effect::Toast(words));
    match event {
        Event::Status(status) => {
            if s.restarting.is_none() {
                s.status = engine_words(&status);
            }
        }
        Event::NeedPassword { waiting, error } => s.ask = Some(Ask { kind: AskKind::Password { waiting }, error: error.map(|e| engine_words(&e)) }),
        Event::NeedCode { error } => s.ask = Some(Ask { kind: AskKind::Code, error: error.map(|e| engine_words(&e)) }),
        Event::NeedLinuxLogin { error } => s.ask = Some(Ask { kind: AskKind::Linux, error: error.map(|e| engine_words(&e)) }),
        Event::Perms(perms) => s.perms = perms,
        Event::Connected { displays, perms, info, key_changed, session, .. } => {
            let back = s.restarting.take().is_some();
            s.server_session = session;
            s.note_asked = false;
            s.retry_at = None;
            s.connected = true;
            s.closed = None;
            s.ask = None;
            s.display = displays.iter().find(|d| d.primary).map(|d| d.index).unwrap_or(0);
            match setup.want_display.filter(|d| displays.iter().any(|x| x.index == *d)) {
                Some(d) => {
                    if d != s.display {
                        s.display = d;
                        out.push(Effect::Send(Msg::SelectDisplay(d)));
                    }
                }
                // The first window keeps the main display; each other one
                // opens in a window of its own.
                None if setup.want_display.is_none()
                    && setup.split_displays
                    && !back
                    && matches!(s.kind, SessionKind::Control | SessionKind::View) =>
                {
                    let others: Vec<u8> = displays.iter().map(|d| d.index).filter(|i| *i != s.display).collect();
                    if !others.is_empty() {
                        out.push(Effect::Split(others));
                    }
                }
                None => {}
            }
            s.displays = displays;
            s.perms = perms;
            s.info = info;
            s.key_changed = key_changed;
            s.status.clear();
            if !matches!(s.kind, SessionKind::FileTransfer | SessionKind::Tunnel) {
                let (quality, fps) = s.custom_quality.unwrap_or_else(|| s.quality.preset());
                out.push(Effect::Send(Msg::SetQuality { quality, fps }));
            }
            if s.kind == SessionKind::Control && (s.opts.follow_cursor || s.opts.follow_window) {
                out.push(Effect::Send(Msg::SetFollow { cursor: s.opts.follow_cursor, window: s.opts.follow_window }));
            }
            // A new session there knows nothing of it yet, and takes it as off.
            if s.opts.lock_after {
                out.extend(s.lock_wish().map(Effect::Send));
            }
            if back {
                toast(words!("session.back").to_string(), &mut out);
            }
        }
        Event::Cursor { x, y } => s.cursor = Some((x, y)),
        Event::FollowDisplay(d) => {
            if d != s.display && s.displays.iter().any(|x| x.index == d) {
                s.display = d;
                s.cursor = None;
                out.push(Effect::Send(Msg::SelectDisplay(d)));
            }
        }
        Event::Delay(ms) => s.delay = Some(ms),
        Event::Chat(text) => {
            s.chat.push(ChatLine { mine: false, text });
            if !s.chat_open {
                s.unread += 1;
            }
        }
        Event::Recording { on, file, error } => {
            if let Some(error) = error {
                toast(engine_words(&error), &mut out);
            } else if on {
                s.recording = file.map(|f| (f, now));
            } else {
                s.recording = None;
                if let Some(name) = file.filter(|f| f.exists()).and_then(|f| f.file_stem().map(|n| n.to_string_lossy().into_owned())) {
                    toast(words!("session.recordingSaved", path = name).to_string(), &mut out);
                }
            }
        }
        Event::HostRecording(on) => s.host_recording = on,
        Event::Sound { on, error } => {
            s.sound = on;
            if let Some(error) = error {
                toast(words!("session.noSound", error = error).to_string(), &mut out);
            }
        }
        Event::Voice { on, error, quiet } => {
            let was = s.call;
            s.call = if on { Call::On } else { Call::None };
            s.call_quiet = quiet;
            if let Some(error) = error {
                toast(engine_words(&error), &mut out);
            } else if on && was != Call::On {
                toast(words!("session.callStarted").to_string(), &mut out);
            } else if !on && was != Call::None {
                toast(words!("session.callEnded").to_string(), &mut out);
            }
        }
        Event::CopyTooBig { there: false } => toast(words!("session.copyTooBig").to_string(), &mut out),
        Event::CopyTooBig { there: true } => toast(words!("session.copyTooBigThere").to_string(), &mut out),
        Event::Displays(displays) => {
            // As over there: the one shown stays, or the last there is. The
            // sizes each can switch to come after.
            let shown = s.display.min(displays.len().saturating_sub(1) as u8);
            if shown != s.display {
                s.display = shown;
                s.cursor = None;
            }
            s.resolutions.clear();
            s.displays = displays;
        }
        Event::Resolutions { display, current, list } => {
            if let Some(d) = s.displays.iter_mut().find(|d| d.index == display) {
                (d.width, d.height) = current;
            }
            s.resolutions.insert(display, (current, list));
        }
        Event::Printed { file, error } => match (file, error) {
            // Kept, though it didn't print: why is in the log.
            (Some(f), Some(_)) => toast(words!("session.savedNotPrinted", path = f.display().to_string()).to_string(), &mut out),
            (None, Some(e)) => toast(words!("session.printFailed", error = e).to_string(), &mut out),
            (Some(f), None) => toast(words!("session.printed", path = f.display().to_string()).to_string(), &mut out),
            (None, None) => {}
        },
        Event::Privacy { on, error } => {
            s.privacy = on;
            match error {
                Some(error) => toast(engine_words(&error), &mut out),
                None if on => toast(words!("session.privacyOn").to_string(), &mut out),
                None => toast(words!("session.privacyOff").to_string(), &mut out),
            }
        }
        Event::ActionDone { action, error: Some(error) } => {
            match action {
                RemoteAction::Restart | RemoteAction::Elevate => s.restart_asked = None,
                RemoteAction::SwitchSides => s.switching = None,
                RemoteAction::BlockInputOn | RemoteAction::BlockInputOff => s.blocked = action == RemoteAction::BlockInputOn,
                _ => {}
            }
            toast(engine_words(&error), &mut out);
        }
        Event::ActionDone { action, error: None } => match action {
            RemoteAction::BlockInputOn => {
                s.blocked = true;
                toast(words!("session.theirInputBlocked").to_string(), &mut out);
            }
            RemoteAction::BlockInputOff => {
                s.blocked = false;
                toast(words!("session.theirInputBack").to_string(), &mut out);
            }
            RemoteAction::Restart => {
                s.restart_asked = Some(now);
                toast(words!("session.restarting").to_string(), &mut out);
            }
            RemoteAction::LockScreen => toast(words!("session.lockedThere").to_string(), &mut out),
            RemoteAction::Elevate => {
                // Like a restart: the session ends, then comes back.
                s.restart_asked = Some(now);
                toast(words!("session.elevating", app = crate::screens::brand::name()).to_string(), &mut out);
            }
            _ => {}
        },
        Event::Closed(reason) => {
            let was = s.connected;
            s.was_on = was;
            s.connected = false;
            s.ask = None;
            // A note being written outlives the session it is about.
            if matches!(s.dialog, Some(Dialog::Note { .. })) {
                s.note_asked = true;
            } else {
                s.dialog = None;
            }
            s.recording = None;
            s.sound = false;
            s.privacy = false;
            s.blocked = false;
            s.call = Call::None;
            // Expected after a restart: wait for the computer to come back.
            if was && s.restart_asked.is_some_and(|t| now.duration_since(t) < Duration::from_secs(120)) {
                s.restart_asked = None;
                s.restarting = Some(now);
            }
            if let Some(since) = s.restarting {
                if now.duration_since(since) < RESTART_WAIT {
                    s.retry_at = Some(now + Duration::from_secs(if was { 15 } else { 5 }));
                    s.status = words!("session.waitingBack").to_string();
                } else {
                    s.restarting = None;
                    s.closed = Some(words!("session.notBack").to_string());
                }
            } else {
                s.closed = Some(engine_words(&reason));
                if was {
                    s.ask_note(setup.ask_for_note, false);
                }
            }
        }
        // Terminals, files and tunnels read their own events.
        _ => {}
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reasons_are_said_in_the_app_language() {
        // `t!` reads the language, which needs nsh's runtime.
        let runtime = nsh_core::element::Runtime::default();
        let _entered = runtime.enter();
        // Without the app's words `t!` answers with the key.
        for (said, key) in [
            ("that computer is offline", "error.connect.offline"),
            ("10.0.0.9:21801 didn't answer. Direct access may be off on that computer", "error.connect.directNoAnswer"),
            ("can't reach 10.0.0.9:21801: refused", "error.connect.unreachable"),
        ] {
            assert!(engine_words(said).ends_with(key), "{said}");
        }
        assert_eq!(engine_words("something new"), "Something new");
        let english: std::collections::HashMap<String, String> = serde_json::from_str(include_str!("../../../locales/en.json")).unwrap();
        for (_, key) in SAID {
            assert!(english.contains_key(*key), "{key}");
        }
    }

    fn state() -> State {
        State::new(SessionKind::Control, Quality::default(), CodecPref::default(), ViewOpts::default())
    }

    fn display(index: u8, primary: bool) -> DisplayInfo {
        DisplayInfo { index, name: String::new(), width: 1920, height: 1080, primary }
    }

    fn connected(displays: Vec<DisplayInfo>) -> Event {
        Event::Connected {
            displays,
            perms: Permissions::NONE,
            info: None,
            fingerprint: String::new(),
            key_changed: false,
            session: Some("s1".into()),
        }
    }

    /// A 0.1.2 host would drop the session at the new message: it is asked to
    /// lock at hang-up, as before, and a new host never that way too.
    #[test]
    fn a_host_is_told_of_lock_at_the_end_only_when_it_takes_it() {
        // `t!` reads the language, which needs nsh's runtime.
        let runtime = nsh_core::element::Runtime::default();
        let _entered = runtime.enter();
        let ask = Msg::Action(RemoteAction::LockScreen);
        let connect = |version: &str, kind: SessionKind, lock_after: bool| {
            let mut s = state();
            s.kind = kind;
            s.opts.lock_after = lock_after;
            let mut event = connected(vec![display(0, true)]);
            if let Event::Connected { info, perms, .. } = &mut event {
                *info = Some(HostInfo { id: String::new(), hostname: String::new(), os: String::new(), username: String::new(), version: version.into() });
                *perms = Permissions::ALL;
            }
            let effects = apply(&mut s, &Setup::default(), Instant::now(), event);
            let told: Vec<Msg> = effects
                .into_iter()
                .filter_map(|e| match e {
                    Effect::Send(m @ (Msg::LockAtEnd(_) | Msg::Action(_))) => Some(m),
                    _ => None,
                })
                .collect();
            (s, told)
        };
        let new = "0.2.0+lockatend";

        let (mut s, told) = connect(new, SessionKind::Control, true);
        assert_eq!((told, s.lock_at_hang_up()), (vec![Msg::LockAtEnd(true)], None));
        s.opts.lock_after = false;
        assert_eq!(s.lock_wish(), Some(Msg::LockAtEnd(false)), "switched off");

        // Off from the start: nothing to say.
        let (s, told) = connect(new, SessionKind::Control, false);
        assert_eq!((told, s.lock_at_hang_up()), (Vec::new(), None));

        let (mut s, told) = connect("0.1.2", SessionKind::Control, true);
        assert_eq!((told, s.lock_wish(), s.lock_at_hang_up()), (Vec::new(), None, Some(ask)));
        s.perms.input = false;
        assert_eq!(s.lock_at_hang_up(), None, "no leave to type there, as before");

        let (s, told) = connect(new, SessionKind::View, true);
        assert_eq!((told, s.lock_wish(), s.lock_at_hang_up()), (Vec::new(), None, None));
    }

    #[test]
    fn connecting_picks_the_primary_display_and_sends_the_quality() {
        // `t!` reads the language, which needs nsh's runtime.
        let runtime = nsh_core::element::Runtime::default();
        let _entered = runtime.enter();
        let mut s = state();
        let effects = apply(&mut s, &Setup::default(), Instant::now(), connected(vec![display(0, false), display(1, true)]));
        assert!(s.connected && s.display == 1);
        assert_eq!(effects.len(), 1, "{effects:?}");
        assert!(matches!(effects[0], Effect::Send(Msg::SetQuality { .. })));
    }

    #[test]
    fn the_display_shown_follows_the_displays_there_are() {
        // `t!` reads the language, which needs nsh's runtime.
        let runtime = nsh_core::element::Runtime::default();
        let _entered = runtime.enter();
        let mut s = state();
        apply(&mut s, &Setup::default(), Instant::now(), connected(vec![display(0, true), display(1, false)]));
        s.display = 1;
        s.resolutions.insert(1, ((1920, 1080), vec![(1920, 1080), (1280, 720)]));
        // The one shown is unplugged: the last there is, and no old sizes.
        apply(&mut s, &Setup::default(), Instant::now(), Event::Displays(vec![display(0, true)]));
        assert!(s.display == 0 && s.displays.len() == 1 && s.resolutions.is_empty());
        // Plugged in again: the one shown stays.
        apply(&mut s, &Setup::default(), Instant::now(), Event::Displays(vec![display(0, true), display(1, false)]));
        assert!(s.display == 0 && s.displays.len() == 2);
    }

    #[test]
    fn a_copy_too_big_to_share_is_said_for_whose_it_was() {
        // `t!` reads the language, which needs nsh's runtime.
        let runtime = nsh_core::element::Runtime::default();
        let _entered = runtime.enter();
        let mut s = state();
        let mut said = |there| match &apply(&mut s, &Setup::default(), Instant::now(), Event::CopyTooBig { there })[..] {
            [Effect::Toast(words)] => words.clone(),
            other => panic!("{other:?}"),
        };
        assert_ne!(said(false), said(true));
    }

    #[test]
    fn displays_in_windows_split_the_others_off() {
        // `t!` reads the language, which needs nsh's runtime.
        let runtime = nsh_core::element::Runtime::default();
        let _entered = runtime.enter();
        let mut s = state();
        let setup = Setup { split_displays: true, ..Default::default() };
        let effects = apply(&mut s, &setup, Instant::now(), connected(vec![display(0, true), display(1, false)]));
        assert!(effects.contains(&Effect::Split(vec![1])));
        // A window opened for one display asks for it instead.
        let mut s = state();
        let setup = Setup { split_displays: true, want_display: Some(1), ..Default::default() };
        let effects = apply(&mut s, &setup, Instant::now(), connected(vec![display(0, true), display(1, false)]));
        assert!(effects.contains(&Effect::Send(Msg::SelectDisplay(1))));
        assert!(!effects.iter().any(|e| matches!(e, Effect::Split(_))));
    }

    #[test]
    fn another_go_keeps_the_display_and_splits_nothing_off() {
        // `t!` reads the language, which needs nsh's runtime.
        let runtime = nsh_core::element::Runtime::default();
        let _entered = runtime.enter();
        let two = || connected(vec![display(0, true), display(1, false)]);
        let mut s = state();
        let setup = Setup { split_displays: true, ..Default::default() };
        apply(&mut s, &setup, Instant::now(), two());
        // The second one was picked in this window.
        s.display = 1;
        apply(&mut s, &setup, Instant::now(), Event::Closed("gone".into()));
        let setup = setup.again(&s);
        let mut s = state();
        let effects = apply(&mut s, &setup, Instant::now(), two());
        assert_eq!(s.display, 1);
        assert!(effects.contains(&Effect::Send(Msg::SelectDisplay(1))));
        assert!(!effects.iter().any(|e| matches!(e, Effect::Split(_))));
        // A try that never connected changes nothing.
        assert_eq!(Setup::default().again(&state()).want_display, None);
    }

    #[test]
    fn what_the_others_say_is_put_in_the_apps_words() {
        // `t!` reads the language, which needs nsh's runtime.
        let runtime = nsh_core::element::Runtime::default();
        let _entered = runtime.enter();
        assert_eq!(engine_words("session ended"), words!("error.connect.closedThere"));
        assert_eq!(engine_words("Wrong username or password"), words!("error.signin.wrong"));
        assert_eq!(engine_words("closed after 10 minutes without activity"), words!("error.host.idle", minutes = "10"));
        let refused = |entry: &str| orbitdesk_proto::ipmatch::parse_list([entry]).unwrap_err();
        assert_eq!(engine_words(&refused("nonsense")), words!("error.whitelist.notAnAddress", entry = "nonsense"));
        assert_eq!(engine_words(&refused("10.0.0.1/40")), words!("error.whitelist.badRange", entry = "10.0.0.1/40"));
    }

    #[test]
    fn a_restart_waits_for_the_computer_and_gives_up_in_the_end() {
        // `t!` reads the language, which needs nsh's runtime.
        let runtime = nsh_core::element::Runtime::default();
        let _entered = runtime.enter();
        let mut s = state();
        let start = Instant::now();
        let setup = Setup { ask_for_note: true, ..Default::default() };
        apply(&mut s, &setup, start, connected(vec![display(0, true)]));
        apply(&mut s, &setup, start, Event::ActionDone { action: RemoteAction::Restart, error: None });
        apply(&mut s, &setup, start, Event::Closed("gone".into()));
        assert!(s.restarting.is_some() && s.closed.is_none() && s.dialog.is_none());
        assert_eq!(s.retry_at, Some(start + Duration::from_secs(15)));
        apply(&mut s, &setup, start + RESTART_WAIT, Event::Closed("gone".into()));
        assert!(s.restarting.is_none() && s.closed.is_some());
    }

    #[test]
    fn a_session_that_ends_asks_for_its_note_once() {
        // `t!` reads the language, which needs nsh's runtime.
        let runtime = nsh_core::element::Runtime::default();
        let _entered = runtime.enter();
        let mut s = state();
        let setup = Setup { ask_for_note: true, ..Default::default() };
        apply(&mut s, &setup, Instant::now(), connected(vec![display(0, true)]));
        apply(&mut s, &setup, Instant::now(), Event::Closed("closed there".into()));
        assert_eq!(s.dialog, Some(Dialog::Note { then_close: false }));
        assert_eq!(s.closed.as_deref(), Some("Closed there"));
        assert!(!s.ask_note(true, true));
    }

    #[test]
    fn a_note_being_written_stays_when_the_session_ends() {
        // `t!` reads the language, which needs nsh's runtime.
        let runtime = nsh_core::element::Runtime::default();
        let _entered = runtime.enter();
        for asked_for in [false, true] {
            let mut s = state();
            let setup = Setup { ask_for_note: asked_for, ..Default::default() };
            apply(&mut s, &setup, Instant::now(), connected(vec![display(0, true)]));
            // Opened from the bar.
            s.dialog = Some(Dialog::Note { then_close: false });
            apply(&mut s, &setup, Instant::now(), Event::Closed("closed there".into()));
            assert_eq!(s.dialog, Some(Dialog::Note { then_close: false }));
            assert!(!s.ask_note(true, true));
        }
    }

    #[test]
    fn chat_counts_what_was_not_seen() {
        // `t!` reads the language, which needs nsh's runtime.
        let runtime = nsh_core::element::Runtime::default();
        let _entered = runtime.enter();
        let mut s = state();
        apply(&mut s, &Setup::default(), Instant::now(), Event::Chat("hi".into()));
        s.chat_open = true;
        apply(&mut s, &Setup::default(), Instant::now(), Event::Chat("there".into()));
        assert_eq!((s.unread, s.chat.len()), (1, 2));
    }
}

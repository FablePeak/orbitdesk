//! What the screens read of the running engine, kept as signals: the engine
//! says it changed, and `refresh` writes what differs, so only that redraws.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use nsh_core::prelude::*;
use orbitdesk_proto::book::{Book, BookOp};
use orbitdesk_proto::msg::SessionKind;

use super::{Handle, browse::Browse, incoming::Person, job::Jobs, peers::Tab, session, session::Sessions};
use crate::{
    books::Which,
    config::Config,
    core::{CoreRef, Link},
    graphics::Graphics,
    ui::Toasts,
};

/// How long a session may take to be listed after it was let in.
const ARRIVES_WITHIN: Duration = Duration::from_secs(10);

/// The places the rail goes to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Place {
    #[default]
    Home,
    Sessions,
    Files,
    Incoming,
    Settings,
    SignIn,
    /// Reached from Settings; not on the rail.
    Recordings,
}

impl Place {
    /// Whether the window has this place now: an organization hides some, and
    /// a custom client that only takes sessions, or only opens them, has no
    /// use for others.
    pub fn there(self, cfg: &Config) -> bool {
        match self {
            Place::Home => true,
            Place::Sessions | Place::Files => cfg.outgoing_allowed(),
            Place::Incoming => !cfg.outgoing_only(),
            Place::Settings => !cfg.settings_hidden(),
            // It is reached from the General settings.
            Place::Recordings => !cfg.settings_hidden() && !cfg.flag("hide-general-settings"),
            Place::SignIn => !cfg.flag("disable-account"),
        }
    }

    /// Whether it can be looked at. The account is shown on the rail where the
    /// settings are closed, as it says who is signed in, but goes nowhere then.
    pub fn opens(self, cfg: &Config) -> bool {
        self.there(cfg) && !(self == Place::SignIn && cfg.settings_hidden())
    }
}

/// The app's settings as a screen reads them. They compare by when they were
/// taken, so every change of the settings redraws what reads them.
#[derive(Clone)]
pub struct Settings(Arc<Config>);

impl std::ops::Deref for Settings {
    type Target = Config;
    fn deref(&self) -> &Config {
        &self.0
    }
}

impl PartialEq for Settings {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

#[derive(Clone, Copy)]
pub struct Store {
    core: Stored<Handle>,
    pub place: Signal<Place>,
    pub cfg: Signal<Settings>,
    pub link: Signal<Link>,
    /// This computer's ID; empty until the server gave one.
    pub id: Signal<SharedString>,
    pub otp: Signal<SharedString>,
    pub account: Signal<Option<SharedString>>,
    /// Computers the server says are online.
    pub online: Signal<HashSet<String>>,
    /// How many ask to get in, and how many are in.
    pub asking: Signal<usize>,
    pub connected: Signal<usize>,
    /// Someone controls this computer without leave to change its settings.
    pub shut: Signal<bool>,
    /// Goes up with every refresh, for what reads the engine directly.
    pub changes: Signal<u64>,
    /// Home shows the 3D scene rather than the list.
    pub orbit: Signal<bool>,
    /// What there is to draw with; goes to `Nothing` when the card is lost.
    pub graphics: Signal<Graphics>,
    /// A session sent the main window to full screen: nothing but the other
    /// computer's screen is shown.
    pub full_screen: Signal<bool>,
    /// The main window is to stay on top; its sessions share the switch.
    pub on_top: Signal<bool>,
    /// The sessions opened from here.
    pub sessions: Sessions,
    /// What Home's list shows and how it is narrowed.
    pub browse: Browse,
    /// How far a recording's export is, in percent, while one runs.
    pub exporting: Signal<Option<u32>>,
    pub toasts: Toasts,
    /// Let in just now, until the session is listed.
    pub accepting: Signal<Option<Person>>,
    /// The lines of chat from each visitor that have been in front of the
    /// person here.
    pub chat_seen: Signal<HashMap<String, usize>>,
    /// Counts the sessions this computer opened because the other side asked.
    pub switched: Signal<u64>,
    /// How many times the windows were made anew, as they couldn't be drawn.
    pub redraws: Signal<u32>,
    /// A newer release, once a check finds one, and whether it is installing.
    pub update: Signal<Option<crate::update::Release>>,
    pub updating: Signal<bool>,
    /// The root's, for timers that outlive the screen that starts them.
    owner: Owner,
}

impl Store {
    pub fn new(core: CoreRef, toasts: Toasts) -> Self {
        let cfg = core.cfg();
        let graphics = core.graphics.get().copied().unwrap_or(Graphics::Card);
        let store = Store {
            core: stored(Handle(core)),
            place: signal(Place::Home),
            cfg: signal(Settings(Arc::new(cfg))),
            link: signal(Link::Connecting),
            id: signal(SharedString::default()),
            otp: signal(SharedString::default()),
            account: signal(None),
            online: signal(HashSet::new()),
            asking: signal(0),
            connected: signal(0),
            shut: signal(false),
            changes: signal(0),
            orbit: signal(true),
            graphics: signal(graphics),
            full_screen: signal(false),
            on_top: signal(false),
            sessions: Sessions::new(),
            browse: Browse::new(),
            exporting: signal(None),
            toasts,
            accepting: signal(None),
            chat_seen: signal(HashMap::new()),
            switched: signal(0),
            redraws: signal(0),
            update: signal(None),
            updating: signal(false),
            owner: Owner::current(),
        };
        store.refresh();
        store
    }

    /// The running engine.
    pub fn core(&self) -> CoreRef {
        self.core.with(|c| c.0.clone())
    }

    /// Reads the engine's state again.
    pub fn refresh(&self) {
        let core = self.core();
        // Something copied here that couldn't be shared.
        if std::mem::take(&mut core.state.lock().unwrap().copy_too_big) {
            self.toasts.say(t!("session.copyTooBig"));
        }
        // Something the books want said once.
        let notice = core.state.lock().unwrap().books.notice.take();
        if let Some(words) = notice {
            self.toasts.say(words);
        }
        let awaited = self.accepting.with_untracked(|a| a.as_ref().map(|a| a.session.clone()));
        // Copy out first: setting a signal can run code that reads the engine.
        let (cfg, link, id, otp, account, online, asking, connected, shut, arrived) = {
            let s = core.state.lock().unwrap();
            (
                s.cfg.clone(),
                s.link.clone(),
                s.id.clone().unwrap_or_default(),
                s.otp.clone(),
                s.account.clone(),
                s.online.clone(),
                s.asks.len(),
                s.incoming.len(),
                s.shut_by_peer(),
                awaited.is_some_and(|w| s.incoming.iter().any(|i| i.session == w)),
            )
        };
        // What the window no longer has is left before the screens hear of it.
        if !self.place.get_untracked().opens(&cfg) {
            self.place.set(Place::Home);
        }
        if self.browse.tab.get_untracked().hidden(&cfg) {
            self.browse.tab.set(Tab::Recent);
            // And what was being asked about it.
            self.browse.ask.set(None);
        }
        self.cfg.set(Settings(Arc::new(cfg)));
        self.link.set(link);
        self.id.set(id.into());
        self.otp.set(otp.into());
        self.account.set(account.map(Into::into));
        self.online.set(online);
        self.asking.set(asking);
        self.connected.set(connected);
        self.shut.set(shut);
        if arrived {
            self.accepting.set(None);
        }
        self.changes.update(|n| *n += 1);
    }

    /// Work whose answer comes back whichever screen is shown by then.
    pub(super) fn jobs(&self) -> Jobs {
        Jobs::of(self.owner)
    }

    /// `person` is being let in: their card stays until the session is
    /// listed, so the window that shows it does not close in between.
    pub(super) fn accept(&self, person: Person) {
        let (accepting, session) = (self.accepting, person.session.clone());
        accepting.set(Some(person));
        self.owner.run(|| {
            let _ = set_timeout(ARRIVES_WITHIN, move || {
                if accepting.with_untracked(|a| a.as_ref().is_some_and(|a| a.session == session)) {
                    accepting.set(None);
                }
            });
        });
    }

    /// The address book shown, its contents and whether it can be changed
    /// here; this computer's own when a server one is gone. Follows
    /// [`Self::changes`].
    pub fn shown_book(&self) -> (Which, Book, bool) {
        self.changes.get();
        let core = self.core();
        let chosen = self.browse.book.get().unwrap_or_else(|| {
            let personal = core.state.lock().unwrap().books.personal().map(|b| b.id);
            personal.map_or(Which::Local, Which::Server)
        });
        if let Some((book, writable)) = core.book(chosen).filter(|_| chosen != Which::Local) {
            return (chosen, book, writable);
        }
        let (book, writable) = core.book(Which::Local).unwrap_or_default();
        (Which::Local, book, writable)
    }

    pub fn book_name(&self, which: Which) -> String {
        match which {
            Which::Local => t!("books.local").to_string(),
            Which::Server(id) => {
                self.core().state.lock().unwrap().books.info(id).map(|b| b.name.clone()).unwrap_or_default()
            }
        }
    }

    /// Changes the shown book, or says why not. Whether it did.
    pub fn edit_book(&self, ops: Vec<BookOp>) -> bool {
        let (which, _, writable) = untracked(|| self.shown_book());
        if !writable {
            self.toasts.say(t!("books.readOnlyNotice"));
            return false;
        }
        match self.core().book_apply(which, ops) {
            Ok(()) => {
                self.refresh();
                true
            }
            Err(e) => {
                self.toasts.say(e);
                false
            }
        }
    }

    /// Changes a setting and saves it: what the app does by itself, and what
    /// isn't a setting of this computer (its address book, how a session is
    /// viewed). A setting the person chooses goes through [`Self::choose`].
    pub fn change(&self, f: impl FnOnce(&mut Config)) {
        self.core().update_cfg(f);
        self.refresh();
    }

    /// Whether a screen may change this computer's settings now: not while
    /// someone controls it without leave to. Says why when it may not. Asks
    /// the engine, so it is right even before the screens have heard.
    pub fn may_change(&self) -> bool {
        let shut = self.core().state.lock().unwrap().shut_by_peer();
        if shut {
            self.toasts.say(t!("settings.lockedWhileControlled"));
            // What let them try is out of date.
            self.refresh();
        }
        !shut
    }

    /// A setting the person chose: changed and saved, unless this computer's
    /// settings are locked just now. Whether it was.
    pub fn choose(&self, f: impl FnOnce(&mut Config)) -> bool {
        let may = self.may_change();
        if may {
            self.change(f);
        }
        may
    }

    /// A computer controlled from here asked to switch sides: it gets to
    /// control this one, so a session to it opens with the token it was handed.
    fn switch_back(&self) {
        let asked = std::mem::take(&mut self.core().state.lock().unwrap().switch_out);
        // A client that only takes sessions opens none back.
        if !asked.is_empty() && !self.cfg.with_untracked(|c| c.outgoing_allowed()) {
            return self.toasts.say(t!("error.connect.incomingOnlyApp"));
        }
        for (id, token) in asked {
            session::open(*self, id, token, SessionKind::Control);
            self.switched.update(|n| *n += 1);
        }
    }

    /// Refreshes whenever the engine says it changed, for as long as the
    /// screen that asks lives.
    pub fn watch(&self) {
        let core = self.core();
        let changed = Arc::new(tokio::sync::Notify::new());
        let ring = changed.clone();
        *core.notify.lock().unwrap() = Some(Box::new(move || ring.notify_one()));
        let store = *self;
        spawn(async move {
            loop {
                changed.notified().await;
                store.refresh();
                store.switch_back();
            }
        });
    }
}

/// The app's store, provided by the root.
pub fn store() -> Store {
    use_context::<Store>().expect("the root provides the store")
}

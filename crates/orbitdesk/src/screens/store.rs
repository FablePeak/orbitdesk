//! What the screens read of the running engine, kept as signals: the engine
//! says it changed, and `refresh` writes what differs, so only that redraws.

use std::collections::HashSet;
use std::sync::Arc;

use nsh_core::prelude::*;
use orbitdesk_proto::msg::SessionKind;

use super::{Handle, session::Sessions};
use crate::{
    config::Config,
    core::{CoreRef, Link},
    ui::Toasts,
};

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
    /// The sessions opened from here.
    pub sessions: Sessions,
    /// How far a recording's export is, in percent, while one runs.
    pub exporting: Signal<Option<u32>>,
    pub toasts: Toasts,
}

impl Store {
    pub fn new(core: CoreRef, toasts: Toasts) -> Self {
        let cfg = core.cfg();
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
            sessions: Sessions::new(),
            exporting: signal(None),
            toasts,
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
        // Copy out first: setting a signal can run code that reads the engine.
        let (cfg, link, id, otp, account, online, asking, connected, shut) = {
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
                s.incoming.iter().any(|i| i.kind == SessionKind::Control && !i.perms.lock().unwrap().remote_config),
            )
        };
        self.cfg.set(Settings(Arc::new(cfg)));
        self.link.set(link);
        self.id.set(id.into());
        self.otp.set(otp.into());
        self.account.set(account.map(Into::into));
        self.online.set(online);
        self.asking.set(asking);
        self.connected.set(connected);
        self.shut.set(shut);
        self.changes.update(|n| *n += 1);
    }

    /// Changes a setting and saves it.
    pub fn change(&self, f: impl FnOnce(&mut Config)) {
        self.core().update_cfg(f);
        self.refresh();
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
            }
        });
    }
}

/// The app's store, provided by the root.
pub fn store() -> Store {
    use_context::<Store>().expect("the root provides the store")
}

//! What Home's list of computers shows beyond this computer's own memory:
//! who answered on the local network, the address book, the tags that narrow
//! it and the order. It is kept while the app runs, not only while Home does.

use std::time::Duration;

use nsh_core::prelude::*;
use orbitdesk_proto::book::{Book, BookEntry, BookOp};
use orbitdesk_proto::msg::SessionKind;

use super::job::Jobs;
use super::peers::{Sort, Tab, from_found};
use super::store::Store;
use crate::books::Which;
use crate::config::Peer;
use crate::ui::{Entry, Icon};

/// A question Home's list asks, one at a time.
#[derive(Clone, PartialEq)]
pub enum Ask {
    /// A computer's name.
    Rename(String),
    /// Forget it altogether.
    Remove(String),
    /// Take it out of the address book.
    Unbook(String),
    /// Add to the address book; the ID when it is already known.
    Add(Option<String>),
    /// Which tags it has in the address book.
    EditTags(String),
    NewTag,
    RenameTag(String),
    RemoveTag(String),
    TagColor(String),
}

#[derive(Clone, Copy)]
pub struct Browse {
    pub tab: Signal<Tab>,
    pub sort: Signal<Sort>,
    /// The address book chosen; until one is, the account's own, else this
    /// computer's.
    pub book: Signal<Option<Which>>,
    /// Tags picked to narrow the address book, and whether computers without
    /// any show.
    pub picked: Signal<Vec<String>>,
    pub untagged: Signal<bool>,
    /// Who answered on the local network, and whether it is being asked now.
    pub found: Signal<Vec<(String, Peer)>>,
    pub scanning: Signal<bool>,
    pub ask: Signal<Option<Ask>>,
    /// What was typed into Home, and the computer picked there: kept while
    /// another screen is shown.
    pub target: Signal<String>,
    pub query: Signal<String>,
    pub chosen: Signal<Option<String>>,
    /// For what must finish though Home is gone.
    jobs: Jobs,
}

impl Browse {
    pub fn new() -> Self {
        Browse {
            tab: signal(Tab::Recent),
            sort: signal(Sort::default()),
            book: signal(None),
            picked: signal(Vec::new()),
            untagged: signal(false),
            found: signal(Vec::new()),
            scanning: signal(false),
            ask: signal(None),
            target: signal(String::new()),
            query: signal(String::new()),
            chosen: signal(None),
            jobs: Jobs::new(),
        }
    }

    /// Forgets the tags picked; they belong to one book.
    pub fn unpick(&self) {
        self.picked.set(Vec::new());
        self.untagged.set(false);
    }

    pub fn toggle_tag(&self, tag: &str) {
        self.picked.update(|picked| match picked.iter().position(|t| t == tag) {
            Some(i) => {
                picked.remove(i);
            }
            None => picked.push(tag.to_string()),
        });
    }
}

/// Asks the local network who is there.
pub fn scan(store: Store) {
    let browse = store.browse;
    if browse.scanning.get_untracked() {
        return;
    }
    browse.scanning.set(true);
    let core = store.core();
    let asking = core.clone();
    browse.jobs.run(
        &core,
        async move { crate::lan::discover(&asking, Duration::from_millis(1500)).await },
        move |found| {
            let found = found.unwrap_or_default();
            // Remember the hardware addresses of computers known by ID, for
            // Wake up later.
            store.change(|c| {
                for f in &found {
                    if let Some(p) = f.id.as_ref().and_then(|id| c.peers.get_mut(id)) {
                        if !f.macs.is_empty() {
                            p.macs = f.macs.clone();
                        }
                        p.lan_ip = f.ip.to_string();
                    }
                }
            });
            browse.found.set(from_found(&store.cfg.get_untracked(), found));
            browse.scanning.set(false);
        },
    );
}

/// Sends Wake-on-LAN packets to a computer seen before.
fn wake(store: Store, name: String, macs: Vec<String>, ip: String) {
    let core = store.core();
    store.browse.jobs.run(
        &core,
        async move { crate::lan::wake(&macs, ip.parse().ok()).await },
        move |sent| {
            let ok = matches!(sent, Some(Ok(n)) if n > 0);
            store.toasts.say(if ok { t!("home.wakeSent", name = name) } else { t!("home.wakeFailed", name = name) });
        },
    );
}

/// The password the address book has for `id`; used when connecting from it.
pub fn book_password(store: Store, id: &str) -> String {
    if store.browse.tab.get_untracked() != Tab::AddressBook {
        return String::new();
    }
    let (_, book, _) = untracked(|| store.shown_book());
    book.password_for(id).unwrap_or_default().to_string()
}

/// What this computer knows of `id`, from the list it is shown in.
pub fn known(store: Store, id: &str) -> Peer {
    let cfg = store.cfg.get_untracked();
    cfg.peers
        .get(id)
        .cloned()
        .or_else(|| store.browse.found.with_untracked(|f| f.iter().find(|(i, _)| i == id).map(|(_, p)| p.clone())))
        .unwrap_or_default()
}

/// What decides a computer's menu.
#[derive(Clone, Default)]
pub struct Facts {
    /// It is shown in the address book.
    pub in_book_tab: bool,
    /// The shown book may be changed here.
    pub writable: bool,
    /// The shown book has it.
    pub in_book: bool,
    pub favorite: bool,
    pub os: String,
    pub can_wake: bool,
    pub saved_password: bool,
    pub no_tunnels: bool,
    pub no_terminal: bool,
    pub no_camera: bool,
}

/// A line of a computer's menu.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Offer {
    Open(SessionKind),
    Rdp,
    Line,
    Wake,
    Rename,
    Favorite,
    Unfavorite,
    EditTags,
    AddToBook,
    ForgetPassword,
    Remove,
    Unbook,
}

/// The menu of a computer, top to bottom.
pub fn offers(f: &Facts) -> Vec<Offer> {
    let mut menu = vec![Offer::Open(SessionKind::Control), Offer::Open(SessionKind::FileTransfer), Offer::Open(SessionKind::View)];
    if !f.no_tunnels {
        menu.push(Offer::Open(SessionKind::Tunnel));
    }
    if !f.no_terminal {
        menu.push(Offer::Open(SessionKind::Terminal));
    }
    // Remote Desktop only to a Windows computer, or one not seen yet; it goes
    // over a tunnel.
    if !f.no_tunnels && (f.os.is_empty() || f.os == "windows") {
        menu.push(Offer::Rdp);
    }
    if !f.no_camera {
        menu.push(Offer::Open(SessionKind::Camera));
    }
    menu.push(Offer::Line);
    if f.can_wake {
        menu.push(Offer::Wake);
    }
    // In a book that can't be changed, its name can't be either.
    if !f.in_book_tab || f.writable {
        menu.push(Offer::Rename);
    }
    menu.push(if f.favorite { Offer::Unfavorite } else { Offer::Favorite });
    if f.in_book_tab && f.writable {
        menu.push(Offer::EditTags);
    }
    if !f.in_book_tab && f.writable && !f.in_book {
        menu.push(Offer::AddToBook);
    }
    if f.saved_password {
        menu.push(Offer::ForgetPassword);
    }
    // From the address book it only leaves the book.
    if !f.in_book_tab {
        menu.extend([Offer::Line, Offer::Remove]);
    } else if f.writable {
        menu.extend([Offer::Line, Offer::Unbook]);
    }
    menu
}

fn facts(store: Store, id: &str) -> Facts {
    let cfg = store.cfg.get_untracked();
    let peer = known(store, id);
    let (_, book, writable) = untracked(|| store.shown_book());
    Facts {
        in_book_tab: store.browse.tab.get_untracked() == Tab::AddressBook,
        writable,
        in_book: book.entry(id).is_some(),
        favorite: peer.favorite,
        os: peer.os.clone(),
        can_wake: !peer.macs.is_empty(),
        saved_password: peer.saved_pw.is_some(),
        no_tunnels: cfg.flag("hide-toolbar-tcp-tunneling"),
        no_terminal: cfg.flag("hide-toolbar-terminal"),
        no_camera: cfg.flag("hide-toolbar-view-camera"),
    }
}

/// The entries of `id`'s menu.
pub fn peer_menu(store: Store, id: String) -> Vec<Entry> {
    let facts = facts(store, &id);
    let peer = known(store, &id);
    let (which, _, _) = untracked(|| store.shown_book());
    let name = if peer.alias.is_empty() { orbitdesk_proto::id::pretty(&id) } else { peer.alias.clone() };
    offers(&facts)
        .into_iter()
        .map(|offer| {
            let id = id.clone();
            let ask = move |what: Ask| store.browse.ask.set(Some(what));
            match offer {
                Offer::Line => Entry::Separator,
                Offer::Open(kind) => {
                    let (which, key) = kind_entry(kind);
                    Entry::new(which, t!(key), move || super::session::open(store, id.clone(), book_password(store, &id), kind))
                }
                Offer::Rdp => Entry::new(Icon::Window, t!("peer.rdp"), move || {
                    super::session::open_remote_desktop(store, id.clone(), book_password(store, &id))
                }),
                Offer::Wake => {
                    let (name, macs, ip) = (name.clone(), peer.macs.clone(), peer.lan_ip.clone());
                    Entry::new(Icon::Wake, t!("peer.wake"), move || wake(store, name.clone(), macs.clone(), ip.clone()))
                }
                Offer::Rename => Entry::new(Icon::Pencil, t!("peer.rename"), move || ask(Ask::Rename(id.clone()))),
                Offer::Favorite | Offer::Unfavorite => {
                    let words = if offer == Offer::Favorite { t!("peer.favorite") } else { t!("peer.unfavorite") };
                    Entry::new(Icon::Star, words, move || {
                        store.change(|c| {
                            let p = c.peers.entry(id.clone()).or_default();
                            p.favorite = !p.favorite;
                        })
                    })
                }
                Offer::EditTags => Entry::new(Icon::Tag, t!("peer.editTags"), move || ask(Ask::EditTags(id.clone()))),
                Offer::AddToBook => {
                    let words = if which == Which::Local {
                        t!("peer.addToBook").to_string()
                    } else {
                        t!("books.addTo", book = store.book_name(which)).to_string()
                    };
                    Entry::new(Icon::Plus, words, move || ask(Ask::Add(Some(id.clone()))))
                }
                Offer::ForgetPassword => Entry::new(Icon::Lock, t!("peer.forgetPassword"), move || {
                    store.change(|c| {
                        if let Some(p) = c.peers.get_mut(&id) {
                            p.saved_pw = None;
                        }
                    });
                    store.toasts.say(t!("peer.passwordForgotten"));
                }),
                Offer::Remove => {
                    Entry::new(Icon::Trash, t!("peer.remove"), move || ask(Ask::Remove(id.clone()))).destructive()
                }
                Offer::Unbook => {
                    Entry::new(Icon::Trash, t!("peer.removeFromBook"), move || ask(Ask::Unbook(id.clone()))).destructive()
                }
            }
        })
        .collect()
}

fn kind_entry(kind: SessionKind) -> (Icon, &'static str) {
    match kind {
        SessionKind::Control => (Icon::Screens, "peer.connect"),
        SessionKind::FileTransfer => (Icon::Files, "peer.transferFile"),
        SessionKind::View => (Icon::Eye, "peer.viewOnly"),
        SessionKind::Tunnel => (Icon::Tunnel, "peer.tunneling"),
        SessionKind::Terminal => (Icon::Term, "peer.terminal"),
        SessionKind::Camera => (Icon::Cam, "peer.camera"),
    }
}

/// Saves a computer's name: in a server book when it is shown from one (they
/// keep their own), else on this computer.
pub fn rename(store: Store, id: &str, name: String) {
    let (which, book, _) = untracked(|| store.shown_book());
    match book.entry(id).cloned() {
        Some(mut e) if which != Which::Local && store.browse.tab.get_untracked() == Tab::AddressBook => {
            e.alias = name;
            store.edit_book(vec![BookOp::Upsert(e)]);
        }
        _ => store.change(|c| c.peers.entry(id.to_string()).or_default().alias = name),
    }
}

/// The name the rename box starts from.
pub fn alias_of(store: Store, id: &str) -> String {
    let (which, book, _) = untracked(|| store.shown_book());
    match book.entry(id) {
        Some(e) if which != Which::Local && store.browse.tab.get_untracked() == Tab::AddressBook => e.alias.clone(),
        _ => known(store, id).alias,
    }
}

/// Removes a computer from everything this computer keeps.
pub fn forget(store: Store, id: &str) {
    store.change(|c| {
        c.recent.retain(|i| i != id);
        c.book.retain(|i| i != id);
        c.peers.remove(id);
    });
}

/// An ID or an address typed for the address book, as it is kept.
pub fn book_id(typed: &str) -> Option<String> {
    let typed = typed.trim();
    match orbitdesk_proto::id::normalize(typed) {
        Some(id) => Some(id),
        None => crate::controller::parse_direct(typed).map(|_| typed.to_string()),
    }
}

/// `book`'s entry for `id` with what was typed for it: an empty name or
/// password keeps the one saved before.
pub fn book_entry(book: &Book, which: Which, id: &str, alias: &str, password: &str, tags: &[String]) -> BookEntry {
    let mut e = book.entry(id).cloned().unwrap_or_else(|| BookEntry { id: id.to_string(), ..Default::default() });
    if !alias.is_empty() {
        e.alias = alias.to_string();
    }
    // Passwords are kept by server books only.
    if !password.is_empty() && which != Which::Local {
        e.password = password.to_string();
    }
    for t in tags {
        if !e.tags.contains(t) {
            e.tags.push(t.clone());
        }
    }
    e
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_follows_where_the_computer_is_shown() {
        let base = Facts { writable: true, ..Default::default() };
        let menu = offers(&base);
        assert!(menu.contains(&Offer::AddToBook) && menu.contains(&Offer::Rdp) && menu.ends_with(&[Offer::Remove]));
        assert!(!menu.contains(&Offer::EditTags) && !menu.contains(&Offer::Wake));

        let in_book = offers(&Facts { in_book_tab: true, in_book: true, ..base.clone() });
        assert!(in_book.contains(&Offer::EditTags) && in_book.ends_with(&[Offer::Unbook]));
        assert!(!in_book.contains(&Offer::Remove) && !in_book.contains(&Offer::AddToBook));

        // A book shared read-only can't be changed here.
        let shared = offers(&Facts { in_book_tab: true, in_book: true, writable: false, ..base.clone() });
        for gone in [Offer::Rename, Offer::EditTags, Offer::Unbook, Offer::Remove] {
            assert!(!shared.contains(&gone), "{gone:?}");
        }
        assert!(shared.contains(&Offer::Favorite));
    }

    #[test]
    fn the_menu_offers_what_the_computer_and_the_organization_allow() {
        let menu = offers(&Facts { os: "linux".into(), can_wake: true, saved_password: true, favorite: true, ..Default::default() });
        assert!(!menu.contains(&Offer::Rdp));
        assert!(menu.contains(&Offer::Wake) && menu.contains(&Offer::ForgetPassword) && menu.contains(&Offer::Unfavorite));

        let locked = offers(&Facts { no_tunnels: true, no_terminal: true, no_camera: true, ..Default::default() });
        for gone in [SessionKind::Tunnel, SessionKind::Terminal, SessionKind::Camera] {
            assert!(!locked.contains(&Offer::Open(gone)), "{gone:?}");
        }
        assert!(!locked.contains(&Offer::Rdp), "Remote Desktop goes over a tunnel");
    }

    #[test]
    fn an_empty_name_or_password_keeps_the_saved_one() {
        let book = Book {
            entries: vec![BookEntry { id: "111".into(), alias: "Old".into(), password: "kept".into(), tags: vec!["a".into()], ..Default::default() }],
            ..Default::default()
        };
        let same = book_entry(&book, Which::Server(1), "111", "", "", &["b".to_string()]);
        assert_eq!((same.alias.as_str(), same.password.as_str()), ("Old", "kept"));
        assert_eq!(same.tags, ["a", "b"]);
        // This computer's book keeps no passwords.
        assert_eq!(book_entry(&book, Which::Local, "222", "New", "typed", &[]).password, "");
    }
}

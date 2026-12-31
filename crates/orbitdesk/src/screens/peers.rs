//! Which computers Home shows, in which order.

use orbitdesk_proto::book::Book;

use crate::config::{Config, Peer};
use crate::lan::Found;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Recent,
    Favorites,
    Discovered,
    AddressBook,
}

impl Tab {
    pub const ALL: [Tab; 4] = [Tab::Recent, Tab::Favorites, Tab::Discovered, Tab::AddressBook];

    /// Whether the organization hid it.
    pub fn hidden(self, cfg: &Config) -> bool {
        match self {
            Tab::Recent | Tab::Favorites => false,
            Tab::Discovered => cfg.flag("disable-discovery-panel"),
            Tab::AddressBook => cfg.flag("disable-ab"),
        }
    }
}

/// One computer in the list.
#[derive(Clone, PartialEq)]
pub struct Computer {
    pub id: String,
    pub peer: Peer,
    pub online: bool,
}

impl Computer {
    /// Nothing says whether it is online: the server knows computers by ID,
    /// and this one is reached by its address.
    pub fn unknown(&self) -> bool {
        !self.online && crate::controller::parse_direct(&self.id).is_some()
    }

    /// Who it is on the network (user@host), as far as is known.
    pub fn who(&self, hide_user: bool) -> String {
        let p = &self.peer;
        match (p.username.is_empty() || hide_user, p.hostname.is_empty()) {
            (_, true) => String::new(),
            (true, false) => p.hostname.clone(),
            (false, false) => format!("{}@{}", p.username, p.hostname),
        }
    }

    /// The name it goes by: the alias, else the host name, else the ID.
    pub fn name(&self) -> String {
        [&self.peer.alias, &self.peer.hostname]
            .into_iter()
            .find(|s| !s.is_empty())
            .cloned()
            .unwrap_or_else(|| orbitdesk_proto::id::pretty(&self.id))
    }
}

/// The computers of an address book: what this computer knows of each (name,
/// OS), under the book's name and tags.
pub fn from_book(cfg: &Config, book: &Book) -> Vec<(String, Peer)> {
    book.entries
        .iter()
        .map(|e| {
            let mut p = cfg.peers.get(&e.id).cloned().unwrap_or_default();
            if !e.alias.is_empty() {
                p.alias = e.alias.clone();
            }
            p.tags = e.tags.clone();
            (e.id.clone(), p)
        })
        .collect()
}

/// The computers that answered on the local network, with what is kept of
/// those known here.
pub fn from_found(cfg: &Config, found: Vec<Found>) -> Vec<(String, Peer)> {
    found
        .into_iter()
        .filter_map(|f| {
            let target = f.target()?;
            let saved = f.id.as_ref().and_then(|id| cfg.peers.get(id)).cloned().unwrap_or_default();
            let alias = if saved.alias.is_empty() { f.hostname.clone() } else { saved.alias.clone() };
            let peer = Peer {
                alias,
                hostname: f.hostname,
                username: f.login,
                os: f.os,
                macs: f.macs,
                lan_ip: f.ip.to_string(),
                ..saved
            };
            Some((target, peer))
        })
        .collect()
}

/// The order of the list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sort {
    /// As the tab has them: the last used first.
    #[default]
    Recent,
    Id,
    Host,
    User,
}

impl Sort {
    pub const ALL: [Sort; 4] = [Sort::Recent, Sort::Id, Sort::Host, Sort::User];

    /// Its name among the choices.
    pub fn key(self) -> &'static str {
        match self {
            Sort::Recent => "home.list.lastUsed",
            Sort::Id => "home.list.remoteId",
            Sort::Host => "home.list.remoteHost",
            Sort::User => "home.list.username",
        }
    }

    pub fn apply(self, list: &mut [(String, Peer)]) {
        match self {
            Sort::Recent => {}
            Sort::Id => list.sort_by(|a, b| a.0.cmp(&b.0)),
            Sort::Host => list.sort_by_key(|(_, p)| p.hostname.to_lowercase()),
            Sort::User => list.sort_by_key(|(_, p)| p.username.to_lowercase()),
        }
    }
}

/// Whether a computer with `tags` shows under the tags `picked` (and, with
/// `untagged`, those with none). `all` asks for every picked one.
pub fn tag_match(tags: &[String], picked: &[String], untagged: bool, all: bool) -> bool {
    if picked.is_empty() && !untagged {
        return true;
    }
    if all {
        (!untagged || tags.is_empty()) && picked.iter().all(|t| tags.contains(t))
    } else {
        (untagged && tags.is_empty()) || tags.iter().any(|t| picked.contains(t))
    }
}

/// `entries` (ID and what is known) that match `query` (ID, name or user).
pub fn matching(entries: Vec<(String, Peer)>, query: &str) -> Vec<(String, Peer)> {
    let q = query.trim().to_lowercase().replace(' ', "");
    if q.is_empty() {
        return entries;
    }
    entries
        .into_iter()
        .filter(|(id, p)| {
            id.contains(&q)
                || [&p.alias, &p.hostname, &p.username].iter().any(|s| s.to_lowercase().replace(' ', "").contains(&q))
        })
        .collect()
}

/// The computers of the recent and favorite tabs.
pub fn known(cfg: &Config, tab: Tab) -> Vec<(String, Peer)> {
    match tab {
        Tab::Recent => cfg.recent.iter().map(|id| (id.clone(), cfg.peers.get(id).cloned().unwrap_or_default())).collect(),
        Tab::Favorites => cfg.peers.iter().filter(|(_, p)| p.favorite).map(|(i, p)| (i.clone(), p.clone())).collect(),
        Tab::Discovered | Tab::AddressBook => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn peer(alias: &str, host: &str, user: &str) -> Peer {
        Peer { alias: alias.into(), hostname: host.into(), username: user.into(), ..Default::default() }
    }

    #[test]
    fn a_query_matches_id_name_or_user() {
        let all = vec![
            ("111222333".to_string(), peer("Front desk", "PC-1", "ana")),
            ("444555666".to_string(), peer("", "build-server", "root")),
        ];
        let ids = |q: &str| matching(all.clone(), q).into_iter().map(|(i, _)| i).collect::<Vec<_>>();
        assert_eq!(ids(""), ["111222333", "444555666"]);
        assert_eq!(ids("444 555"), ["444555666"]);
        assert_eq!(ids("frontdesk"), ["111222333"]);
        assert_eq!(ids("BUILD"), ["444555666"]);
        assert_eq!(ids("ana"), ["111222333"]);
        assert!(ids("zzz").is_empty());
    }

    #[test]
    fn tags_filter_by_any_or_by_all() {
        let tags = vec!["a".to_string(), "b".to_string()];
        let pick = |p: &[&str]| p.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(tag_match(&tags, &[], false, false));
        assert!(tag_match(&tags, &pick(&["a", "c"]), false, false));
        assert!(!tag_match(&tags, &pick(&["a", "c"]), false, true));
        assert!(tag_match(&tags, &pick(&["a", "b"]), false, true));
        assert!(!tag_match(&tags, &[], true, false));
        assert!(tag_match(&[], &pick(&["a"]), true, false));
        assert!(!tag_match(&[], &pick(&["a"]), true, true));
    }

    #[test]
    fn a_list_sorts_by_what_is_chosen() {
        let mut all = vec![
            ("222".to_string(), peer("", "Alpha", "zoe")),
            ("111".to_string(), peer("", "beta", "Ana")),
        ];
        let first = |list: &[(String, Peer)]| list[0].0.clone();
        Sort::Recent.apply(&mut all);
        assert_eq!(first(&all), "222");
        Sort::Id.apply(&mut all);
        assert_eq!(first(&all), "111");
        Sort::Host.apply(&mut all);
        assert_eq!(first(&all), "222");
        Sort::User.apply(&mut all);
        assert_eq!(first(&all), "111");
    }

    #[test]
    fn a_book_entry_keeps_the_books_name_and_tags() {
        let mut cfg: Config = serde_json::from_value(serde_json::json!({
            "server": "ws://x", "uuid": "u", "secret": "s",
            "keypair": orbitdesk_proto::crypto::KeyPair::generate(), "salt": [1, 2]
        }))
        .unwrap();
        cfg.peers.insert("111".into(), peer("Mine", "HOST", "root"));
        let book = Book {
            entries: vec![orbitdesk_proto::book::BookEntry { id: "111".into(), alias: "Theirs".into(), tags: vec!["x".into()], ..Default::default() }],
            ..Default::default()
        };
        let list = from_book(&cfg, &book);
        assert_eq!((list[0].1.alias.as_str(), list[0].1.hostname.as_str()), ("Theirs", "HOST"));
        assert_eq!(list[0].1.tags, ["x"]);
    }

    #[test]
    fn who_answered_is_reached_directly_or_by_id_and_keeps_what_was_known() {
        let mut cfg: Config = serde_json::from_value(serde_json::json!({
            "server": "ws://x", "uuid": "u", "secret": "s",
            "keypair": orbitdesk_proto::crypto::KeyPair::generate(), "salt": [1, 2]
        }))
        .unwrap();
        let mut saved = peer("My NAS", "old", "root");
        saved.favorite = true;
        cfg.peers.insert("123456789".into(), saved);
        let found = |id: Option<&str>, port: Option<u16>| Found {
            ip: "192.168.1.9".parse().unwrap(),
            id: id.map(str::to_string),
            hostname: "nas".into(),
            os: "linux".into(),
            login: "admin".into(),
            macs: vec!["aa:bb:cc:dd:ee:ff".into()],
            direct_port: port,
        };
        let list = from_found(&cfg, vec![found(Some("123456789"), None), found(None, Some(4000)), found(None, None)]);
        assert_eq!(list.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["123456789", "192.168.1.9:4000"]);
        let known = &list[0].1;
        assert_eq!((known.alias.as_str(), known.hostname.as_str(), known.favorite), ("My NAS", "nas", true));
        assert_eq!((list[1].1.alias.as_str(), list[1].1.lan_ip.as_str()), ("nas", "192.168.1.9"));
    }

    #[test]
    fn the_name_falls_back_to_the_host_then_the_id() {
        let c = |p| Computer { id: "111222333".into(), peer: p, online: false };
        assert_eq!(c(peer("A", "B", "")).name(), "A");
        assert_eq!(c(peer("", "B", "")).name(), "B");
        assert_eq!(c(peer("", "", "")).name(), orbitdesk_proto::id::pretty("111222333"));
    }
}

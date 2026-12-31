//! Which computers Home shows, in which order.

use crate::config::{Config, Peer};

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
            Tab::Recent => cfg.flag("hide-recent-tab"),
            Tab::Favorites => cfg.flag("hide-favorite-tab"),
            Tab::Discovered => cfg.flag("hide-discovery-tab"),
            Tab::AddressBook => cfg.flag("hide-address-book-tab"),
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
    /// The name it goes by: the alias, else the host name, else the ID.
    pub fn name(&self) -> String {
        [&self.peer.alias, &self.peer.hostname]
            .into_iter()
            .find(|s| !s.is_empty())
            .cloned()
            .unwrap_or_else(|| orbitdesk_proto::id::pretty(&self.id))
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
    fn the_name_falls_back_to_the_host_then_the_id() {
        let c = |p| Computer { id: "111222333".into(), peer: p, online: false };
        assert_eq!(c(peer("A", "B", "")).name(), "A");
        assert_eq!(c(peer("", "B", "")).name(), "B");
        assert_eq!(c(peer("", "", "")).name(), orbitdesk_proto::id::pretty("111222333"));
    }
}

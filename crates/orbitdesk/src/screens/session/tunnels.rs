//! Port forwarding: local ports that lead to a host and port as seen from the
//! other computer.

use std::process::Command;

use nsh_base::theme;
use nsh_core::prelude::*;

use super::Session;
use crate::tunnel::Forward;
use crate::ui::{self, Icon, Look, radius};

/// The other computer's Remote Desktop port.
const RDP_PORT: u16 = 3389;

const PORT_WIDTH: f32 = 130.0;
const ACTION_WIDTH: f32 = 48.0;
/// The words in the headings and rows start where those in the boxes do.
const INSET: f32 = 14.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub fwd: Forward,
    /// The local port actually listened on.
    pub bound: u16,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tunnels {
    pub rows: Vec<Row>,
    /// Connections open through them now.
    pub connections: usize,
    pub error: Option<String>,
    /// Opened for Remote Desktop: once connected a free port is forwarded to
    /// theirs, and the client here is started on it.
    pub remote_desktop: bool,
}

impl Tunnels {
    /// The forward Remote Desktop needs, until it is there.
    pub fn wanted(&self) -> Option<Forward> {
        (self.remote_desktop && self.rows.is_empty())
            .then(|| Forward { local_port: 0, host: "localhost".into(), port: RDP_PORT })
    }

    /// An add was answered. The local port to start Remote Desktop on, when
    /// that is what it was for.
    pub fn answered(&mut self, fwd: Forward, bound: Option<u16>, error: String) -> Option<u16> {
        let Some(bound) = bound else {
            self.error = Some(error);
            return None;
        };
        self.error = None;
        let desktop = self.remote_desktop && fwd.host == "localhost" && fwd.port == RDP_PORT;
        self.rows.push(Row { fwd, bound });
        if desktop {
            self.remote_desktop = false;
        }
        desktop.then_some(bound)
    }

    pub fn remove(&mut self, bound: u16) {
        self.rows.retain(|r| r.bound != bound);
        // What it said was about the table as it was.
        self.error = None;
    }

    /// The session ended: nothing listens any more.
    pub fn closed(&mut self) {
        self.rows.clear();
        self.connections = 0;
        self.error = None;
    }
}

/// What the three boxes ask for, or the key of the words saying what is wrong.
pub fn forward(local: &str, host: &str, port: &str) -> Result<Forward, &'static str> {
    let (local, host, port) = (local.trim(), host.trim(), port.trim());
    if port.is_empty() {
        return Err("tunnels.enterRemotePort");
    }
    let local = if local.is_empty() { Ok(0) } else { local.parse::<u16>() };
    match (port.parse::<u16>(), local) {
        (Ok(0), Ok(_)) => Err("tunnels.enterRemotePort"),
        (Ok(port), Ok(local)) => Ok(Forward {
            local_port: if local == 0 { port } else { local },
            host: if host.is_empty() { "localhost".into() } else { host.into() },
            port,
        }),
        _ => Err("tunnels.portRange"),
    }
}

/// The address as a Mac's Remote Desktop app is handed it: `open` takes it for
/// no address at all with a colon written as it is after the scheme.
fn mac_link(address: &str) -> String {
    format!("rdp://full%20address=s%3A{}", address.replace(':', "%3A"))
}

/// Starts this computer's Remote Desktop client on `address`: mstsc on
/// Windows, elsewhere the usual apps. Whether one started. Blocking on a Mac,
/// whose `open` always starts: whether an app took the address is in how it ends.
pub fn start_client(address: &str) -> bool {
    let tries: Vec<(&str, Vec<String>)> = if cfg!(windows) {
        vec![("mstsc.exe", vec![format!("/v:{address}")])]
    } else if cfg!(target_os = "macos") {
        vec![("open", vec![mac_link(address)])]
    } else {
        vec![
            ("xfreerdp3", vec![format!("/v:{address}")]),
            ("xfreerdp", vec![format!("/v:{address}")]),
            ("remmina", vec!["-c".into(), format!("rdp://{address}")]),
        ]
    };
    tries.into_iter().any(|(program, args)| {
        let mut client = Command::new(crate::actions::system_program(program));
        client.args(args);
        if cfg!(target_os = "macos") { client.status().is_ok_and(|ended| ended.success()) } else { client.spawn().is_ok() }
    })
}

// --- the view ----------------------------------------------------------------

/// The forwards as a table with the row that adds one, and what to do with
/// them below.
pub fn tunnels_view(session: Session) -> View {
    view()
        .flex_1()
        .min_h(px(0.0))
        .gap(px(10.0))
        .px(px(12.0))
        .pb(px(12.0))
        .child(
            ui::panel()
                .flex_1()
                .min_h(px(0.0))
                .gap_2()
                .child(columns())
                .child(add_row(session))
                .child(ui::separator())
                .child(forwards(session)),
        )
        .child(status(session))
}

fn columns() -> View {
    let cell = |words: &'static str| ui::note(move || t!(words));
    view()
        .flex_row()
        .gap_2()
        .child(cell("tunnels.localPortColumn").w(px(PORT_WIDTH)).pl(px(INSET)))
        .child(cell("tunnels.remoteHost").flex_1().min_w(px(0.0)).pl(px(INSET)))
        .child(cell("tunnels.remotePortColumn").w(px(PORT_WIDTH)).pl(px(INSET)))
        .child(view().w(px(ACTION_WIDTH)).flex_none())
}

fn add_row(session: Session) -> View {
    let tunnels = session.tunnels;
    let local = signal(String::new());
    let host = signal("localhost".to_string());
    let port = signal(String::new());
    let connected = computed(move || session.state.with(|s| s.connected && s.closed.is_none()));
    let add = move || {
        if !connected.get_untracked() {
            return;
        }
        match forward(&local.get_untracked(), &host.get_untracked(), &port.get_untracked()) {
            Ok(fwd) => {
                session.forward(fwd);
                local.set(String::new());
                port.set(String::new());
            }
            Err(key) => tunnels.update(|t| t.error = Some(t!(key).to_string())),
        }
    };
    let field = move |value: Signal<String>, words: &'static str, id: &'static str| {
        ui::text_box(value)
            .label(move || t!(words))
            .placeholder(move || t!(words))
            .min_w(px(0.0))
            .test_id(id)
            .on_submit(move |_: &str| add())
    };
    let button = ui::icon_button(Look::Primary, Icon::Plus, || t!("tunnels.add"), add)
        .w(px(ACTION_WIDTH))
        .disabled(move || !connected.get())
        .test_id("tunnel-add");
    view()
        .flex_row()
        .flex_none()
        .items_center()
        .gap_2()
        .child(field(local, "tunnels.localPort", "tunnel-local").w(px(PORT_WIDTH)))
        .child(field(host, "tunnels.remoteHost", "tunnel-host").flex_1())
        .child(field(port, "tunnels.remotePort", "tunnel-port").w(px(PORT_WIDTH)))
        .child(ui::tip(button, || t!("tunnels.add").into()))
}

fn forwards(session: Session) -> View {
    let tunnels = session.tunnels;
    let none = computed(move || tunnels.with(|t| t.rows.is_empty()));
    view()
        .flex_1()
        .min_h(px(0.0))
        .child(when(
            move || none.get(),
            || {
                view()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .child(ui::icon::sized(Icon::Tunnel, 36.0, 1.6).text_color(move || theme().muted_foreground))
                    .child(ui::note(|| t!("tunnels.empty")))
            },
        ))
        .child(when(
            move || !none.get(),
            move || {
                scroll().flex_1().min_h(px(0.0)).child(each(
                    move || tunnels.with(|t| t.rows.clone()),
                    |r: &Row| r.bound,
                    move |item: ReadSignal<Row>, _| forward_row(session, item.get_untracked()),
                ))
            },
        ))
}

fn forward_row(session: Session, row: Row) -> View {
    let bound = row.bound;
    let remove = ui::icon_button(Look::Quiet, Icon::Trash, || t!("peer.remove"), move || session.stop_forward(bound))
        .w(px(ACTION_WIDTH))
        .test_id(&format!("forward-remove-{bound}"));
    view()
        .flex_row()
        .flex_none()
        .items_center()
        .gap_2()
        .h(px(48.0))
        .rounded(px(radius::INNER))
        .hover(|s| s.bg(move || theme().accent))
        .test_id(&format!("forward-{bound}"))
        .child(
            view()
                .flex_row()
                .flex_none()
                .items_center()
                .gap_2()
                .w(px(PORT_WIDTH))
                .pl(px(INSET))
                .child(ui::dot(|| true))
                .child(text(bound.to_string()).tabular_nums()),
        )
        .child(text(row.fwd.host.clone()).flex_1().min_w(px(0.0)).pl(px(INSET)).truncate())
        .child(text(row.fwd.port.to_string()).flex_none().w(px(PORT_WIDTH)).pl(px(INSET)).tabular_nums())
        .child(ui::tip(remove, || t!("peer.remove").into()))
}

/// What went wrong or how to use it, and how many connections are open.
fn status(session: Session) -> View {
    let tunnels = session.tunnels;
    let failed = computed(move || tunnels.with(|t| t.error.is_some()));
    let hint = move || {
        tunnels.with(|t| match (&t.error, t.rows.first()) {
            (Some(error), _) => error.clone(),
            (None, Some(r)) => {
                t!("tunnels.forwardHint", host = r.fwd.host, port = r.fwd.port, local = r.bound).to_string()
            }
            (None, None) => t!("tunnels.hint").to_string(),
        })
    };
    let open = move || match tunnels.with(|t| t.connections) {
        0 => t!("tunnels.noConnections").to_string(),
        1 => t!("tunnels.oneConnection").to_string(),
        n => t!("tunnels.connections", count = n).to_string(),
    };
    ui::panel()
        .flex_row()
        .flex_none()
        .items_center()
        .gap_4()
        .px_4()
        .py_3()
        .child(
            text(hint)
                .flex_1()
                .min_w(px(0.0))
                .text_size(px(13.0))
                .text_color(move || if failed.get() { theme().destructive } else { theme().muted_foreground })
                .test_id("tunnel-hint"),
        )
        .child(ui::note(open).flex_none())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn to(local_port: u16, host: &str, port: u16) -> Forward {
        Forward { local_port, host: host.into(), port }
    }

    #[test]
    fn a_mac_is_handed_an_address_its_open_takes() {
        assert_eq!(mac_link("127.0.0.1:49999"), "rdp://full%20address=s%3A127.0.0.1%3A49999");
        // No colon is left after the scheme, whatever the address.
        assert!(!mac_link("[::1]:3389")["rdp://".len()..].contains(':'));
    }

    #[test]
    fn the_boxes_become_a_forward() {
        assert_eq!(forward("", "", "80"), Ok(to(80, "localhost", 80)));
        assert_eq!(forward(" 8080 ", " nas ", "80"), Ok(to(8080, "nas", 80)));
        assert_eq!(forward("0", "localhost", "22"), Ok(to(22, "localhost", 22)));
        assert_eq!(forward("1", "", ""), Err("tunnels.enterRemotePort"));
        assert_eq!(forward("", "", "0"), Err("tunnels.enterRemotePort"));
        assert_eq!(forward("", "", "65536"), Err("tunnels.portRange"));
        assert_eq!(forward("web", "", "80"), Err("tunnels.portRange"));
    }

    #[test]
    fn remote_desktop_is_forwarded_once_and_started_on_its_port() {
        let mut tunnels = Tunnels::default();
        assert_eq!(tunnels.wanted(), None);
        tunnels.remote_desktop = true;
        let asked = tunnels.wanted().unwrap();
        assert_eq!(asked, to(0, "localhost", 3389));
        // Another forward is not it.
        assert_eq!(tunnels.answered(to(80, "localhost", 80), Some(80), String::new()), None);
        assert_eq!(tunnels.answered(asked.clone(), Some(50000), String::new()), Some(50000));
        assert_eq!(tunnels.answered(asked, Some(50001), String::new()), None);
    }

    #[test]
    fn a_refusal_is_shown_and_the_end_clears_the_table() {
        let mut tunnels = Tunnels::default();
        assert_eq!(tunnels.answered(to(80, "localhost", 80), None, "no".into()), None);
        assert_eq!(tunnels.error.as_deref(), Some("no"));
        tunnels.answered(to(80, "localhost", 80), Some(80), String::new());
        tunnels.answered(to(81, "localhost", 81), Some(81), String::new());
        assert_eq!(tunnels.error, None);
        tunnels.remove(80);
        assert_eq!(tunnels.rows.iter().map(|r| r.bound).collect::<Vec<_>>(), [81]);
        tunnels.connections = 2;
        tunnels.closed();
        assert_eq!((tunnels.rows.len(), tunnels.connections), (0, 0));
    }
}

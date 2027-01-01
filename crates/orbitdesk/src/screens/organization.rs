//! What an organization's flags, and the direction of a custom client, do to
//! the window: from the start, and while it is open.

use std::sync::Mutex;
use std::time::Duration;

use nsh_core::geometry::px;
use nsh_core::prelude::*;
use nsh_engine::Root;
use nsh_testing::Headless;
use orbitdesk_proto::options::Options;
use orbitdesk_proto::rendezvous::ToServer;
use tokio::sync::mpsc::unbounded_channel;

use super::store::Store;
use super::testing::{NOWHERE, core, desktop, go, sharing, sign_in_server, sign_in_server_telling, start};
use crate::config::Config;
use crate::core::CoreRef;
use crate::ui;

const SOON: Duration = Duration::from_secs(5);
const MANAGED: &str = "text:Settings are managed by your organization";

/// `flags` as options: each is set to yes, or `name=value` to the value.
fn options(flags: &[&str]) -> Options {
    flags
        .iter()
        .map(|f| match f.split_once('=') {
            Some((name, value)) => (name.to_string(), value.to_string()),
            None => (f.to_string(), "Y".to_string()),
        })
        .collect()
}

/// The organization's strategy now sets these options, and no others.
fn told(engine: &CoreRef, flags: &[&str]) {
    let mut strategy = engine.cfg().managed;
    strategy.options = Some(options(flags));
    engine.state.lock().unwrap().cfg.apply_strategy(strategy);
    engine.changed();
}

/// A change of the settings the server made while the window is open.
fn now(engine: &CoreRef, set: impl FnOnce(&mut Config)) {
    set(&mut engine.state.lock().unwrap().cfg);
    engine.changed();
}

/// Settings under a strategy that set `flags` before the app started.
fn set(c: &mut Config, flags: &[&str]) {
    c.managed.options = Some(options(flags));
    c.apply_fixed_options();
}

fn under(flags: &[&str]) -> Headless {
    start(core(NOWHERE, |c| set(c, flags)))
}

fn there(app: &Headless, selector: &str) -> bool {
    app.screen().layout(selector).unwrap().is_some_and(|l| !l.hidden)
}

/// Waits until `selector` is on the screen, or is gone from it.
fn until(app: &mut Headless, selector: &str, wanted: bool) {
    app.wait_until(&format!("{selector} there: {wanted}"), SOON, |s| {
        s.layout(selector).unwrap().is_some_and(|l| !l.hidden) == wanted
    })
    .unwrap();
}

fn tab(name: &str) -> String {
    format!("role:tab >> text:{name}")
}

#[test]
fn settings_an_organization_closes() {
    let settings = tab("Settings");
    // From the start, by the flag or by how the app was made.
    for made_without in [false, true] {
        let mut app = start(core(NOWHERE, |c| {
            if made_without {
                c.provision.hide_settings = true;
            } else {
                set(c, &["disable-settings"]);
            }
        }));
        assert!(!there(&app, &settings));
        app.press("label:ID").unwrap();
        app.wait_for("role:menu >> text:Copy ID").ok();
        app.wait_for("role:menu").unwrap();
        assert!(!there(&app, "role:menu >> text:Settings"));
        app.press_key("Escape").unwrap();
        app.wait_for_gone("role:menu", SOON).unwrap();
        // The account is still named on the rail, and goes nowhere.
        app.press(&tab("Sign in")).unwrap();
        app.wait_for(MANAGED).unwrap();
        assert!(there(&app, "remote-id"));
    }

    // While the window is open, with the page in front.
    let engine = core(NOWHERE, |_| {});
    let mut app = start(engine.clone());
    go(&mut app, "Settings");
    app.wait_for("text:Theme").unwrap();
    told(&engine, &["disable-settings"]);
    until(&mut app, "remote-id", true);
    assert!(!there(&app, &settings) && !there(&app, "text:Theme"));
    told(&engine, &[]);
    until(&mut app, &settings, true);
    // The recordings are part of them.
    go(&mut app, "Settings");
    app.press("text:Show recordings").unwrap();
    app.wait_for_gone("text:Show recordings", SOON).unwrap();
    told(&engine, &["disable-settings"]);
    until(&mut app, "remote-id", true);
    told(&engine, &[]);
    // And so is the account's page.
    until(&mut app, &settings, true);
    go(&mut app, "Sign in");
    app.wait_for_gone("remote-id", SOON).unwrap();
    told(&engine, &["disable-settings"]);
    until(&mut app, "remote-id", true);
}

#[test]
fn parts_of_settings_an_organization_hides() {
    // The flag, its section, and what only that section shows.
    let parts = [
        ("hide-general-settings", "General", "text:Theme"),
        ("hide-security-settings", "Security", "text:Permissions"),
        ("hide-network-settings", "Network", "text:Enable direct IP access"),
        ("disable-account", "Account", "text:ID"),
    ];
    for (flag, section, shows) in parts {
        let mut app = under(&[flag]);
        go(&mut app, "Settings");
        assert!(!there(&app, &tab(section)), "{flag}");
        assert!(there(&app, &tab("Display")), "{flag}");
        // The first there is, is shown.
        assert!(there(&app, if section == "General" { "text:Permissions" } else { "text:Theme" }), "{flag}");

        let engine = core(NOWHERE, |_| {});
        let mut app = start(engine.clone());
        go(&mut app, "Settings");
        app.press(&tab(section)).unwrap();
        app.wait_for(shows).unwrap();
        told(&engine, &[flag]);
        until(&mut app, &tab(section), false);
        until(&mut app, if section == "General" { "text:Permissions" } else { "text:Theme" }, true);
        told(&engine, &[]);
        until(&mut app, &tab(section), true);
    }
    // Updates goes with General, and the recordings, reached from there.
    let engine = core(NOWHERE, |_| {});
    let mut app = start(engine.clone());
    go(&mut app, "Settings");
    assert!(there(&app, &tab("Updates")));
    app.press("text:Show recordings").unwrap();
    app.wait_for_gone("text:Show recordings", SOON).unwrap();
    told(&engine, &["hide-general-settings"]);
    until(&mut app, "remote-id", true);
    go(&mut app, "Settings");
    assert!(!there(&app, &tab("Updates")));
}

#[test]
fn signing_in_an_organization_turns_off() {
    let account = tab("Sign in");
    let app = under(&["disable-account"]);
    assert!(!there(&app, &account));

    let engine = core(NOWHERE, |_| {});
    let mut app = start(engine.clone());
    go(&mut app, "Sign in");
    app.wait_for_gone("remote-id", SOON).unwrap();
    told(&engine, &["disable-account"]);
    until(&mut app, "remote-id", true);
    assert!(!there(&app, &account));
    told(&engine, &[]);
    until(&mut app, &account, true);
}

#[test]
fn signing_in_with_a_password_an_organization_hides() {
    let password = "text:Use a password instead";
    let mut app = start(core(&sign_in_server(), |c| set(c, &["hide-account-password-login"])));
    go(&mut app, "Sign in");
    app.wait_for("label:Email address").unwrap();
    assert!(!there(&app, password));



    let engine = core(&sign_in_server(), |_| {});
    let mut app = start(engine.clone());
    go(&mut app, "Sign in");
    app.wait_for(password).unwrap();
    told(&engine, &["hide-account-password-login"]);
    until(&mut app, password, false);
    told(&engine, &[]);
    until(&mut app, password, true);
    // On the password's own page, when it goes.
    app.press(password).unwrap();
    app.wait_for("user").unwrap();
    told(&engine, &["hide-account-password-login"]);
    until(&mut app, "user", false);
    until(&mut app, "label:Email address", true);
}

#[test]
fn tabs_an_organization_hides() {
    let tabs = [("disable-ab", "Address book", "tags-menu"), ("disable-discovery-panel", "Discovered", "rescan")];
    for (flag, name, shows) in tabs {
        let app = under(&[flag]);
        assert!(!there(&app, &tab(name)), "{flag}");
        assert!(there(&app, &tab("Recent sessions")));

        let engine = core(NOWHERE, |_| {});
        let mut app = start(engine.clone());
        app.press(&tab(name)).unwrap();
        app.wait_for(shows).unwrap();
        told(&engine, &[flag]);
        until(&mut app, &tab(name), false);
        // Back on the first tab.
        until(&mut app, shows, false);
        app.press("label:List").unwrap();
        app.wait_for("text:/Office PC/").unwrap();
        told(&engine, &[]);
        until(&mut app, &tab(name), true);
    }
    // What was being asked about the book goes with its tab.
    let engine = core(NOWHERE, |_| {});
    let mut app = start(engine.clone());
    app.press(&tab("Address book")).unwrap();
    app.press("book-add").unwrap();
    app.wait_for("role:dialog").unwrap();
    told(&engine, &["disable-ab"]);
    until(&mut app, "role:dialog", false);
}

#[test]
fn help_cards_an_organization_hides() {
    let card = "text:Incoming sessions are turned off by your organization";
    let engine = core(NOWHERE, |c| c.managed.allow_incoming = Some(false));
    let mut app = start(engine.clone());
    app.wait_for(card).unwrap();
    told(&engine, &["hide-help-cards"]);
    until(&mut app, card, false);
    told(&engine, &[]);
    until(&mut app, card, true);
    let app = start(core(NOWHERE, |c| {
        c.managed.allow_incoming = Some(false);
        set(c, &["hide-help-cards"]);
    }));
    assert!(!there(&app, card));
}

/// Which engine [`Newer`] runs over.
static NEWER: Mutex<Option<CoreRef>> = Mutex::new(None);

/// The window's frame with a newer release found.
#[component]
fn Newer() -> impl IntoElement {
    let core = NEWER.lock().unwrap().clone().expect("the test names the engine");
    let toasts = ui::Toasts::new();
    let store = Store::new(core, toasts);
    provide_context(store);
    provide_context(toasts);
    store.watch();
    store.update.set(Some(crate::update::Release { version: "9.9.9".into(), page: String::new(), file: None }));
    nsh_core::element::desktop::window()
        .id("main")
        .content(move || view().flex_1().child(super::shell::shell(|_| view().into_element())))
}

#[test]
fn the_word_of_a_newer_release_an_organization_hides() {
    // This root has no words loaded: a text reads as its key.
    let (word, home) = ("text:en-US.update.available", tab("en-US.rail.home"));
    for hidden in [true, false] {
        let flags: &[&str] = if hidden { &["hide-help-cards"] } else { &[] };
        let engine = core(NOWHERE, |c| set(c, flags));
        *NEWER.lock().unwrap() = Some(engine.clone());
        let mut app = desktop(Root::of::<Newer>());
        app.wait_for(&home).unwrap();
        app.settle();
        assert_eq!(there(&app, word), !hidden);
        told(&engine, if hidden { &[] } else { &["hide-help-cards"] });
        until(&mut app, word, hidden);
    }
}

#[test]
fn user_names_on_cards_an_organization_hides() {
    let known = |c: &mut Config| {
        let peer = c.peers.get_mut("987654321").unwrap();
        (peer.username, peer.hostname) = ("ana".into(), "desk-pc".into());
    };
    // On the list's row, and on the chosen one's card.
    let named = "text:/ana@desk-pc/ >> nth=0";
    let mut app = start(core(NOWHERE, |c| {
        known(c);
        set(c, &["hide-username-on-card"]);
    }));
    app.press("label:List").unwrap();
    app.wait_for("text:/desk-pc/").unwrap();
    assert!(!there(&app, named));

    let engine = core(NOWHERE, known);
    let mut app = start(engine.clone());
    app.press("label:List").unwrap();
    app.wait_for(named).unwrap();
    // The chosen one's card too.
    app.press("label:Office PC").unwrap();
    app.wait_for("card-more").unwrap();
    told(&engine, &["hide-username-on-card"]);
    until(&mut app, named, false);
    told(&engine, &[]);
    until(&mut app, named, true);
}

#[test]
fn changing_the_id_an_organization_turns_off() {
    let mut app = under(&["disable-change-id"]);
    app.press("label:ID").unwrap();
    app.wait_for("role:menu").unwrap();
    assert!(!there(&app, "role:menu >> text:Change ID"));
    app.press_key("Escape").unwrap();
    app.wait_for_gone("role:menu", SOON).unwrap();
    go(&mut app, "Settings");
    app.press(&tab("Account")).unwrap();
    app.wait_for("text:ID").unwrap();
    assert!(!there(&app, "change-id"));

    let (heard, mut asked) = unbounded_channel();
    let engine = core(&sign_in_server_telling(heard), |_| {});
    let mut app = start(engine.clone());
    go(&mut app, "Settings");
    app.press(&tab("Account")).unwrap();
    app.wait_until("change-id is enabled", SOON, |s| s.enabled("change-id").unwrap_or(false)).unwrap();
    app.press("change-id").unwrap();
    app.wait_for("new-id").unwrap();
    app.type_text("new-id", "brand-new-one").unwrap();
    // Taken away while the dialog is open: nothing is asked of the server.
    told(&engine, &["disable-change-id"]);
    until(&mut app, "change-id", false);
    app.press_key("Enter").unwrap();
    app.wait_for(MANAGED).unwrap();
    app.wait_for_gone("new-id", SOON).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    while let Ok(message) = asked.try_recv() {
        assert!(!matches!(message, ToServer::ChangeId { .. }), "{message:?}");
    }
    told(&engine, &[]);
    until(&mut app, "change-id", true);
}

#[test]
fn security_settings_an_organization_takes_away() {
    // The flag and what it takes away.
    let parts = [
        ("disable-change-permanent-password", "permanent-password"),
        ("disable-unlock-pin", "text:PIN for security settings"),
    ];
    for (flag, gone) in parts {
        let mut app = under(&[flag]);
        go(&mut app, "Settings");
        app.press(&tab("Security")).unwrap();
        app.wait_for("text:Permissions").unwrap();
        assert!(!there(&app, gone), "{flag}");

        let engine = core(NOWHERE, |_| {});
        let mut app = start(engine.clone());
        go(&mut app, "Settings");
        app.press(&tab("Security")).unwrap();
        app.wait_for(gone).unwrap();
        told(&engine, &[flag]);
        until(&mut app, gone, false);
        told(&engine, &[]);
        until(&mut app, gone, true);
    }
}

#[test]
fn installing_and_server_settings_an_organization_hides() {
    // The flag, the section it is in, and what it takes away.
    let parts = [
        ("disable-installation", "General", "text:Start with the system"),
        ("hide-server-settings", "Network", "text:ID / Relay server"),
        ("hide-proxy-settings", "Network", "text:Proxy"),
    ];
    for (flag, section, gone) in parts {
        let mut app = under(&[flag]);
        go(&mut app, "Settings");
        app.press(&tab(section)).unwrap();
        app.settle();
        assert!(!there(&app, gone), "{flag}");

        let engine = core(NOWHERE, |_| {});
        let mut app = start(engine.clone());
        go(&mut app, "Settings");
        app.press(&tab(section)).unwrap();
        app.wait_for(gone).unwrap();
        told(&engine, &[flag]);
        until(&mut app, gone, false);
        told(&engine, &[]);
        until(&mut app, gone, true);
    }
}

/// Which of the ways to connect Home's menu offers.
fn ways(app: &mut Headless) -> Vec<&'static str> {
    app.press("label:More ways to connect >> nth=0").unwrap();
    app.wait_for("role:menu >> text:Transfer file").unwrap();
    let ways = ["TCP tunneling", "RDP", "Terminal", "View camera"]
        .into_iter()
        .filter(|way| there(app, &format!("role:menu >> text:{way}")))
        .collect();
    app.press_key("Escape").unwrap();
    app.wait_for_gone("role:menu", SOON).unwrap();
    ways
}

#[test]
fn ways_to_connect_an_organization_hides() {
    const ALL: [&str; 4] = ["TCP tunneling", "RDP", "Terminal", "View camera"];
    let flags = [
        ("hide-toolbar-tcp-tunneling", vec!["Terminal", "View camera"]),
        ("hide-toolbar-terminal", vec!["TCP tunneling", "RDP", "View camera"]),
        ("hide-toolbar-view-camera", vec!["TCP tunneling", "RDP", "Terminal"]),
    ];
    for (flag, left) in flags {
        assert_eq!(ways(&mut under(&[flag])), left, "{flag}");
        let engine = core(NOWHERE, |_| {});
        let mut app = start(engine.clone());
        assert_eq!(ways(&mut app), ALL);
        told(&engine, &[flag]);
        app.settle();
        assert_eq!(ways(&mut app), left, "{flag}");
        // A computer's own menu offers the same.
        app.press("label:List").unwrap();
        app.press("label:Office PC").unwrap();
        app.press("card-more").unwrap();
        app.wait_for("role:menu >> text:Transfer file").unwrap();
        for way in ["TCP tunneling", "Terminal", "View camera"] {
            assert_eq!(there(&app, &format!("role:menu >> text:{way}")), left.contains(&way), "{flag} {way}");
        }
    }
}

#[test]
fn the_tray_icon_an_organization_hides() {
    // With it, closing the window of a computer that is shared only hides it.
    let stays = |app: &mut Headless| {
        app.press_window_close("main").unwrap();
        app.settle();
        app.window_ids().unwrap().iter().any(|w| w == "main")
    };
    assert!(stays(&mut start(sharing(|_| {}))));
    assert!(!stays(&mut start(sharing(|c| set(c, &["hide-tray"])))));
    let engine = sharing(|_| {});
    let mut app = start(engine.clone());
    told(&engine, &["hide-tray"]);
    app.settle();
    assert!(!stays(&mut app));
}

/// A client that only takes sessions: its ID and password, and nothing to open
/// computers with.
#[test]
fn a_client_for_incoming_sessions_only() {
    let only = |c: &mut Config| c.provision.host_only = true;
    let check = |app: &Headless| {
        assert!(there(app, "my-id") && there(app, "otp"));
        for gone in ["remote-id", "connect", "search"] {
            assert!(!there(app, gone), "{gone}");
        }
        for name in ["Sessions", "Files", "Recent sessions"] {
            assert!(!there(app, &tab(name)), "{name}");
        }
        for name in ["Incoming", "Settings", "Sign in"] {
            assert!(there(app, &tab(name)), "{name}");
        }
    };
    let mut app = desktop(crate::screens::root(core(NOWHERE, only)));
    app.wait_for("my-id").unwrap();
    app.settle();
    check(&app);
    // By itself, the column of panels stands in the middle of the window.
    let dock = app.screen().layout("dock").unwrap().expect("the dock").bounds;
    assert!(dock.origin.x > px(300.0), "{dock:?}");

    let engine = core(NOWHERE, |_| {});
    let mut app = start(engine.clone());
    go(&mut app, "Files");
    now(&engine, only);
    until(&mut app, "my-id", true);
    check(&app);
    // The other side asks to switch: nothing is opened back.
    engine.state.lock().unwrap().switch_out.push(("111222333".into(), "token".into()));
    engine.changed();
    app.wait_for("text:This app only takes incoming sessions").unwrap();
    check(&app);
    now(&engine, |c| c.provision.host_only = false);
    until(&mut app, "remote-id", true);
    assert!(there(&app, &tab("Sessions")));
}

/// A client that only opens sessions: no ID and password to give.
#[test]
fn a_client_for_outgoing_sessions_only() {
    let only = |c: &mut Config| c.provision.outgoing_only = true;
    let check = |app: &Headless| {
        assert!(there(app, "remote-id") && there(app, "connect"));
        // The plate still names this computer at its middle; its ID and password go.
        for gone in ["my-id", "otp", "text:ID", "text:Incoming sessions are turned off by your organization"] {
            assert!(!there(app, gone), "{gone}");
        }
        assert!(!there(app, &tab("Incoming")));
        for name in ["Sessions", "Files", "Settings", "Sign in"] {
            assert!(there(app, &tab(name)), "{name}");
        }
    };
    let app = start(core(NOWHERE, only));
    check(&app);

    let engine = core(NOWHERE, |_| {});
    let mut app = start(engine.clone());
    go(&mut app, "Incoming");
    now(&engine, only);
    until(&mut app, "remote-id", true);
    check(&app);
    now(&engine, |c| c.provision.outgoing_only = false);
    until(&mut app, "my-id", true);
    assert!(there(&app, &tab("Incoming")));
}

#[test]
fn settings_an_organization_locks_while_the_window_is_open() {
    let engine = core(NOWHERE, |_| {});
    let mut app = start(engine.clone());
    go(&mut app, "Settings");
    app.press(&tab("Network")).unwrap();
    let punch = "label:Enable UDP hole punching";
    app.wait_for(punch).unwrap();
    assert!(app.screen().enabled(punch).unwrap());
    now(&engine, |c| c.managed.lock_settings = Some(true));
    app.wait_until("locked", SOON, |s| !s.enabled(punch).unwrap_or(true)).unwrap();
    now(&engine, |c| c.managed.lock_settings = None);
    app.wait_until("unlocked", SOON, |s| s.enabled(punch).unwrap_or(false)).unwrap();
}

#[test]
fn options_an_organization_fixes() {
    let note = "text:These permissions are managed by your organization";
    let mouse = "label:Mouse and keyboard";
    let security = |app: &mut Headless| {
        go(app, "Settings");
        app.press(&tab("Security")).unwrap();
        app.wait_for("text:Permissions").unwrap();
    };
    let custom = |c: &mut Config| c.access_mode = crate::config::AccessMode::Custom;

    let mut app = under(&["access-mode=view"]);
    security(&mut app);
    assert!(there(&app, note));
    let mut app = start(core(NOWHERE, |c| {
        custom(c);
        set(c, &["enable-keyboard=N"]);
    }));
    security(&mut app);
    assert!(!app.screen().enabled(mouse).unwrap());

    let engine = core(NOWHERE, custom);
    let mut app = start(engine.clone());
    security(&mut app);
    assert!(!there(&app, note) && app.screen().enabled(mouse).unwrap());
    told(&engine, &["enable-keyboard=N"]);
    app.wait_until("fixed", SOON, |s| !s.enabled(mouse).unwrap_or(true)).unwrap();
    told(&engine, &["access-mode=view"]);
    until(&mut app, note, true);
    told(&engine, &[]);
    until(&mut app, note, false);
}

/// The name, the logo and the colour of a custom client are read at the start,
/// from its configuration; an organization can't change them after.
#[test]
fn a_custom_name_and_colour_are_the_window_s() {
    // They are set once for the whole program, so this runs in one of its own.
    const ALONE: &str = "ORBITDESK_TEST_BRAND";
    if std::env::var_os(ALONE).is_none() {
        let name = "screens::organization::a_custom_name_and_colour_are_the_window_s";
        let ran = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", name])
            .env(ALONE, "1")
            .output()
            .unwrap();
        let out = String::from_utf8_lossy(&ran.stdout).into_owned() + &String::from_utf8_lossy(&ran.stderr);
        assert!(ran.status.success() && out.contains("1 passed"), "{out}");
        return;
    }
    let app = start(core(NOWHERE, |c| {
        c.provision.app_name = Some("Acme Desk".into());
        c.provision.accent = Some("#ff5a1f".into());
    }));
    assert!(there(&app, "text:Acme Desk"));
    let connect = app.screen().view_style("connect").unwrap().expect("the button is drawn");
    assert_eq!(connect.background_color, Some(0xff5a_1fff));
}

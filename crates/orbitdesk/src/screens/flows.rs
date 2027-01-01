//! What a person does across the screens: popups, dialogs and signing in.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::testing::{
    APP_CODE, MAIL_CODE, NOWHERE, PASSWORD, controlled, core, core_on, following, go, host_apart, sign_in_server, sign_in_server_telling, visiting,
    start, visitor_apart,
};
use crate::config::{Accept, CodecPref, Config, Peer, ProxySetting, Verify};
use crate::controller::{Event, FileCmd, Handle};
use crate::core::{Ask, Call, CoreRef, Link, SIGN_IN_REFUSED};
use nsh_core::prelude::px;
use nsh_testing::Headless;
use orbitdesk_proto::crypto::KeyPair;
use orbitdesk_proto::msg::{LOCKS_AT_END, Msg, RemoteAction, SessionKind};
use orbitdesk_proto::rendezvous::{AuditEvent, LoginResult, SsoBegin, ToServer};
use orbitdesk_proto::transport;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

#[test]
fn an_email_and_its_codes_sign_in() {
    let mut app = start(core(&sign_in_server(), |_| {}));
    go(&mut app, "Sign in");
    app.wait_for("email").unwrap();
    app.type_text("email", "someone@example.com").unwrap();
    app.press("send-code").unwrap();
    app.wait_for("code").unwrap();
    // The address can be changed before a code is typed.
    app.press("text:Use another address").unwrap();
    app.wait_for("email").unwrap();
    app.press("send-code").unwrap();
    app.wait_for("code").unwrap();
    // A wrong code says so and leaves the boxes to try again.
    app.paste("code", &nsh_core::PasteEvent::new("111111".to_string())).unwrap();
    app.wait_for("text:Wrong code").unwrap();
    app.paste("code", &nsh_core::PasteEvent::new(MAIL_CODE.to_string())).unwrap();
    // The account has a second step.
    app.wait_for("text:Two-step verification").unwrap();
    app.type_text("app-code", APP_CODE).unwrap();
    app.press("sign-in").unwrap();
    app.wait_for("account-name").unwrap();
    app.wait_for("text:someone").unwrap();
}

#[test]
fn the_face_the_screens_ask_for_comes_with_the_app() {
    // A font file's weight, from its `OS/2` table.
    fn weight(face: &[u8]) -> u16 {
        let two = |at: usize| u16::from_be_bytes([face[at], face[at + 1]]);
        let table = (0..two(4) as usize).map(|i| 12 + i * 16).find(|&at| &face[at..at + 4] == b"OS/2").unwrap();
        let start = u32::from_be_bytes(face[table + 8..table + 12].try_into().unwrap()) as usize;
        two(start + 4)
    }
    let root = super::root(core(NOWHERE, |_| {}));
    let mut weights: Vec<u16> = root.fonts().iter().map(|face| weight(face)).collect();
    weights.sort_unstable();
    assert_eq!(weights, [400, 500, 600, 700]);
}

#[test]
fn a_section_of_settings_starts_at_its_top() {
    let mut app = start(core(NOWHERE, |_| {}));
    go(&mut app, "Settings");
    app.press("text:Security").unwrap();
    app.wait_for("text:Full access").unwrap();
    // To the end of a long section.
    app.scroll("text:Full access", px(10_000.0)).unwrap();
    app.press("text:General").unwrap();
    app.wait_for("text:Theme").unwrap();
    let first = app.screen().layout("text:Theme").unwrap().unwrap();
    assert!(!first.hidden && !first.clipped, "{first:?}");
}

/// Long enough for a popup or a dialog to have gone.
const GONE: Duration = Duration::from_secs(5);

#[test]
fn a_language_is_picked_from_its_popup() {
    let engine = core(NOWHERE, |_| {});
    let mut app = start(engine.clone());
    go(&mut app, "Settings");
    app.press("label:Language").unwrap();
    app.press("text:Tiếng Việt").unwrap();
    app.wait_for("text:Giao diện").unwrap();
    assert_eq!(engine.cfg().language, "vi");
    // And back, so the other tests find English.
    app.press("label:Ngôn ngữ").unwrap();
    app.press("text:English").unwrap();
    app.wait_for("text:Theme").unwrap();
}

/// The service is stood in for: a test registers none and asks nobody for
/// administrator rights.
#[cfg(windows)]
#[test]
fn a_service_moves_to_an_install_for_everyone_only_when_asked() {
    use crate::service::{Status, Way};
    const SWITCH: &str = "label:Run as a service (unattended access)";
    const QUESTION: &str = "text:Install Orbitdesk for everyone?";
    let engine = core(NOWHERE, |_| {});
    let service = |installed: bool, exposed: bool, way: Way| {
        let status = Status { installed, running: installed, location: String::new(), exposed };
        engine.state.lock().unwrap().service = Some((status, way));
    };
    let open = |app: &mut Headless| {
        go(app, "Home");
        go(app, "Settings");
    };

    // Turned on from a copy for one person: asked first, and no is no.
    service(false, false, Way::ForEveryone);
    let mut app = start(engine.clone());
    open(&mut app);
    app.wait_for("text:Not installed.").unwrap();
    app.press(SWITCH).unwrap();
    app.wait_for(QUESTION).unwrap();
    app.press("text:Cancel").unwrap();
    app.wait_for_gone(QUESTION, GONE).unwrap();

    // One that runs from there goes on; it says so and offers to set it up
    // again.
    service(true, true, Way::ForEveryone);
    open(&mut app);
    app.wait_for("text:Set up again").unwrap();
    let button = app.screen().layout("text:Set up again").unwrap().unwrap();
    assert!(!button.hidden && !button.clipped, "{button:?}");
    app.press("text:Set up again").unwrap();
    app.wait_for(QUESTION).unwrap();
    app.press("text:Install").unwrap();
    app.wait_for("text:not in a test").unwrap();

    // One that is for everyone already has nowhere to move to: no question.
    app = start(engine.clone());
    service(true, true, Way::Again);
    open(&mut app);
    app.wait_for("text:Set up again").unwrap();
    app.press("text:Set up again").unwrap();
    app.wait_for("text:not in a test").unwrap();
    assert!(app.screen().layout(QUESTION).unwrap().is_none());

    // With no installer beside the program there are words and no button.
    service(true, true, Way::Installer);
    open(&mut app);
    app.wait_for("text:To run as a service, Orbitdesk has to be installed for everyone: run the installer and choose everyone on this computer.").unwrap();
    assert!(app.screen().layout("text:Set up again").unwrap().is_none());

    // One that is fine has neither.
    service(true, false, Way::Here);
    open(&mut app);
    app.wait_for("text:Installed and running. While this window is open, the app shares the screen instead; the service takes over again when you close it.").unwrap();
    assert!(app.screen().layout("text:Set up again").unwrap().is_none());
}

#[test]
fn escape_closes_a_popup_without_choosing() {
    let engine = core(NOWHERE, |_| {});
    let mut app = start(engine.clone());
    go(&mut app, "Settings");
    app.press("label:Language").unwrap();
    app.wait_for("text:Deutsch").unwrap();
    app.press_key("Escape").unwrap();
    app.wait_for_gone("text:Deutsch", GONE).unwrap();
    assert_eq!(engine.cfg().language, "en");
}

#[test]
fn the_other_ways_to_connect_are_a_menu() {
    let mut app = start(core(NOWHERE, |_| {}));
    app.type_text("remote-id", "123456789").unwrap();
    app.press("label:More ways to connect >> nth=0").unwrap();
    app.press("role:menu >> text:Transfer file").unwrap();
    // The Files place, with the session's tab.
    app.wait_for("text:123 456 789").unwrap();
    app.wait_for_gone("remote-id", GONE).unwrap();
}

#[test]
fn a_computer_is_renamed_from_its_menu() {
    let engine = core(NOWHERE, |_| {});
    let mut app = start(engine.clone());
    let alias = || engine.cfg().peers["987654321"].alias.clone();
    // The list rather than the scene, and the computer picked from it.
    app.press("label:List").unwrap();
    app.press("label:Office PC").unwrap();
    app.press("card-more").unwrap();
    app.press("text:Rename").unwrap();
    app.wait_for("rename").unwrap();
    // Escape leaves the name as it was.
    app.press_key("Escape").unwrap();
    app.wait_for_gone("rename", GONE).unwrap();
    assert_eq!(alias(), "Office PC");
    app.press("card-more").unwrap();
    app.press("text:Rename").unwrap();
    app.wait_for("rename").unwrap();
    app.type_text("rename", " upstairs").unwrap();
    app.press_key("Enter").unwrap();
    app.wait_for_gone("rename", GONE).unwrap();
    assert_eq!(alias(), "Office PC upstairs");
}

#[test]
fn the_id_is_changed_in_a_dialog() {
    let mut app = start(core(&sign_in_server(), |_| {}));
    app.press("label:ID").unwrap();
    app.press("role:menu >> text:Change ID").unwrap();
    // Asked right there, over Home.
    app.wait_for("new-id").unwrap();
    app.press_key("Escape").unwrap();
    app.wait_for_gone("new-id", GONE).unwrap();
    app.press("label:ID").unwrap();
    app.press("role:menu >> text:Change ID").unwrap();
    app.wait_for("new-id").unwrap();
    app.press_key("ctrl+a").unwrap();
    app.type_text("new-id", "labdesk1").unwrap();
    app.press_key("Enter").unwrap();
    app.wait_for_gone("new-id", GONE).unwrap();
    app.wait_for("text:labdesk1").unwrap();
}

#[test]
fn the_address_book_takes_a_tag_and_a_computer_in_dialogs() {
    let engine = core(NOWHERE, |_| {});
    let mut app = start(engine.clone());
    app.press("text:Address book").unwrap();
    app.press("tags-menu").unwrap();
    app.press("role:menu >> text:Add tag").unwrap();
    app.wait_for("tag-name").unwrap();
    app.type_text("tag-name", "lab").unwrap();
    app.press_key("Enter").unwrap();
    app.wait_for_gone("tag-name", GONE).unwrap();
    app.wait_for("text:lab").unwrap();
    app.press("book-add").unwrap();
    app.wait_for("book-id").unwrap();
    app.press_key("Escape").unwrap();
    app.wait_for_gone("book-id", GONE).unwrap();
}

#[test]
fn a_tag_and_a_computer_have_menus_of_their_own() {
    let mut app = start(core(NOWHERE, |_| {}));
    // The secondary button on a row of the list.
    app.press("label:List").unwrap();
    app.right_click("label:Office PC").unwrap();
    app.press("role:menu >> text:Rename").unwrap();
    app.wait_for("rename").unwrap();
    app.press_key("Escape").unwrap();
    app.wait_for_gone("rename", GONE).unwrap();
    // And on a tag of the address book, whose books are picked from a popup.
    app.press("text:Address book").unwrap();
    app.press("label:Address book").unwrap();
    app.press_key("Escape").unwrap();
    app.press("tags-menu").unwrap();
    app.press("role:menu >> text:Add tag").unwrap();
    app.type_text("tag-name", "lab").unwrap();
    app.press_key("Enter").unwrap();
    app.wait_for_gone("tag-name", GONE).unwrap();
    for entry in ["Rename tag", "Change color", "Delete tag"] {
        app.right_click("text:lab").unwrap();
        app.press(&format!("role:menu >> text:{entry}")).unwrap();
        app.wait_for_gone("role:menu", GONE).unwrap();
        app.press_key("Escape").unwrap();
        app.settle();
    }
    app.wait_for("text:lab").unwrap();
}

#[test]
fn the_list_is_sorted_from_its_menu() {
    let engine = core(NOWHERE, |c| {
        // Used before the other, and first by ID.
        c.recent = vec!["987654321".into(), "111111111".into()];
        c.peers.insert("111111111".into(), Peer { alias: "Laptop".into(), ..Default::default() });
    });
    let mut app = start(engine);
    app.press("label:List").unwrap();
    app.wait_for("label:Laptop").unwrap();
    let top = |app: &Headless, name: &str| app.screen().layout(&format!("label:{name}")).unwrap().unwrap().bounds.origin.y.0;
    assert!(top(&app, "Office PC") < top(&app, "Laptop"));
    app.press("label:Sort by").unwrap();
    app.press("role:menu >> text:Remote ID").unwrap();
    app.wait_for_gone("role:menu", GONE).unwrap();
    app.settle();
    assert!(top(&app, "Laptop") < top(&app, "Office PC"));
}

#[test]
fn settings_choices_come_from_popups() {
    let engine = core(NOWHERE, |_| {});
    let mut app = start(engine.clone());
    go(&mut app, "Settings");
    go(&mut app, "Security");
    app.press("label:Accept incoming connections").unwrap();
    app.press("text:Accept sessions via password").unwrap();
    app.wait_for_gone("text:Accept sessions via click", GONE).unwrap();
    assert!(matches!(engine.cfg().accept, Accept::Password));
    app.press("label:Password verification").unwrap();
    app.press("text:Use one-time password").unwrap();
    app.settle();
    assert!(matches!(engine.cfg().verify, Verify::OneTime));
    go(&mut app, "Display");
    app.press("label:Codec").unwrap();
    app.press("text:H.264").unwrap();
    app.settle();
    assert!(matches!(engine.cfg().codec, CodecPref::H264));
}

/// The system speaks English and the settings say Vietnamese: Home's two boxes
/// have the settings' words from the first picture on, and the next language's
/// once another is chosen.
#[test]
fn homes_boxes_speak_the_language_of_the_settings() {
    let mut app = start(core(NOWHERE, |c| c.language = "vi".into()));
    app.settle();
    let says = |app: &Headless, id: &str, words: &str| {
        let label = app.screen().accessibility(Some(id)).unwrap().expect(id).label;
        assert_eq!(label.as_deref(), Some(words), "{id}'s name");
        assert!(app.screen().matches(&format!("text:{words}")).unwrap(), "{id} doesn't show {words:?}");
    };
    says(&app, "remote-id", "Nhập ID từ xa");
    says(&app, "search", "Tìm ID, tên hoặc người dùng");
    go(&mut app, "Cài đặt");
    app.press("label:Ngôn ngữ").unwrap();
    app.press("text:Deutsch").unwrap();
    app.settle();
    go(&mut app, "Start");
    app.wait_for("remote-id").unwrap();
    says(&app, "remote-id", "Remote-ID eingeben");
    says(&app, "search", "ID, Name oder Benutzer suchen");
}

#[test]
fn every_switch_in_settings_turns_its_setting() {
    let engine = core(NOWHERE, |_| {});
    let mut app = start(engine.clone());
    go(&mut app, "Settings");
    let flip = |app: &mut Headless, label: &str, read: fn(&Config) -> bool| {
        let before = read(&engine.cfg());
        app.press(&format!("label:{label}")).unwrap();
        app.settle();
        assert_ne!(read(&engine.cfg()), before, "{label}");
    };
    flip(&mut app, "Open each session in a new window instead of a tab", |c| c.new_window);
    flip(&mut app, "Show the other computer's displays in separate windows", |c| c.displays_in_windows);
    flip(&mut app, "Ask for a note when a session I started ends", |c| c.ask_for_note);
    go(&mut app, "Security");
    app.press("text:Custom").unwrap();
    app.settle();
    flip(&mut app, "Clipboard", |c| c.own_perms.fields().iter().any(|f| f.0 == "clipboard" && f.2));
    flip(&mut app, "Numbers only", |c| c.otp_digits);
    flip(&mut app, "Only allow connections while the Orbitdesk window is open", |c| c.only_window_open);
    flip(&mut app, "Close a session after the other side is inactive", |c| c.idle_minutes > 0);
    go(&mut app, "Network");
    flip(&mut app, "Enable direct IP access", |c| c.direct_access);
    flip(&mut app, "Let other computers on this network find this one", |c| c.lan_discovery);
    flip(&mut app, "Enable UDP hole punching", |c| c.punch_on());
    go(&mut app, "Updates");
    flip(&mut app, "Check for updates on startup", |c| c.check_updates);
}

#[test]
fn a_password_a_pin_and_a_whitelist_are_set_and_taken_away() {
    let engine = core(NOWHERE, |_| {});
    let mut app = start(engine.clone());
    go(&mut app, "Settings");
    go(&mut app, "Security");
    app.type_text("permanent-password", "headless-only").unwrap();
    app.type_text("permanent-password-again", "headless-only").unwrap();
    app.press("set-permanent-password").unwrap();
    app.settle();
    assert!(engine.cfg().permanent.is_some());
    app.type_text("whitelist", "10.0.0.5").unwrap();
    app.press_key("Enter").unwrap();
    app.settle();
    assert_eq!(engine.cfg().ip_whitelist, ["10.0.0.5"]);
    app.press("text:Turn off").unwrap();
    app.settle();
    assert!(engine.cfg().ip_whitelist.is_empty());
    app.type_text("new-pin", "2468").unwrap();
    app.type_text("new-pin-again", "2468").unwrap();
    app.press_key("Enter").unwrap();
    app.settle();
    assert!(engine.cfg().settings_pin.is_some());
    // Coming back, the page asks for it before it shows anything.
    go(&mut app, "Home");
    go(&mut app, "Settings");
    go(&mut app, "Security");
    app.wait_for("pin-unlock").unwrap();
    app.wait_for_gone("permanent-password", GONE).unwrap();
    app.type_text("pin-unlock", "1111").unwrap();
    app.press_key("Enter").unwrap();
    app.wait_for("text:Wrong PIN").unwrap();
    app.type_text("pin-unlock", "2468").unwrap();
    app.press_key("Enter").unwrap();
    app.wait_for("permanent-password").unwrap();
}

#[test]
fn a_name_and_password_sign_in_and_out() {
    let mut app = start(core(&sign_in_server(), |_| {}));
    go(&mut app, "Sign in");
    app.wait_for("email").unwrap();
    app.press("text:Use a password instead").unwrap();
    app.wait_for("user").unwrap();
    app.type_text("user", "someone").unwrap();
    app.type_text("password", PASSWORD).unwrap();
    app.press("log-in").unwrap();
    // The account has a second step: the page says which, and the cursor
    // is in its box.
    app.wait_for("password-code").unwrap();
    app.wait_for("text:Two-step verification is on: enter the code from your authenticator app (or a recovery code).").unwrap();
    app.settle();
    for digit in APP_CODE.chars() {
        app.press_char(&digit.to_string()).unwrap();
    }
    assert_eq!(app.screen().input_text("password-code").unwrap(), Some(APP_CODE));
    app.press("log-in").unwrap();
    app.wait_for("account-name").unwrap();
    app.press("log-out").unwrap();
    app.wait_for("email").unwrap();
}

#[test]
fn the_id_and_password_are_copied_and_the_password_made_anew() {
    let engine = core(NOWHERE, |_| {});
    let mut app = start(engine.clone());
    let password = || engine.state.lock().unwrap().otp.clone();
    app.press("label:Copy ID").unwrap();
    app.wait_for("text:ID copied").unwrap();
    app.press("label:Copy password").unwrap();
    app.wait_for("text:Password copied").unwrap();
    let before = password();
    app.press("label:Make a new one now").unwrap();
    app.settle();
    assert_ne!(password(), before);
}

#[test]
fn every_way_to_connect_opens_a_session() {
    let mut app = start(core(NOWHERE, |_| {}));
    app.type_text("remote-id", "123456789").unwrap();
    app.press("text:Connect >> nth=0").unwrap();
    app.wait_for("text:123 456 789").unwrap();
    for way in ["Transfer file", "View only", "TCP tunneling", "Terminal", "View camera"] {
        go(&mut app, "Home");
        // What was typed is still there.
        assert_eq!(app.screen().input_text("remote-id").unwrap(), Some("123456789"));
        app.press("label:More ways to connect >> nth=0").unwrap();
        app.press(&format!("role:menu >> text:{way}")).unwrap();
        app.wait_for_gone("remote-id", GONE).unwrap();
    }
}

#[test]
fn saved_passwords_are_taken_away_again() {
    let engine = core(NOWHERE, |_| {});
    let mut app = start(engine.clone());
    go(&mut app, "Settings");
    go(&mut app, "Security");
    app.type_text("permanent-password", PASSWORD).unwrap();
    app.type_text("permanent-password-again", PASSWORD).unwrap();
    app.press_key("Enter").unwrap();
    app.settle();
    app.press("remove-permanent-password").unwrap();
    app.settle();
    assert!(engine.cfg().permanent.is_none());
    app.type_text("default-password", PASSWORD).unwrap();
    app.press_key("Enter").unwrap();
    app.settle();
    assert_eq!(engine.cfg().default_password, PASSWORD);
    app.press("remove-default-password").unwrap();
    app.settle();
    assert!(engine.cfg().default_password.is_empty());
    app.type_text("new-pin", "2468").unwrap();
    app.type_text("new-pin-again", "2468").unwrap();
    app.press_key("Enter").unwrap();
    app.settle();
    app.press("remove-pin").unwrap();
    app.settle();
    assert!(engine.cfg().settings_pin.is_none());
}

#[test]
fn what_an_organization_sets_is_shown_and_locked() {
    let engine = core(NOWHERE, |c| {
        c.managed.allow_incoming = Some(false);
        c.managed.lock_settings = Some(true);
    });
    let mut app = start(engine.clone());
    app.wait_for("text:Incoming sessions are turned off by your organization").unwrap();
    go(&mut app, "Settings");
    app.wait_for("text:Your organization's server sets these, and has locked this computer's settings.").unwrap();
    app.wait_for("text:Turned off").unwrap();
    // What is locked looks it, and a press leaves it as it is.
    go(&mut app, "Network");
    assert!(!app.screen().enabled("label:Enable UDP hole punching").unwrap());
    let punch = engine.cfg().punch_on();
    let _ = app.press("label:Enable UDP hole punching");
    app.settle();
    assert_eq!(engine.cfg().punch_on(), punch);
    go(&mut app, "Security");
    assert!(!app.screen().enabled("label:Accept incoming connections").unwrap());
    let _ = app.press("label:Accept incoming connections");
    app.settle();
    assert!(app.screen().layout("text:Accept sessions via click").unwrap().is_none(), "the list opened");
}

#[test]
fn the_server_is_applied_copied_out_and_read_back() {
    let engine = core(NOWHERE, |_| {});
    let mut app = start(engine.clone());
    go(&mut app, "Settings");
    go(&mut app, "Network");
    app.press("text:Export").unwrap();
    app.settle();
    app.type_text("server", "9").unwrap();
    app.press_key("Enter").unwrap();
    app.settle();
    assert_eq!(engine.cfg().server, format!("{NOWHERE}9"));
    // What was copied out brings the first one back.
    app.press("text:Import").unwrap();
    app.settle();
    assert_eq!(engine.cfg().server, NOWHERE);
}

#[test]
fn locked_settings_take_no_keys() {
    let engine = core(NOWHERE, |_| {});
    let mut app = start(engine.clone());
    go(&mut app, "Settings");
    // The keyboard is left on a switch.
    let switch = "label:Ask for a note when a session I started ends";
    app.press(switch).unwrap();
    app.press(switch).unwrap();
    app.settle();
    let before = engine.cfg();
    controlled(&engine, false);
    engine.changed();
    app.wait_for("settings-locked").unwrap();
    for key in ["Space", "Enter", "ArrowRight", "ArrowDown", "Tab", "Space"] {
        app.press_key(key).unwrap();
    }
    app.settle();
    assert!(engine.cfg() == before, "a key changed a setting");
    app.wait_for_gone(switch, GONE).unwrap();
    app.wait_for_gone("text:Security", GONE).unwrap();
    // The person here still says what the visitor may do.
    let clipboard = || engine.state.lock().unwrap().incoming[0].perms.lock().unwrap().clipboard;
    assert!(clipboard());
    app.press("label:Clipboard").unwrap();
    app.settle();
    assert!(!clipboard());
}

#[test]
fn a_box_in_locked_settings_takes_no_enter() {
    let engine = core(NOWHERE, |_| {});
    let mut app = start(engine.clone());
    go(&mut app, "Settings");
    go(&mut app, "Security");
    app.type_text("permanent-password", PASSWORD).unwrap();
    app.type_text("permanent-password-again", PASSWORD).unwrap();
    controlled(&engine, false);
    engine.changed();
    app.wait_for("settings-locked").unwrap();
    app.press_key("Enter").unwrap();
    app.settle();
    assert!(engine.cfg().permanent.is_none());
}

#[test]
fn a_write_is_refused_before_the_screen_has_heard_of_the_lock() {
    let engine = core(NOWHERE, |_| {});
    let mut app = start(engine.clone());
    go(&mut app, "Settings");
    go(&mut app, "Security");
    app.type_text("permanent-password", PASSWORD).unwrap();
    app.type_text("permanent-password-again", PASSWORD).unwrap();
    // Someone takes control and the screens don't know it yet.
    controlled(&engine, false);
    app.press_key("Enter").unwrap();
    app.settle();
    assert!(engine.cfg().permanent.is_none());
    // Being refused, they hear.
    app.wait_for("settings-locked").unwrap();
}

#[test]
fn a_visitor_who_may_change_settings_finds_them_open() {
    let engine = core(NOWHERE, |_| {});
    let mut app = start(engine.clone());
    controlled(&engine, true);
    engine.changed();
    go(&mut app, "Settings");
    app.press("label:Ask for a note when a session I started ends").unwrap();
    app.settle();
    assert!(engine.cfg().ask_for_note);
}

#[test]
fn what_settings_opened_closes_when_they_lock() {
    let engine = core(&sign_in_server(), |_| {});
    let mut app = start(engine.clone());
    let unlock = || {
        engine.state.lock().unwrap().incoming.clear();
        engine.changed();
    };
    let lock = || {
        controlled(&engine, false);
        engine.changed();
    };
    go(&mut app, "Settings");
    // A popup.
    app.press("label:Language").unwrap();
    app.wait_for("text:Deutsch").unwrap();
    lock();
    app.wait_for("settings-locked").unwrap();
    app.wait_for_gone("text:Deutsch", GONE).unwrap();
    unlock();
    app.wait_for_gone("settings-locked", GONE).unwrap();
    // A dialog.
    go(&mut app, "Account");
    // Once the server answers.
    app.wait_until("change-id is enabled", GONE, |s| s.enabled("change-id").unwrap_or(false)).unwrap();
    app.press("change-id").unwrap();
    app.wait_for("new-id").unwrap();
    lock();
    app.wait_for_gone("new-id", GONE).unwrap();
}

/// `orbitdesk set-password` and `set-server` beside the open window.
#[test]
fn what_a_command_writes_shows_in_the_open_window() {
    let folder = std::env::temp_dir().join(format!("orbitdesk-window-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let file = folder.join("config.json");
    let mut cfg = Config::load_at(file.clone()).unwrap();
    (cfg.server, cfg.language, cfg.check_updates) = (NOWHERE.into(), "en".into(), false);
    cfg.save().unwrap();
    let engine = following(cfg);
    let mut app = start(engine.clone());
    go(&mut app, "Settings");
    app.press("role:tab >> text:Security").unwrap();
    app.wait_for("text:/^Set a permanent password/").unwrap();
    assert!(app.screen().layout("remove-permanent-password").unwrap().is_none());

    let mut command = Config::load_at(file.clone()).unwrap();
    command.set_permanent(Some(PASSWORD));
    command.save().unwrap();
    // Set: it can be removed.
    app.wait_for("remove-permanent-password").unwrap();

    // The server too: the box shows it, and the connection is made anew.
    app.press("role:tab >> text:Network").unwrap();
    app.wait_for("server").unwrap();
    let server = sign_in_server();
    command.server = server.clone();
    command.save().unwrap();
    app.wait_until("the new server is shown", GONE, |s| s.input_text("server").unwrap_or_default() == Some(server.as_str())).unwrap();
    app.wait_until("connected to it", GONE, |_| engine.state.lock().unwrap().link == Link::Online).unwrap();
    // A change made in the window keeps what the command wrote.
    engine.update_cfg(|c| c.punch = false);
    let written = Config::load_at(file).unwrap();
    assert!(!written.punch && written.permanent == command.permanent && written.server == server);
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn the_proxy_keeps_its_name_and_password() {
    let engine = core(NOWHERE, |c| {
        c.proxy = Some(ProxySetting { http: false, addr: "p.example:1080".into(), user: "u".into(), pass: PASSWORD.into() });
    });
    let mut app = start(engine.clone());
    go(&mut app, "Settings");
    go(&mut app, "Network");
    assert_eq!(app.screen().input_text("label:User name").unwrap(), Some("u"));
    // Applied again as it stands: the server's button comes first.
    app.press("text:Apply >> nth=1").unwrap();
    app.settle();
    let proxy = engine.cfg().proxy.unwrap();
    assert_eq!((proxy.user.as_str(), proxy.pass.as_str()), ("u", PASSWORD));
}

#[test]
fn enter_leaves_the_cursor_in_a_box() {
    let mut app = start(core(NOWHERE, |_| {}));
    app.type_text("remote-id", "12").unwrap();
    app.press_key("Enter").unwrap();
    app.wait_for("text:Enter an ID or an IP address").unwrap();
    // Typed on, without looking for the box again.
    app.press_char("3").unwrap();
    assert_eq!(app.screen().input_text("remote-id").unwrap(), Some("123"));
}

/// The host stops asking the person there as soon as whoever asked gives up,
/// not only once its own patience has run out.
#[test]
fn a_request_goes_when_the_caller_gives_up() {
    let host = core(NOWHERE, |_| {});
    // Somebody is at this one to be asked.
    host.ui.store(true, std::sync::atomic::Ordering::Relaxed);
    let listener = host.rt.block_on(tokio::net::TcpListener::bind("127.0.0.1:0")).unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let (to_server, _heard) = tokio::sync::mpsc::unbounded_channel();
    host.rt.spawn({
        let host = host.clone();
        async move {
            let (tcp, peer) = listener.accept().await.unwrap();
            crate::host::run_direct(host, to_server, tcp, peer).await;
        }
    });
    let kind = orbitdesk_proto::msg::SessionKind::Control;
    let handle = crate::controller::start(core(NOWHERE, |_| {}), address, String::new(), kind, false, || {});
    let asked = |want: usize| {
        let end = std::time::Instant::now() + Duration::from_secs(10);
        while host.state.lock().unwrap().asks.len() != want {
            assert!(std::time::Instant::now() < end, "never {want} asking");
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    asked(1);
    drop(handle);
    asked(0);
}

/// Signing in would hand this computer to another account: a visitor without
/// leave to change its settings finds nothing on the page, and what was typed
/// goes with it.
#[test]
fn signing_in_is_locked_while_this_computer_is_controlled() {
    let (heard, mut asked) = unbounded_channel();
    let engine = core(&sign_in_server_telling(heard), |_| {});
    let mut app = start(engine.clone());
    go(&mut app, "Sign in");
    app.wait_for("email").unwrap();
    app.type_text("email", "someone@example.com").unwrap();
    controlled(&engine, false);
    engine.changed();
    app.wait_for("sign-in-locked").unwrap();
    app.wait_for_gone("email", GONE).unwrap();
    app.wait_for_gone("send-code", GONE).unwrap();
    let words = app.screen().layout("sign-in-locked").unwrap().unwrap();
    assert!(!words.hidden && words.bounds.size.height > px(0.0), "{words:?}");
    for key in ["Enter", "Tab", "Space", "Enter"] {
        app.press_key(key).unwrap();
    }
    // Nor by going away and coming back.
    go(&mut app, "Home");
    go(&mut app, "Sign in");
    app.wait_for("sign-in-locked").unwrap();
    assert!(!app.screen().shows("Email address"));
    while let Ok(sent) = asked.try_recv() {
        assert!(!matches!(sent, ToServer::EmailSignIn { .. } | ToServer::Login { .. }), "{sent:?}");
    }
    // Open again once they have left, and empty.
    engine.state.lock().unwrap().incoming.clear();
    engine.changed();
    app.wait_for("email").unwrap();
    assert_eq!(app.screen().input_text("email").unwrap(), Some(""));
}

#[test]
fn a_sign_in_is_refused_before_the_screen_has_heard_of_the_lock() {
    let engine = core(&sign_in_server(), |_| {});
    let mut app = start(engine.clone());
    go(&mut app, "Sign in");
    app.wait_for("email").unwrap();
    app.type_text("email", "someone@example.com").unwrap();
    // Someone takes control and the screens don't know it yet.
    controlled(&engine, false);
    app.press_key("Enter").unwrap();
    app.settle();
    // Being refused, they hear.
    app.wait_for("sign-in-locked").unwrap();
}

#[test]
fn logging_out_is_locked_too() {
    let engine = core(&sign_in_server(), |c| {
        c.account = Some("someone".into());
        c.account_token = Some("t".into());
    });
    let mut app = start(engine.clone());
    go(&mut app, "Account");
    app.wait_for("log-out").unwrap();
    // Refused before the screen has heard of the visitor.
    controlled(&engine, false);
    app.press("log-out").unwrap();
    app.settle();
    assert_eq!(engine.state.lock().unwrap().account.as_deref(), Some("someone"));
    assert!(engine.cfg().account_token.is_some(), "signed out by the visitor");
    app.wait_for("sign-in-locked").unwrap();
    app.wait_for_gone("log-out", GONE).unwrap();
}

/// Waits until the engine has reached its server.
fn online(engine: &CoreRef) {
    let end = Instant::now() + Duration::from_secs(10);
    while engine.state.lock().unwrap().link != Link::Online {
        assert!(Instant::now() < end, "never online");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The next thing the server is asked that `wanted` takes.
fn heard(engine: &CoreRef, asked: &mut UnboundedReceiver<ToServer>, wanted: impl Fn(&ToServer) -> bool) {
    engine.rt.block_on(async {
        let found = async {
            while !wanted(&asked.recv().await.expect("the server is gone")) {}
        };
        tokio::time::timeout(Duration::from_secs(10), found).await.expect("the server never heard it");
    });
}

/// The answer to a sign-in is what writes it: a visitor who came while it was
/// out stops it, gone again or not.
#[test]
fn a_sign_in_a_visitor_came_during_is_not_kept() {
    let (said, mut asked) = unbounded_channel();
    let engine = core(&sign_in_server_telling(said), |_| {});
    online(&engine);
    let signing = engine.rt.spawn({
        let engine = engine.clone();
        async move { engine.login("slow", PASSWORD, None).await.unwrap() }
    });
    heard(&engine, &mut asked, |m| matches!(m, ToServer::Login { .. }));
    controlled(&engine, false);
    engine.state.lock().unwrap().incoming.clear();
    let answer = engine.rt.block_on(signing).unwrap();
    assert!(matches!(&answer, LoginResult::Failed(why) if why == SIGN_IN_REFUSED), "{answer:?}");
    assert!(engine.state.lock().unwrap().account.is_none());
    assert!(engine.cfg().account_token.is_none());
    // The server had bound this computer to the account; it is told to forget.
    heard(&engine, &mut asked, |m| matches!(m, ToServer::SetAccount { account_token: None }));
    // While they are here, the password isn't even sent.
    controlled(&engine, false);
    let answer = engine.rt.block_on(engine.login("slow", PASSWORD, None)).unwrap();
    assert!(matches!(&answer, LoginResult::Failed(why) if why == SIGN_IN_REFUSED), "{answer:?}");
    std::thread::sleep(Duration::from_millis(200));
    while let Ok(sent) = asked.try_recv() {
        assert!(!matches!(sent, ToServer::Login { .. }), "the password went out");
    }
}

/// A visitor could finish a sign-in in the browser here with their own account,
/// and leave before the app next asks how it went.
#[test]
fn a_browser_sign_in_ends_when_a_visitor_comes() {
    let engine = core(&sign_in_server(), |_| {});
    online(&engine);
    let begin = SsoBegin { url: "https://example.invalid/".into(), code: "1".into(), poll: "p".into(), expires_in: 60 };
    let waiting = engine.rt.spawn({
        let engine = engine.clone();
        async move { engine.sso_wait(&begin, || false).await.unwrap() }
    });
    std::thread::sleep(Duration::from_millis(300));
    controlled(&engine, false);
    engine.state.lock().unwrap().incoming.clear();
    let answer = engine
        .rt
        .block_on(async { tokio::time::timeout(Duration::from_secs(10), waiting).await })
        .expect("still waiting for the browser")
        .unwrap();
    assert!(matches!(&answer, LoginResult::Failed(why) if why == SIGN_IN_REFUSED), "{answer:?}");
}

/// Longer than a press from a session is still taken for theirs.
const THEIR_PRESS_PASSED: Duration = Duration::from_millis(1100);

/// A visitor can work the Connection window through their session: what they
/// press there must not give them back what was taken from them.
#[test]
fn a_press_from_the_session_turns_no_permission_on() {
    let engine = core(NOWHERE, |_| {});
    let mut app = start(engine.clone());
    controlled(&engine, false);
    engine.changed();
    let clipboard = || engine.state.lock().unwrap().incoming[0].perms.lock().unwrap().clipboard;
    app.wait_for("label:Clipboard").unwrap();
    // Taking away is done, whoever presses.
    engine.pressed.now();
    app.press("label:Clipboard").unwrap();
    app.settle();
    assert!(!clipboard());
    // Giving is not, right after a press came through a session.
    engine.pressed.now();
    app.press("label:Clipboard").unwrap();
    app.settle();
    assert!(!clipboard(), "the visitor gave it back to themself");
    app.wait_for("press-again").unwrap();
    // Once they have stopped, the person here gives it.
    std::thread::sleep(THEIR_PRESS_PASSED);
    app.press("label:Clipboard").unwrap();
    app.settle();
    assert!(clipboard());
    app.wait_for_gone("press-again", GONE).unwrap();
    // Disconnect works for everyone.
    engine.pressed.now();
    let cancel = engine.state.lock().unwrap().incoming[0].cancel.clone();
    app.press("disconnect").unwrap();
    app.settle();
    engine
        .rt
        .block_on(async { tokio::time::timeout(Duration::from_secs(1), cancel.notified()).await })
        .expect("not disconnected");
}

/// The warning under a request is true of what that kind of session gets.
#[test]
fn a_request_says_what_saying_yes_would_give_away() {
    use orbitdesk_proto::msg::Permissions;
    let watching = Permissions { input: false, ..Permissions::ALL };
    for (kind, perms, what) in [
        (SessionKind::Control, Permissions::ALL, "They will see your screen and control your mouse and keyboard."),
        // Not allowed here: they only get to look.
        (SessionKind::Control, watching, "They will see your screen."),
        (SessionKind::View, watching, "They will see your screen."),
        (SessionKind::FileTransfer, Permissions::ALL, "They will be able to open, change and delete your files."),
        (SessionKind::Terminal, Permissions::ALL, "They will be able to run commands on this computer."),
        (SessionKind::Tunnel, Permissions::ALL, "They will be able to reach services on this computer and its network."),
        (SessionKind::Camera, Permissions::ALL, "They will see what your camera sees."),
    ] {
        let engine = core(NOWHERE, |_| {});
        let mut app = start(engine.clone());
        let (answer, _answered) = tokio::sync::oneshot::channel();
        engine.state.lock().unwrap().asks.push(Ask {
            session: "asks".into(),
            who: "Second (987 654 321)".into(),
            user: None,
            kind,
            perms,
            answer: Arc::new(Mutex::new(Some(answer))),
        });
        engine.changed();
        app.wait_for(&format!("text:Only accept if you know who this is. {what}")).unwrap();
    }
}

/// Maximised, the request window is painted to its edges, so its stage is at
/// least as large as the largest screen.
#[test]
fn the_request_window_is_painted_however_large_it_is_made() {
    let engine = core(NOWHERE, |_| {});
    let mut app = start(engine.clone());
    let (answer, _answered) = tokio::sync::oneshot::channel();
    engine.state.lock().unwrap().asks.push(Ask {
        session: "asks".into(),
        who: "Second (987 654 321)".into(),
        user: None,
        kind: SessionKind::Control,
        perms: orbitdesk_proto::msg::Permissions::ALL,
        answer: Arc::new(Mutex::new(Some(answer))),
    });
    engine.changed();
    app.wait_for("accept").unwrap();
    app.settle();
    let stage = app.screen().layout("connection-stage").unwrap().expect("no stage").bounds;
    assert!(f32::from(stage.size.width) >= 7680.0 && f32::from(stage.size.height) >= 4320.0, "{stage:?}");
}

/// The server says who is online by ID: of a computer reached by its address
/// nothing is claimed.
#[test]
fn a_computer_reached_by_its_address_is_not_called_offline() {
    for (id, offline) in [("192.0.2.7", false), ("111222333", true)] {
        let engine = core(NOWHERE, |c| {
            c.recent = vec![id.into()];
            c.peers.insert(id.into(), crate::config::Peer { alias: "Studio".into(), ..Default::default() });
        });
        let mut app = start(engine);
        app.wait_for("card-connect").unwrap();
        app.settle();
        let texts = app.screen().texts().join("\n");
        assert!(texts.contains("Studio"), "{texts}");
        assert_eq!(texts.contains("Offline"), offline, "{id}: {texts}");
    }
}

/// A request opens its window without taking the keyboard from anyone.
#[test]
fn a_request_takes_the_keyboard_from_nobody() {
    let engine = core(NOWHERE, |_| {});
    let mut app = start(engine.clone());
    let (answer, _answered) = tokio::sync::oneshot::channel();
    engine.state.lock().unwrap().asks.push(Ask {
        session: "asks".into(),
        who: "Second (987 654 321)".into(),
        user: None,
        kind: SessionKind::Control,
        perms: orbitdesk_proto::msg::Permissions::ALL,
        answer: Arc::new(Mutex::new(Some(answer))),
    });
    engine.changed();
    app.wait_for("accept").unwrap();
    app.settle();
    let asking = app.window_state("connection").unwrap().expect("no window");
    assert!(!asking.focused, "it took the keyboard");
    assert!(app.window_state("main").unwrap().expect("no main window").focused);
}

#[test]
fn a_press_from_the_session_lets_nobody_else_in() {
    let engine = core(NOWHERE, |_| {});
    let mut app = start(engine.clone());
    let (answer, mut answered) = tokio::sync::oneshot::channel();
    engine.state.lock().unwrap().asks.push(Ask {
        session: "asks".into(),
        who: "Second (987 654 321)".into(),
        user: None,
        kind: SessionKind::Control,
        perms: orbitdesk_proto::msg::Permissions::ALL,
        answer: Arc::new(Mutex::new(Some(answer))),
    });
    engine.changed();
    app.wait_for("accept").unwrap();
    engine.pressed.now();
    app.press("accept").unwrap();
    app.settle();
    assert!(answered.try_recv().is_err(), "let in by the visitor's own press");
    assert_eq!(engine.state.lock().unwrap().asks.len(), 1);
    std::thread::sleep(THEIR_PRESS_PASSED);
    app.press("accept").unwrap();
    app.settle();
    assert_eq!(answered.try_recv(), Ok(true));
}

#[test]
fn a_press_from_the_session_answers_no_call() {
    let engine = core(NOWHERE, |_| {});
    let mut app = start(engine.clone());
    let mut said = controlled(&engine, false);
    engine.state.lock().unwrap().incoming[0].call = Call::Ringing;
    engine.changed();
    app.wait_for("text:Answer").unwrap();
    let answered = |said: &mut UnboundedReceiver<Msg>| {
        std::iter::from_fn(|| said.try_recv().ok()).any(|m| matches!(m, Msg::VoiceState { on: true, .. }))
    };
    engine.pressed.now();
    app.press("text:Answer").unwrap();
    app.settle();
    assert!(!answered(&mut said), "the visitor opened the microphone here");
    std::thread::sleep(THEIR_PRESS_PASSED);
    app.press("text:Answer").unwrap();
    app.settle();
    assert!(answered(&mut said));
}

/// A refusal reaches whoever asked: the host leaves it to them to hang up, as
/// closing under the reason can lose it.
#[test]
fn a_refused_caller_is_left_to_hang_up() {
    let host = core(NOWHERE, |_| {});
    host.ui.store(true, std::sync::atomic::Ordering::Relaxed);
    let listener = host.rt.block_on(tokio::net::TcpListener::bind("127.0.0.1:0")).unwrap();
    let address = listener.local_addr().unwrap();
    let (to_server, _heard) = unbounded_channel();
    let serving = host.rt.spawn({
        let host = host.clone();
        async move {
            let (tcp, peer) = listener.accept().await.unwrap();
            crate::host::run_direct(host, to_server, tcp, peer).await;
        }
    });
    let soon = Duration::from_secs(10);
    host.rt.block_on(async {
        let (sink, stream) = transport::tcp_frames(tokio::net::TcpStream::connect(address).await.unwrap());
        let mut link = transport::handshake(sink, stream, &KeyPair::generate(), true, None).await.unwrap();
        let hello = Msg::Hello {
            kind: SessionKind::Control,
            name: "caller".into(),
            from_id: None,
            user: None,
            version: String::new(),
        };
        link.tx.send(&hello).await.unwrap();
        assert!(matches!(link.rx.recv().await, Ok(Some(Msg::Challenge { .. }))));
        link.tx.send(&Msg::Auth { proof: None, ask_approval: true }).await.unwrap();
        let session = tokio::time::timeout(soon, async {
            loop {
                if let Some(ask) = host.state.lock().unwrap().asks.first() {
                    break ask.session.clone();
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("never asked");
        host.answer(&session, false);
        let reason = match link.rx.recv().await {
            Ok(Some(Msg::AuthResult { ok: false, reason, .. })) => reason,
            other => panic!("{other:?}"),
        };
        assert_eq!(reason.as_deref(), Some("the other person didn't accept"));
        // Still open: the host doesn't close first.
        let more = tokio::time::timeout(Duration::from_millis(500), link.rx.recv()).await;
        assert!(more.is_err(), "the host closed under the reason: {more:?}");
        drop(link);
        // And is done once they have hung up.
        tokio::time::timeout(Duration::from_secs(3), serving).await.expect("still waiting").unwrap();
    });
}

/// Serves every call to `host` on this computer alone. Returns where to call,
/// and what hears each time the host is done with one.
fn serving(host: &CoreRef) -> (String, std::sync::mpsc::Receiver<()>) {
    let (to_server, mut heard) = unbounded_channel();
    host.rt.spawn(async move { while heard.recv().await.is_some() {} });
    serving_to(host, to_server)
}

/// `serving`, the host telling its server through `to_server`.
fn serving_to(host: &CoreRef, to_server: UnboundedSender<ToServer>) -> (String, std::sync::mpsc::Receiver<()>) {
    let listener = host.rt.block_on(tokio::net::TcpListener::bind("127.0.0.1:0")).unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let (done, finished) = std::sync::mpsc::channel();
    let serving = host.clone();
    host.rt.spawn(async move {
        while let Ok((tcp, peer)) = listener.accept().await {
            let (host, to_server, done) = (serving.clone(), to_server.clone(), done.clone());
            tokio::spawn(async move {
                crate::host::run_direct(host, to_server, tcp, peer).await;
                let _ = done.send(());
            });
        }
    });
    (address, finished)
}

/// What prints 100042, which isn't in what is typed.
const SUM: &str = if cfg!(windows) { "echo 100^042" } else { "echo 100\"\"042" };

/// Calls `host` for a terminal, as the engine does: nothing in it answers what
/// a terminal asks.
fn call_for_terminal(host: &CoreRef, address: &str) -> Handle {
    let password = host.state.lock().unwrap().otp.clone();
    let caller = core(NOWHERE, |_| {});
    let handle = crate::controller::start(caller, address.to_string(), password, SessionKind::Terminal, false, || {});
    heard_from(&handle, |e| matches!(e, Event::Connected { .. }).then_some(()));
    handle.to_host.send(Msg::TermSize { cols: 80, rows: 24 }).unwrap();
    handle
}

/// What `wanted` finds in a session's events, if it comes in time.
fn heard_from<T>(handle: &Handle, mut wanted: impl FnMut(Event) -> Option<T>) -> T {
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        let event = handle.events.recv_timeout(end.saturating_duration_since(Instant::now()));
        match event.expect("the session went quiet") {
            Event::Closed(why) => panic!("closed: {why}"),
            event => {
                if let Some(found) = wanted(event) {
                    return found;
                }
            }
        }
    }
}

/// Whoever opens a terminal may never say where its cursor is, and may leave at
/// once: the host is done with them and serves the next one.
#[test]
fn a_terminal_nobody_answers_leaves_the_host_serving() {
    let host = host_apart();
    let (address, done) = serving(&host);
    let first = call_for_terminal(&host, &address);
    // The shell is there.
    heard_from(&first, |e| matches!(e, Event::Term(_)).then_some(()));
    drop(first);
    done.recv_timeout(Duration::from_secs(10)).expect("the host never got done with them");

    let next = call_for_terminal(&host, &address);
    next.to_host.send(Msg::TermData(format!("{SUM}\rexit\r").into_bytes())).unwrap();
    let mut printed = Vec::new();
    let code = heard_from(&next, |e| match e {
        Event::Term(data) => {
            printed.extend(data);
            None
        }
        Event::TermExit { code, .. } => Some(code),
        _ => None,
    });
    let printed = String::from_utf8_lossy(&printed);
    assert!(printed.contains("100042"), "{printed:?}");
    assert!(!printed.contains("\x1b[6n"), "asked where its cursor is");
    assert_eq!(code, Some(0));
}

/// Turned off, the terminal ends once, with the reason: what the shell that
/// was killed has to say afterwards isn't passed on.
#[test]
fn a_terminal_turned_off_ends_once() {
    let host = host_apart();
    let (address, _done) = serving(&host);
    let caller = call_for_terminal(&host, &address);
    heard_from(&caller, |e| matches!(e, Event::Term(_)).then_some(()));
    let (session, mut perms) = {
        let state = host.state.lock().unwrap();
        let there = &state.incoming[0];
        let perms = *there.perms.lock().unwrap();
        (there.session.clone(), perms)
    };
    perms.terminal = false;
    host.set_perms(&session, perms);
    let why = heard_from(&caller, |e| match e {
        Event::TermExit { error, .. } => Some(error),
        _ => None,
    });
    assert!(why.is_some_and(|why| why.contains("turned the terminal off")));
    // The killed shell takes a moment to say it ended.
    let end = Instant::now() + Duration::from_secs(2);
    while let Ok(event) = caller.events.recv_timeout(end.saturating_duration_since(Instant::now())) {
        if let Event::TermExit { code, error } = event {
            panic!("the terminal ended twice: {code:?} {error:?}");
        }
    }
}

/// Calls `host` for its files.
fn call_for_files(host: &CoreRef, address: &str) -> Handle {
    let password = host.state.lock().unwrap().otp.clone();
    let caller = core(NOWHERE, |_| {});
    let handle = crate::controller::start(caller, address.to_string(), password, SessionKind::FileTransfer, false, || {});
    heard_from(&handle, |e| matches!(e, Event::Connected { .. }).then_some(()));
    handle
}

/// Two empty folders, one for each side of a transfer.
fn two_folders(test: &str) -> (PathBuf, PathBuf) {
    let root = std::env::temp_dir().join(format!("orbitdesk-{test}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (here, there) = (root.join("here"), root.join("there"));
    std::fs::create_dir_all(&here).unwrap();
    std::fs::create_dir_all(&there).unwrap();
    (here, there)
}

/// A file too big to have gone before something is done about it.
fn big(file: &Path) {
    std::fs::File::create(file).unwrap().set_len(64 << 20).unwrap();
}

/// The name a file has while it is on its way.
fn part_of(file: &Path) -> PathBuf {
    let mut name = file.file_name().unwrap().to_os_string();
    name.push(".orbitdesk-part");
    file.with_file_name(name)
}

/// Neither `file` nor a part of it is there.
fn nothing_of(file: &Path) -> bool {
    !file.exists() && !part_of(file).exists()
}

/// Waits until some of `file` has been written.
fn under_way(file: &Path) {
    let file = &part_of(file);
    let end = Instant::now() + Duration::from_secs(10);
    while !std::fs::metadata(file).is_ok_and(|m| m.len() > 0) {
        assert!(Instant::now() < end, "the transfer never started");
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// How transfer `xfer` ended.
fn outcome(handle: &Handle, xfer: u32) -> Option<String> {
    heard_from(handle, |e| match e {
        Event::Transfer { xfer: of, done: true, error, .. } if of == xfer => Some(error),
        _ => None,
    })
}

/// File transfer turned off stops what is under way, both ways, with the reason
/// and no part of a file, and it works again once given back.
#[test]
fn file_transfer_turned_off_stops_what_is_under_way() {
    let host = host_apart();
    let (address, _done) = serving(&host);
    let caller = call_for_files(&host, &address);
    let (here, there) = two_folders("off");
    big(&here.join("up"));
    big(&there.join("down"));
    let allow = |yes: bool| {
        let (session, mut perms) = {
            let state = host.state.lock().unwrap();
            let there = &state.incoming[0];
            let perms = *there.perms.lock().unwrap();
            (there.session.clone(), perms)
        };
        perms.file_transfer = yes;
        host.set_perms(&session, perms);
    };
    let send = |xfer, name: &str| {
        let remote_dir = there.to_string_lossy().into_owned();
        caller.files.send(FileCmd::Upload { xfer, local: here.join(name), remote_dir }).ok().unwrap();
    };
    let fetch = |xfer, name: &str| {
        let remote = there.join(name).to_string_lossy().into_owned();
        caller.files.send(FileCmd::Download { xfer, remote, local_dir: here.clone() }).ok().unwrap();
    };
    let refused = Some("file transfer isn't allowed in this session".to_string());

    send(1, "up");
    under_way(&there.join("up"));
    allow(false);
    assert_eq!(outcome(&caller, 1), refused, "the upload");
    assert!(nothing_of(&there.join("up")), "part of the upload was left there");

    allow(true);
    fetch(2, "down");
    under_way(&here.join("down"));
    allow(false);
    assert_eq!(outcome(&caller, 2), refused, "the download");
    assert!(nothing_of(&here.join("down")), "part of the download was left here");

    allow(true);
    std::fs::write(here.join("note"), b"there").unwrap();
    std::fs::write(there.join("reply"), b"here").unwrap();
    send(3, "note");
    assert_eq!(outcome(&caller, 3), None);
    fetch(4, "reply");
    assert_eq!(outcome(&caller, 4), None);
    assert_eq!(std::fs::read(there.join("note")).unwrap(), b"there");
    assert_eq!(std::fs::read(here.join("reply")).unwrap(), b"here");
    let _ = std::fs::remove_dir_all(here.parent().unwrap());
}

/// Disconnect while a file is on its way here: it is over at once, the other
/// side is told the session was closed, not that the network broke, and no part
/// of the file is kept.
#[test]
fn disconnect_during_an_upload_reads_as_a_disconnect() {
    let host = host_apart();
    let (address, done) = serving(&host);
    let caller = call_for_files(&host, &address);
    let (here, there) = two_folders("disconnect");
    big(&here.join("up"));
    let remote_dir = there.to_string_lossy().into_owned();
    caller.files.send(FileCmd::Upload { xfer: 1, local: here.join("up"), remote_dir }).ok().unwrap();
    under_way(&there.join("up"));
    host.state.lock().unwrap().incoming[0].disconnect();
    done.recv_timeout(Duration::from_secs(3)).expect("the session was still on here");
    assert!(nothing_of(&there.join("up")), "part of the upload was left there");
    let why = loop {
        if let Event::Closed(why) = caller.events.recv_timeout(Duration::from_secs(10)).expect("they never heard") {
            break why;
        }
    };
    assert_eq!(why, "session ended");
    let _ = std::fs::remove_dir_all(here.parent().unwrap());
}

/// `orbitdesk connect` to `host`, with its password.
fn command_line(host: &CoreRef, args: &[&str]) -> anyhow::Result<()> {
    let mut args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    args.extend(["--password".to_string(), host.state.lock().unwrap().otp.clone()]);
    let caller = core(&sign_in_server(), |_| {});
    let rt = caller.rt.clone();
    rt.block_on(crate::headless_connect(caller, &args))
}

#[test]
fn the_command_line_runs_a_terminal_to_its_end() {
    let host = host_apart();
    let (address, done) = serving(&host);
    command_line(&host, &[&address, "--terminal", SUM]).unwrap();
    done.recv_timeout(Duration::from_secs(10)).expect("the host never got done with it");
}

/// The words of an empty place stand in its middle.
#[test]
fn an_empty_place_says_so_in_its_middle() {
    let mut app = start(core(NOWHERE, |_| {}));
    for place in ["Sessions", "Files"] {
        go(&mut app, place);
        app.wait_for("empty-place").unwrap();
        app.settle();
        let panel = app.screen().layout("empty-place").unwrap().unwrap().bounds;
        let middle = f32::from(panel.origin.y) + f32::from(panel.size.height) / 2.0;
        assert!((middle - 360.0).abs() < 20.0, "{place}: {panel:?}");
    }
}

/// The dock doesn't end at its panels: their shadows would be cut off there.
#[test]
fn the_dock_leaves_room_for_the_panels_shadows() {
    let mut app = start(core(NOWHERE, |_| {}));
    app.settle();
    let right = |name: &str| {
        let bounds = app.screen().layout(name).unwrap().unwrap().bounds;
        f32::from(bounds.origin.x) + f32::from(bounds.size.width)
    };
    let room = right("dock") - right("control-panel");
    assert!(room >= 20.0, "{room}");
}

/// A display that sleeps sends no picture: a command that asked for none is
/// done all the same.
#[test]
fn the_command_line_lists_a_folder_though_no_picture_comes() {
    let host = host_apart();
    {
        let mut state = host.state.lock().unwrap();
        state.screen_asleep = true;
        // This computer's keys, clipboard and sound stay out of it.
        state.cfg.access_mode = crate::config::AccessMode::Custom;
        state.cfg.own_perms = orbitdesk_proto::msg::Permissions {
            input: false,
            clipboard: false,
            audio: false,
            ..crate::config::own_perms_default()
        };
    }
    let (address, done) = serving(&host);
    let began = Instant::now();
    command_line(&host, &[&address, "--ls", "."]).unwrap();
    assert!(began.elapsed() < Duration::from_secs(15), "it waited for a picture");
    done.recv_timeout(Duration::from_secs(10)).expect("the host never got done with it");
}

/// A recording or a snapshot no picture came for isn't there, and the command
/// says so instead of that it is done.
#[test]
fn the_command_line_says_when_no_picture_came_to_record_or_save() {
    // Away from this computer's videos.
    let folder = std::env::temp_dir().join(format!("orbitdesk-no-picture-{}", std::process::id()));
    std::env::set_var("ORBITDESK_RECORDINGS_DIR", &folder);
    let host = host_apart();
    {
        let mut state = host.state.lock().unwrap();
        state.screen_asleep = true;
        // This computer's keys, clipboard and sound stay out of it.
        state.cfg.access_mode = crate::config::AccessMode::Custom;
        state.cfg.own_perms = orbitdesk_proto::msg::Permissions {
            input: false,
            clipboard: false,
            audio: false,
            ..crate::config::own_perms_default()
        };
    }
    let (address, _done) = serving(&host);

    let ran = command_line(&host, &[&address, "--record"]);
    let why = ran.expect_err("nothing was recorded and the command didn't fail").to_string();
    assert!(why.contains("nothing was recorded") && why.contains("no picture"), "{why}");
    let left: Vec<_> = std::fs::read_dir(&folder).map(|d| d.flatten().map(|e| e.path()).collect()).unwrap_or_default();
    assert!(left.is_empty(), "{left:?}");

    let shot = folder.join("shot.png");
    let ran = command_line(&host, &[&address, "--snapshot", &shot.display().to_string()]);
    let why = ran.expect_err("nothing was saved and the command didn't fail").to_string();
    assert!(why.contains("no snapshot was saved") && why.contains("no picture"), "{why}");
    assert!(!shot.exists());
    let _ = std::fs::remove_dir_all(&folder);
}

/// "View camera" with a camera that shows nothing doesn't leave the visitor at
/// a black window; one that is slow to start comes through.
#[test]
fn a_camera_without_a_picture_is_said_and_a_slow_one_comes_through() {
    const SAID: &str = "text:The camera there gives no picture";
    let host = host_apart();
    let (address, done) = serving(&host);
    let view = || {
        // A one-time password is good for one session.
        let password = host.state.lock().unwrap().otp.clone();
        let mut app = start(core(NOWHERE, |_| {}));
        app.type_text("remote-id", &address).unwrap();
        app.press("label:More ways to connect >> nth=0").unwrap();
        app.press("role:menu >> text:View camera").unwrap();
        app.wait_for("secret").unwrap();
        app.type_text("secret", &password).unwrap();
        app.press_key("Enter").unwrap();
        app.wait_for_gone("secret", GONE).unwrap();
        app
    };
    let mut app = view();
    app.wait_until("it is said", Duration::from_secs(20), |s| s.layout(SAID).ok().flatten().is_some()).unwrap();
    done.recv_timeout(Duration::from_secs(10)).expect("the host kept the session");

    host.state.lock().unwrap().camera_after = Some(Duration::from_secs(1));
    let mut app = view();
    std::thread::sleep(crate::camera::FIRST_PICTURE + Duration::from_secs(1));
    app.settle();
    assert!(app.screen().layout(SAID).unwrap().is_none());
    assert_eq!(host.state.lock().unwrap().incoming.len(), 1, "a slow camera's session was closed");
}

/// A transfer that didn't happen is a failure to whoever scripted it. (A
/// terminal session is refused files, so none of this screen is shared.)
#[test]
fn a_failed_transfer_fails_the_command_line() {
    let host = host_apart();
    let (address, _done) = serving(&host);
    let into = std::env::temp_dir().display().to_string();
    let ran = command_line(&host, &[&address, "--terminal", "exit", "--get", "nothing", "--into", &into]);
    let why = ran.expect_err("the transfer failed and the command didn't").to_string();
    assert!(why.contains("transfer"), "{why}");
}

/// So is a folder that isn't listed, here for a session refused files.
#[test]
fn a_folder_not_listed_fails_the_command_line() {
    let host = host_apart();
    let (address, _done) = serving(&host);
    let ran = command_line(&host, &[&address, "--terminal", "exit", "--ls", "."]);
    let why = ran.expect_err("nothing was listed and the command didn't fail").to_string();
    assert!(why.contains("listed"), "{why}");
}

/// A host that hands this computer's screen, keys, clipboard and sound to
/// nobody, with a visitor on the line.
fn visited(kind: SessionKind) -> (CoreRef, std::sync::mpsc::Receiver<()>, CoreRef, Handle) {
    visited_by(kind, |_, address| address)
}

/// `visited`, calling the address `way` makes of the host's.
fn visited_by(kind: SessionKind, way: impl FnOnce(&CoreRef, String) -> String) -> (CoreRef, std::sync::mpsc::Receiver<()>, CoreRef, Handle) {
    let host = host_apart();
    {
        let mut state = host.state.lock().unwrap();
        state.cfg.access_mode = crate::config::AccessMode::Custom;
        state.cfg.own_perms = orbitdesk_proto::msg::Permissions {
            input: false,
            clipboard: false,
            audio: false,
            ..crate::config::own_perms_default()
        };
    }
    let (address, done) = serving(&host);
    let address = way(&host, address);
    let password = host.state.lock().unwrap().otp.clone();
    let visitor = visitor_apart();
    let handle = crate::controller::start(visitor.clone(), address, password, kind, false, || {});
    heard_from(&handle, |e| matches!(e, Event::Connected { .. }).then_some(()));
    (host, done, visitor, handle)
}

/// Stops everything of `visitor` until what is returned is dropped.
fn hang(visitor: &CoreRef) -> std::sync::mpsc::Sender<()> {
    let (wake, hung) = std::sync::mpsc::channel::<()>();
    let (is, was) = std::sync::mpsc::channel();
    visitor.rt.spawn(async move {
        let _ = is.send(());
        let _ = hung.recv_timeout(Duration::from_secs(60));
    });
    was.recv().unwrap();
    wake
}

/// A way to `address` that passes `room` bytes on from there and then stops
/// reading, with little room of its own, until it is sent the word: whoever
/// is there is stuck, however much a computer's sockets would take. Says when
/// it has stopped.
fn narrow_way(rt: tokio::runtime::Handle, address: String, room: usize) -> (String, std::sync::mpsc::Receiver<()>, std::sync::mpsc::Sender<()>) {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let here = listener.local_addr().unwrap().to_string();
    let (stopped, has_stopped) = std::sync::mpsc::channel();
    let (go_on, word) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let (mut near, _) = listener.accept().unwrap();
        let far = rt.block_on(async {
            let socket = tokio::net::TcpSocket::new_v4()?;
            socket.set_recv_buffer_size(64 << 10)?;
            socket.connect(address.parse().unwrap()).await?.into_std()
        });
        let mut far = far.unwrap();
        far.set_nonblocking(false).unwrap();
        let (mut from, mut to) = (near.try_clone().unwrap(), far.try_clone().unwrap());
        std::thread::spawn(move || std::io::copy(&mut from, &mut to));
        let mut buf = [0u8; 16 << 10];
        let mut passed = 0;
        let mut waited = false;
        loop {
            if passed >= room && !waited {
                let _ = stopped.send(());
                let _ = word.recv_timeout(Duration::from_secs(60));
                waited = true;
            }
            match far.read(&mut buf) {
                Ok(n) if n > 0 && near.write_all(&buf[..n]).is_ok() => passed += n,
                _ => break,
            }
        }
        let _ = near.shutdown(std::net::Shutdown::Both);
    });
    (here, has_stopped, go_on)
}

/// One who stops reading in the middle of a download is still disconnected at
/// once, and the link to them doesn't stay for as long as they hang.
#[test]
fn the_host_disconnects_one_who_hangs_in_a_download() {
    let folder = std::env::temp_dir().join(format!("orbitdesk-hung-download-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let big = folder.join("big");
    std::fs::File::create(&big).unwrap().set_len(64 << 20).unwrap();
    // 4 MB of the 64 get through, and the rest has nowhere to go.
    let mut way = None;
    let (host, done, _visitor, handle) = visited_by(SessionKind::FileTransfer, |host, address| {
        let (address, stopped, go_on) = narrow_way(host.rt.clone(), address, 4 << 20);
        way = Some((stopped, go_on));
        address
    });
    let (stopped, go_on) = way.unwrap();
    let local_dir = folder.join("there");
    std::fs::create_dir_all(&local_dir).unwrap();
    handle.files.send(FileCmd::Download { xfer: 1, remote: big.display().to_string(), local_dir }).ok().unwrap();
    stopped.recv_timeout(Duration::from_secs(20)).expect("the download never got under way");
    // What little room there is fills up.
    std::thread::sleep(Duration::from_secs(1));

    host.state.lock().unwrap().incoming[0].disconnect();
    done.recv_timeout(Duration::from_secs(5)).expect("Disconnect did nothing");
    assert!(host.state.lock().unwrap().incoming.is_empty());

    // Reading again, they find the link gone. Whether the goodbye is still in
    // it depends on how much this machine's sockets took; that it isn't waited
    // for beyond its time is tested on a link of a known size, in host.rs.
    go_on.send(()).unwrap();
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        let event = handle.events.recv_timeout(end.saturating_duration_since(Instant::now()));
        if let Event::Closed(_) = event.expect("the link is still up") {
            break;
        }
    }
    let _ = std::fs::remove_dir_all(&folder);
}

/// A call or a message from one who isn't in front is brought there, as a
/// request is, unless that would take the card from someone writing in it:
/// then their tab has a dot.
#[test]
fn a_call_or_a_message_comes_to_the_front() {
    let core = core(NOWHERE, |_| {});
    let all = orbitdesk_proto::msg::Permissions::ALL;
    let _first = visiting(&core, "a", "Alice (111 111 111)", all);
    let _second = visiting(&core, "b", "Bob (222 222 222)", all);
    let mut app = start(core.clone());
    go(&mut app, "Incoming");
    // The same people are in the small window too: look at the page.
    let page = |what: &str| format!("id:incoming-page >> {what}");
    app.wait_for(&page("text:111 111 111")).unwrap();
    app.wait_for_gone(&page("id:tab-dot"), GONE).unwrap();
    let with = |session: &str, change: &dyn Fn(&mut crate::core::Incoming)| {
        change(core.state.lock().unwrap().incoming.iter_mut().find(|i| i.session == session).unwrap());
        core.changed();
    };
    let says = |words: &'static str| move |i: &mut crate::core::Incoming| i.chat.push(crate::core::ChatLine { mine: false, text: words.into() });
    // Bob calls: his card comes to the front, with the question.
    with("b", &|i| i.call = crate::core::Call::Ringing);
    app.wait_for(&page("text:222 222 222")).unwrap();
    app.wait_for(&page("text:Wants a voice call")).unwrap();
    // Writing to Bob, Alice's message leaves Bob's card where it is.
    app.type_text(&page("id:reply"), "one moment").unwrap();
    with("a", &says("hello from Alice"));
    app.wait_for(&page("id:tab-dot")).unwrap();
    app.settle();
    app.wait_for_gone(&page("text:hello from Alice"), GONE).unwrap();
    // Looked at, it is read; and the next from Bob comes forward by itself.
    app.press(&page("text:Alice")).unwrap();
    app.wait_for(&page("text:hello from Alice")).unwrap();
    with("b", &says("hello from Bob"));
    app.wait_for(&page("text:hello from Bob")).unwrap();
}

/// While anybody's voice is played here, no visitor is sent this computer's
/// sound; one who is killed in the middle of a call stops counting.
#[test]
fn a_call_holds_the_computer_s_sound_until_it_ends() {
    let host = host_apart();
    {
        let mut state = host.state.lock().unwrap();
        state.sound_hangs = true;
        state.cfg.access_mode = crate::config::AccessMode::Custom;
        state.cfg.own_perms = orbitdesk_proto::msg::Permissions { input: false, clipboard: false, ..crate::config::own_perms_default() };
    }
    host.ui.store(true, std::sync::atomic::Ordering::Relaxed);
    let (address, _done) = serving(&host);
    let password = host.state.lock().unwrap().otp.clone();
    let until = |what: &str, done: &dyn Fn() -> bool| {
        let end = Instant::now() + Duration::from_secs(10);
        while !done() {
            assert!(Instant::now() < end, "never {what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    // A visitor on a runtime of its own, in a call the person here answered.
    let call = || {
        let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().unwrap();
        let visitor = core_on(rt.handle().clone(), NOWHERE, |_| {});
        visitor.state.lock().unwrap().sound_hangs = true;
        let handle = crate::controller::start(visitor, address.clone(), password.clone(), SessionKind::Control, false, || {});
        heard_from(&handle, |e| matches!(e, Event::Connected { .. }).then_some(()));
        handle.to_host.send(Msg::VoiceCall(true)).unwrap();
        let ringing = || host.state.lock().unwrap().incoming.iter().find(|i| i.call == Call::Ringing).map(|i| i.session.clone());
        until("ringing", &|| ringing().is_some());
        host.incoming_call(&ringing().unwrap(), true);
        // Told why it is silent.
        heard_from(&handle, |e| matches!(e, Event::Voice { on: true, quiet: true, .. }).then_some(()));
        (rt, handle)
    };
    assert!(!host.voices.heard());
    let (one, _one) = call();
    let (other, _other) = call();
    assert!(host.voices.heard());
    one.shutdown_background();
    until("one gone", &|| host.state.lock().unwrap().incoming.len() == 1);
    std::thread::sleep(Duration::from_millis(500));
    assert!(host.voices.heard(), "the other is still talking");
    other.shutdown_background();
    until("quiet", &|| !host.voices.heard());
}

/// A sound system that doesn't answer, here or there, holds up nothing else in
/// a session: the sound joins when it can, or says that it can't.
#[test]
fn a_session_goes_on_while_its_sound_starts() {
    let host = host_apart();
    {
        let mut state = host.state.lock().unwrap();
        state.sound_hangs = true;
        state.cfg.access_mode = crate::config::AccessMode::Custom;
        state.cfg.own_perms = orbitdesk_proto::msg::Permissions { input: false, clipboard: false, ..crate::config::own_perms_default() };
    }
    let (address, _done) = serving(&host);
    let password = host.state.lock().unwrap().otp.clone();
    let visitor = visitor_apart();
    visitor.state.lock().unwrap().sound_hangs = true;
    let handle = crate::controller::start(visitor, address, password, SessionKind::View, false, || {});
    heard_from(&handle, |e| matches!(e, Event::Connected { .. }).then_some(()));
    // Word of what the person there does gets through, there and back, while
    // both sound systems are still being waited for.
    let session = host.state.lock().unwrap().incoming[0].session.clone();
    let since = Instant::now();
    host.set_perms(&session, orbitdesk_proto::msg::Permissions { recording: false, ..orbitdesk_proto::msg::Permissions::ALL });
    heard_from(&handle, |e| matches!(e, Event::Perms(p) if !p.recording).then_some(()));
    assert!(since.elapsed() < Duration::from_secs(3), "waited for the sound: {:?}", since.elapsed());
    // And both say so when it comes to that.
    heard_from(&handle, |e| matches!(e, Event::Sound { on: false, error: Some(_) }).then_some(()));
}

/// Nor does a permission taken back wait for them to read.
#[test]
fn a_permission_taken_back_works_though_the_visitor_hangs() {
    use std::io::{Read, Write};
    let (host, _done, visitor, handle) = visited(SessionKind::Tunnel);
    let target = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = target.local_addr().unwrap().port();
    let forward = crate::tunnel::Forward { local_port: 0, host: "127.0.0.1".into(), port };
    handle.tunnels.send(crate::controller::TunnelCmd::Add(forward)).ok().unwrap();
    let local = heard_from(&handle, |e| match e {
        Event::Forward { bound, .. } => bound,
        _ => None,
    });
    let _through = std::net::TcpStream::connect(("127.0.0.1", local)).unwrap();
    let (mut far, _) = target.accept().unwrap();
    std::thread::sleep(Duration::from_millis(300));
    let wake = hang(&visitor);
    // What the tunnel leads to talks until nothing more is taken.
    let mut talk = far.try_clone().unwrap();
    std::thread::spawn(move || while talk.write_all(&[7; 64 * 1024]).is_ok() {});
    std::thread::sleep(Duration::from_secs(1));

    let session = host.state.lock().unwrap().incoming[0].session.clone();
    host.set_perms(&session, orbitdesk_proto::msg::Permissions { tunnel: false, ..orbitdesk_proto::msg::Permissions::ALL });
    far.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    match far.read(&mut [0]) {
        Ok(0) => {}
        Err(e) if !matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
        other => panic!("the tunnel stayed open: {other:?}"),
    }
    drop(wake);
}

/// A window that can't be drawn any more (the display adapter went and came
/// back) gives way to a new one showing the same; when a few new ones can't be
/// drawn either, the program starts again.
#[test]
fn a_window_that_cannot_be_drawn_is_replaced() {
    let core = core(NOWHERE, |_| {});
    let mut app = start(core.clone());
    go(&mut app, "Settings");
    app.press("text:Security").unwrap();
    app.wait_for("text:Full access").unwrap();
    let stuck = |app: &mut Headless| {
        core.state.lock().unwrap().window_stuck = true;
        app.wait(Duration::from_millis(1500)).unwrap();
        app.settle();
    };
    for made in 1..=3 {
        stuck(&mut app);
        assert_eq!(app.window_ids().unwrap(), [format!("main-again{made}")]);
        // Still in Settings.
        app.wait_for("text:Security").unwrap();
        assert!(!core.state.lock().unwrap().restarted);
    }
    stuck(&mut app);
    assert!(core.state.lock().unwrap().restarted, "new windows that didn't help didn't start it again");
}

/// The app's own terminal, from the Home page to the shell's prompt and back.
#[test]
fn the_app_s_terminal_reaches_the_shell() {
    let host = host_apart();
    let (address, _done) = serving(&host);
    let password = host.state.lock().unwrap().otp.clone();
    let mut app = start(core(NOWHERE, |_| {}));
    app.type_text("remote-id", &address).unwrap();
    app.press("label:More ways to connect >> nth=0").unwrap();
    app.press("role:menu >> text:Terminal").unwrap();
    app.wait_for("secret").unwrap();
    app.type_text("secret", &password).unwrap();
    app.press_key("Enter").unwrap();
    app.wait_for_gone("secret", GONE).unwrap();
    app.wait_for("terminal").unwrap();
    // Waits until this many lines of the terminal are prompts. The driver types
    // no text into a view of its own, so Enter is what goes to the shell here.
    let prompts = |app: &mut Headless, wanted: usize| {
        let prompt = if cfg!(windows) { '>' } else { '$' };
        let end = Instant::now() + Duration::from_secs(20);
        loop {
            app.settle();
            let texts = app.screen().texts().join("\n");
            if texts.lines().filter(|line| line.trim_end().ends_with(prompt)).count() >= wanted {
                return;
            }
            assert!(Instant::now() < end, "never {wanted} prompts:\n{texts}");
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    // The shell has started, and hears what is pressed.
    prompts(&mut app, 1);
    app.press_key("Enter").unwrap();
    prompts(&mut app, 2);
}

/// Reconnect tries the password of before; when the other computer has changed
/// it, the box asks for it without calling anything wrong.
#[test]
fn reconnect_asks_plainly_when_the_old_password_no_longer_works() {
    let host = host_apart();
    let (address, _done) = serving(&host);
    let password = host.state.lock().unwrap().otp.clone();
    let mut app = start(core(NOWHERE, |_| {}));
    app.type_text("remote-id", &address).unwrap();
    app.press("label:More ways to connect >> nth=0").unwrap();
    app.press("role:menu >> text:Terminal").unwrap();
    app.wait_for("secret").unwrap();
    app.type_text("secret", &password).unwrap();
    app.press_key("Enter").unwrap();
    app.wait_for_gone("secret", GONE).unwrap();
    app.wait_for("terminal").unwrap();
    host.new_otp();
    // The host lists the session a moment after it says it is in.
    let end = Instant::now() + Duration::from_secs(10);
    let there = loop {
        let there = host.state.lock().unwrap().incoming.first().map(|i| i.cancel.clone());
        if let Some(there) = there {
            break there;
        }
        assert!(Instant::now() < end, "the session was never listed");
        std::thread::sleep(Duration::from_millis(20));
    };
    there.notify_one();
    app.wait_for("text:Reconnect").unwrap();
    app.press("text:Reconnect").unwrap();
    app.wait_for("secret").unwrap();
    app.settle();
    let texts = app.screen().texts().join("\n");
    assert!(!texts.contains("Wrong password"), "{texts}");
}

/// What Home says under the ID is true of the passwords this computer takes.
#[test]
fn home_says_how_a_visitor_gets_in() {
    let permanent = |c: &mut Config| c.set_permanent(Some("a permanent one"));
    let says = |set: &dyn Fn(&mut Config), words: &str| {
        let app = &mut start(core(NOWHERE, set));
        app.wait_for(&format!("text:{words}")).unwrap();
    };
    says(&|_| {}, "Your desktop can be accessed with this ID and password.");
    says(&|c| c.accept = Accept::Click, "Each connection to this ID has to be accepted here.");
    says(
        &|c| {
            c.verify = Verify::Permanent;
            permanent(c);
        },
        "Your desktop can be accessed with this ID and your permanent password.",
    );
    says(&|c| c.verify = Verify::Permanent, "Each connection to this ID has to be accepted here.");
    // Set but not taken, a permanent password isn't spoken of.
    let set = "A permanent password is set";
    says(&|c| permanent(c), set);
    let app = &mut start(core(NOWHERE, |c| {
        permanent(c);
        c.accept = Accept::Click;
    }));
    app.wait_for("text:Each connection to this ID has to be accepted here.").unwrap();
    assert!(app.screen().layout(&format!("text:{set}")).unwrap().is_none(), "no password is taken here");
    says(
        &|c| {
            c.managed.otp_length = Some(0);
            c.accept = Accept::Password;
        },
        "Nobody can connect right now, as no password is accepted.",
    );
}

/// A device trusted while the page is open has the days it was given.
#[test]
fn a_device_trusted_while_the_page_is_open_shows_no_day_too_many() {
    let engine = core(NOWHERE, |c| c.two_factor = Some(orbitdesk_proto::totp::new_totp_secret()));
    let mut app = start(engine.clone());
    go(&mut app, "Settings");
    go(&mut app, "Security");
    app.wait_for("text:No trusted devices.").unwrap();
    std::thread::sleep(Duration::from_millis(1100));
    engine.update_cfg(|c| c.trust(&[1], "Laptop", None, crate::recording::now_unix()));
    engine.changed();
    app.wait_for("text:Laptop").unwrap();
    app.wait_for("text:90 days left").unwrap();
}

#[test]
fn one_time_passwords_an_organization_turned_off_cannot_be_made() {
    let engine = core(NOWHERE, |c| c.managed.otp_length = Some(0));
    let mut app = start(engine.clone());
    go(&mut app, "Settings");
    go(&mut app, "Security");
    app.wait_for("text:Your organization turned one-time passwords off for this computer.").unwrap();
    for control in ["make-otp", "label:Numbers only"] {
        assert!(!app.screen().enabled(control).unwrap(), "{control}");
    }
}

/// Without a graphics card the plate is not started: Home is the list, and
/// Settings says why without changing what was chosen.
#[test]
fn without_a_graphics_card_home_is_the_list() {
    let core = core(NOWHERE, |_| {});
    let _ = core.graphics.set(crate::graphics::Graphics::Nothing);
    let mut app = start(core.clone());
    app.settle();
    assert!(app.screen().layout("label:en-US.home.orbit").unwrap().is_none(), "a way to the plate");
    go(&mut app, "Settings");
    app.wait_for("scene-no-card").unwrap();
    assert!(app.press("text:Still").is_err(), "the plate can still be asked for");
    assert_eq!(core.cfg().scene, crate::config::SceneMode::Full, "the saved choice changed");
}

/// A display plugged in or out over there reaches the visitor's menu.
#[test]
fn the_visitor_hears_when_the_hosts_displays_change() {
    use orbitdesk_proto::msg::DisplayInfo;
    let display = |index: u8, width: u32| DisplayInfo { index, name: format!("display {index}"), width, height: 1080, primary: index == 0 };
    let host = host_apart();
    {
        let mut state = host.state.lock().unwrap();
        // Nothing of this computer's screen, keys, clipboard or sound.
        state.screen_asleep = true;
        state.screens = Some(vec![display(0, 1920), display(1, 2560)]);
        state.cfg.access_mode = crate::config::AccessMode::Custom;
        state.cfg.own_perms = orbitdesk_proto::msg::Permissions {
            input: false,
            clipboard: false,
            audio: false,
            ..crate::config::own_perms_default()
        };
    }
    let (address, _done) = serving(&host);
    let password = host.state.lock().unwrap().otp.clone();
    let handle = crate::controller::start(visitor_apart(), address, password, SessionKind::View, false, || {});
    let listed = heard_from(&handle, |e| match e {
        Event::Connected { displays, .. } => Some(displays),
        _ => None,
    });
    assert_eq!(listed, [display(0, 1920), display(1, 2560)]);
    host.state.lock().unwrap().screens = Some(vec![display(0, 1280)]);
    let now = heard_from(&handle, |e| match e {
        Event::Displays(displays) => Some(displays),
        _ => None,
    });
    assert_eq!(now, [display(0, 1280)]);
}

// ---- "Lock the computer when the session ends" ------------------------------
// A test never locks the computer it runs on: what is counted is the line each
// lock leaves in the log.

/// A host with none of this computer's screen, keys, clipboard, sound or
/// printer for anyone, and leave to lock it.
fn lockable(host: &CoreRef) {
    let mut state = host.state.lock().unwrap();
    state.screen_asleep = true;
    state.cfg.access_mode = crate::config::AccessMode::Custom;
    state.cfg.own_perms = orbitdesk_proto::msg::Permissions {
        input: false,
        clipboard: false,
        audio: false,
        privacy: false,
        block_input: false,
        printer: false,
        ..crate::config::own_perms_default()
    };
}

/// A lockable host being served: where to call, each time it is done with a
/// session, and what it tells its server.
struct Lockable {
    host: CoreRef,
    address: String,
    done: std::sync::mpsc::Receiver<()>,
    heard: UnboundedReceiver<ToServer>,
}

impl Lockable {
    fn new() -> Self {
        let host = host_apart();
        lockable(&host);
        let (to_server, heard) = unbounded_channel();
        let (address, done) = serving_to(&host, to_server);
        Lockable { host, address, done, heard }
    }

    /// A session of `visitor`'s, connected.
    fn call(&self, visitor: &CoreRef, kind: SessionKind) -> Handle {
        self.call_at(&self.address, visitor, kind)
    }

    fn call_at(&self, address: &str, visitor: &CoreRef, kind: SessionKind) -> Handle {
        let password = self.host.state.lock().unwrap().otp.clone();
        let handle = crate::controller::start(visitor.clone(), address.to_string(), password, kind, false, || {});
        let info = heard_from(&handle, |e| match e {
            Event::Connected { info, .. } => Some(info),
            _ => None,
        });
        assert!(info.unwrap().version.ends_with(LOCKS_AT_END), "a new host says it takes the wish");
        handle
    }

    /// Waits until the host is done with one session.
    fn over(&self) {
        self.done.recv_timeout(Duration::from_secs(30)).expect("the session never ended");
    }

    /// How often the computer was locked since this was last asked.
    fn locks(&mut self) -> usize {
        std::iter::from_fn(|| self.heard.try_recv().ok()).filter(is_lock).count()
    }

    /// Waits until the host has the wish of `sessions` of its sessions.
    fn wished(&self, sessions: usize) {
        until("the host never heard of the wish", || self.host.state.lock().unwrap().incoming.iter().filter(|i| i.lock_at_end).count() == sessions);
    }

    /// Takes `session`'s permissions away as the person at the host would.
    fn take_back(&self, change: impl FnOnce(&mut orbitdesk_proto::msg::Permissions)) {
        let (session, mut perms) = {
            let state = self.host.state.lock().unwrap();
            let there = &state.incoming[0];
            let perms = *there.perms.lock().unwrap();
            (there.session.clone(), perms)
        };
        change(&mut perms);
        self.host.set_perms(&session, perms);
    }
}

fn is_lock(m: &ToServer) -> bool {
    matches!(m, ToServer::Audit(AuditEvent::Action { action, error: None, .. }) if action == "lock")
}

fn until(or: &str, mut done: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(20);
    while !done() {
        assert!(Instant::now() < end, "{or}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn say(handle: &Handle, m: Msg) {
    handle.to_host.send(m).unwrap();
}

/// A way to `address` that is cut, both ways and with no goodbye, when what is
/// returned is called: a program that is killed, a network that drops.
fn cuttable(address: String) -> (String, impl FnOnce()) {
    use std::net::{Shutdown, TcpListener, TcpStream};
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let here = listener.local_addr().unwrap().to_string();
    let (ends, is) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let (near, _) = listener.accept().unwrap();
        let far = TcpStream::connect(address).unwrap();
        ends.send((near.try_clone().unwrap(), far.try_clone().unwrap())).unwrap();
        let (mut near_in, mut far_out) = (near.try_clone().unwrap(), far.try_clone().unwrap());
        std::thread::spawn(move || std::io::copy(&mut near_in, &mut far_out));
        let (mut far_in, mut near_out) = (far, near);
        let _ = std::io::copy(&mut far_in, &mut near_out);
    });
    let cut = move || {
        let (near, far) = is.recv_timeout(Duration::from_secs(10)).unwrap();
        let _ = near.shutdown(Shutdown::Both);
        let _ = far.shutdown(Shutdown::Both);
    };
    (here, cut)
}

/// However the session of a visitor who asked for it ends, the computer is
/// locked, once: hung up, cut off, ended by the person there.
#[test]
fn a_computer_is_locked_once_however_the_session_ends() {
    let visitor = visitor_apart();

    // Hung up.
    let mut there = Lockable::new();
    let call = there.call(&visitor, SessionKind::Control);
    say(&call, Msg::LockAtEnd(true));
    say(&call, Msg::Bye("closed".into()));
    there.over();
    assert_eq!(there.locks(), 1, "hung up");

    // The program is gone, or the network: no goodbye.
    let (way, cut) = cuttable(there.address.clone());
    let call = there.call_at(&way, &visitor, SessionKind::Control);
    say(&call, Msg::LockAtEnd(true));
    there.wished(1);
    cut();
    there.over();
    assert_eq!(there.locks(), 1, "cut off");

    // Ended by the person at the computer, or by the server's admin.
    let call = there.call(&visitor, SessionKind::Control);
    say(&call, Msg::LockAtEnd(true));
    there.wished(1);
    there.host.state.lock().unwrap().incoming[0].disconnect();
    there.over();
    assert_eq!(there.locks(), 1, "disconnected there");
    drop(call);
}

/// A visitor whose program hangs, on a link that tells nobody: the host gives
/// it up and locks. One that asked for no lock stays as long as the link does.
#[test]
fn a_visitor_that_goes_silent_is_given_up_when_it_asked_for_a_lock() {
    let mut there = Lockable::new();
    let visitor = visitor_apart();
    let call = there.call(&visitor, SessionKind::Control);
    say(&call, Msg::LockAtEnd(true));
    there.wished(1);
    let _hung = hang(&visitor);
    there.over();
    assert_eq!(there.locks(), 1);

    let other = visitor_apart();
    let _call = there.call(&other, SessionKind::Control);
    let _hung = hang(&other);
    assert!(there.done.recv_timeout(Duration::from_secs(8)).is_err(), "given up with nothing owed");
}

/// 0.1.2 asks for the lock as it hangs up, and never again: it is done once,
/// and has its line in the log. Nothing is locked for one that doesn't ask.
#[test]
fn an_older_visitor_is_locked_when_it_asks_and_only_then() {
    let mut there = Lockable::new();
    let visitor = visitor_apart();
    for _ in 0..5 {
        let call = there.call(&visitor, SessionKind::Control);
        say(&call, Msg::Action(RemoteAction::LockScreen));
        say(&call, Msg::Bye("closed".into()));
        there.over();
        assert_eq!(there.locks(), 1, "asked for at hang-up");
    }
    let call = there.call(&visitor, SessionKind::Control);
    say(&call, Msg::Bye("closed".into()));
    there.over();
    assert_eq!(there.locks(), 0, "not asked for");
}

/// Switched off again, never switched on, or not a control session: no lock.
#[test]
fn a_computer_is_not_locked_unless_the_wish_stands() {
    let mut there = Lockable::new();
    let visitor = visitor_apart();
    let call = there.call(&visitor, SessionKind::Control);
    say(&call, Msg::LockAtEnd(true));
    say(&call, Msg::LockAtEnd(false));
    say(&call, Msg::Bye("closed".into()));
    there.over();
    assert_eq!(there.locks(), 0, "switched off again");

    let call = there.call(&visitor, SessionKind::View);
    say(&call, Msg::LockAtEnd(true));
    say(&call, Msg::Bye("closed".into()));
    there.over();
    assert_eq!(there.locks(), 0, "a session that only looks");
}

/// What the session may do when it ends is what counts.
#[test]
fn a_computer_is_not_locked_without_leave_at_the_end() {
    let mut there = Lockable::new();
    let call = there.call(&visitor_apart(), SessionKind::Control);
    say(&call, Msg::LockAtEnd(true));
    there.wished(1);
    there.take_back(|p| p.actions = false);
    say(&call, Msg::Bye("closed".into()));
    there.over();
    assert_eq!(there.locks(), 0);
}

/// A second window of the same visitor keeps the computer open until it ends
/// too; somebody else's session doesn't.
#[test]
fn the_last_of_a_visitors_sessions_locks() {
    let mut there = Lockable::new();
    let (visitor, other) = (visitor_apart(), visitor_apart());
    let first = there.call(&visitor, SessionKind::Control);
    let second = there.call(&visitor, SessionKind::Control);
    let _stranger = there.call(&other, SessionKind::Control);
    say(&first, Msg::LockAtEnd(true));
    there.wished(1);
    say(&first, Msg::Bye("closed".into()));
    there.over();
    assert_eq!(there.locks(), 0, "the other window is still there");
    there.wished(1);
    say(&second, Msg::Bye("closed".into()));
    there.over();
    assert_eq!(there.locks(), 1);
}

/// Told to restart, the computer is not locked when the link goes for that: the
/// visitor is on the way back. Hanging up after it is an end as any other.
#[test]
fn a_session_that_is_only_reconnecting_does_not_lock() {
    let mut there = Lockable::new();
    let visitor = visitor_apart();
    for (goodbye, locked) in [(false, 0), (true, 1)] {
        let (way, cut) = cuttable(there.address.clone());
        let call = there.call_at(&way, &visitor, SessionKind::Control);
        say(&call, Msg::LockAtEnd(true));
        there.wished(1);
        // As the host has it once a visitor had it restart. Nothing here asks
        // for a restart: a test is no place for one.
        there.host.state.lock().unwrap().restarting = Some(Instant::now());
        if goodbye {
            say(&call, Msg::Bye("closed".into()));
        } else {
            cut();
        }
        there.over();
        assert_eq!(there.locks(), locked, "goodbye: {goodbye}");
    }
}

/// The program quits with such a session under way: it waits until the
/// computer is locked and the server has the line.
#[test]
fn a_program_that_quits_locks_first_and_the_server_hears_of_it() {
    let (said, mut server_heard) = unbounded_channel();
    let server = sign_in_server_telling(said);
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    let host = core_on(Box::leak(Box::new(runtime)).handle().clone(), &server, |_| {});
    lockable(&host);
    until("never got to the server", || host.to_server.lock().unwrap().is_some());
    let to_server = host.to_server.lock().unwrap().clone().unwrap();
    let (address, done) = serving_to(&host, to_server);

    // Nothing owed: quitting ends nothing and waits for nothing.
    let password = host.state.lock().unwrap().otp.clone();
    let call = crate::controller::start(visitor_apart(), address, password, SessionKind::Control, false, || {});
    heard_from(&call, |e| matches!(e, Event::Connected { .. }).then_some(()));
    host.end_for_quit_blocking();
    assert_eq!(host.state.lock().unwrap().incoming.len(), 1);

    say(&call, Msg::LockAtEnd(true));
    until("the host never heard of the wish", || host.state.lock().unwrap().incoming[0].lock_at_end);
    let began = Instant::now();
    host.end_for_quit_blocking();
    assert!(began.elapsed() < Duration::from_secs(10), "{:?}", began.elapsed());
    // All there already, with no more waiting.
    let heard: Vec<ToServer> = std::iter::from_fn(|| server_heard.try_recv().ok()).collect();
    assert_eq!(heard.iter().filter(|m| is_lock(m)).count(), 1, "the server has no line of it");
    assert!(heard.iter().any(|m| matches!(m, ToServer::Audit(AuditEvent::SessionEnd { .. }))));
    assert!(host.state.lock().unwrap().incoming.is_empty());
    done.recv_timeout(Duration::from_secs(10)).unwrap();
}

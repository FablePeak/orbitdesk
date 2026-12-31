//! What a person does across the screens: popups, dialogs and signing in.

use std::time::Duration;

use super::testing::{APP_CODE, MAIL_CODE, NOWHERE, PASSWORD, core, go, sign_in_server, start};
use crate::config::{Accept, CodecPref, Config, Verify};
use nsh_testing::Headless;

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
    let mut app = start(core(NOWHERE, |_| {}));
    app.press("label:Sort by").unwrap();
    app.press("role:menu >> text:Remote ID").unwrap();
    app.wait_for_gone("role:menu", GONE).unwrap();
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
    // The account has a second step.
    app.wait_for("password-code").unwrap();
    app.type_text("password-code", APP_CODE).unwrap();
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
        app.type_text("remote-id", "123456789").unwrap();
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
    // A locked switch stays as it is.
    go(&mut app, "Network");
    let punch = engine.cfg().punch_on();
    let _ = app.press("label:Enable UDP hole punching");
    app.settle();
    assert_eq!(engine.cfg().punch_on(), punch);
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

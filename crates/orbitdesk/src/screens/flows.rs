//! What a person does across the screens: popups, dialogs and signing in.

use std::time::Duration;

use super::testing::{APP_CODE, MAIL_CODE, NOWHERE, core, go, sign_in_server, start};

#[test]
fn an_email_and_its_codes_sign_in() {
    let mut app = start(core(&sign_in_server(), |_| {}));
    go(&mut app, "Sign in");
    app.wait_for("email").unwrap();
    app.type_text("email", "someone@example.com").unwrap();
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
    let mut app = start(core(NOWHERE, |_| {}));
    app.press("label:ID").unwrap();
    app.press("role:menu >> text:Change ID").unwrap();
    // Asked right there, over Home.
    app.wait_for("new-id").unwrap();
    app.press_key("Escape").unwrap();
    app.wait_for_gone("new-id", GONE).unwrap();
}

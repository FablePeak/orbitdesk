//! What a session asks: its note, picture quality, scale, the other
//! computer's password, a restart, and the card that signs in to it or says
//! the session is over.

use std::time::Instant;

use nsh_base::theme;
use nsh_core::prelude::*;

use super::{AskKind, Dialog, Session};
use crate::config::ViewStyle;
use crate::screens::store::Store;
use crate::ui::{self, Icon, Look};

/// The frame rates the quality dialog steps through.
const FPS_STEPS: [u16; 19] = [5, 10, 15, 20, 25, 30, 35, 40, 45, 50, 55, 60, 75, 90, 120, 144, 165, 200, 240];

fn fps_stepped(f: u16, up: bool) -> u16 {
    if up {
        FPS_STEPS.iter().copied().find(|&s| s > f).unwrap_or(FPS_STEPS[FPS_STEPS.len() - 1])
    } else {
        FPS_STEPS.iter().rev().copied().find(|&s| s < f).unwrap_or(FPS_STEPS[0])
    }
}

/// A custom scale moved by `d` percent: in bigger steps past 200.
fn scale_stepped(p: u16, d: i32) -> u16 {
    let p = i32::from(p);
    let by = if p + d > 200 || (p > 200 && d < 0) { d * 5 } else { d };
    (p + by).clamp(10, 1000) as u16
}

/// Cancel and the answer, at the bottom right.
fn actions(cancel: impl IntoElement, answer: impl IntoElement) -> View {
    view().flex_row().justify_end().gap_2().mt(px(8.0)).child(cancel).child(answer)
}

fn cancel(session: Session) -> impl IntoElement {
    ui::button(Look::Quiet, || t!("common.cancel"), move || session.close_dialog())
}

/// A value with a button to lower it and one to raise it.
fn stepper(
    label: impl Fn() -> String + Clone + 'static,
    value: impl Fn() -> String + 'static,
    step: impl Fn(bool) + Copy + 'static,
) -> View {
    let (less, more) = (label.clone(), label.clone());
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .child(text(move || label()).flex_1())
        .child(
            ui::icon_button(Look::Soft, Icon::Minus, move || format!("− {}", less()), move || step(false)),
        )
        .child(view().w(px(64.0)).items_center().child(text(value).font_weight(FontWeight::SEMIBOLD)))
        .child(
            ui::icon_button(Look::Soft, Icon::Plus, move || format!("+ {}", more()), move || step(true)),
        )
}

/// One dialog, up while the session's is of this kind.
fn when_asked<C: IntoElement + 'static>(
    session: Session,
    is: fn(&Dialog) -> bool,
    close: impl Fn() + Clone + 'static,
    title: fn() -> String,
    content: impl Fn() -> C + Clone + 'static,
) -> impl IntoElement {
    ui::dialog(move || session.state.with(|s| s.dialog.as_ref().is_some_and(is)), close, move || title().into(), content)
}

/// Every dialog of the session; at most one is up.
pub fn dialogs(store: Store, session: Session) -> View {
    let state = session.state;
    // Who the note and the restart are about.
    let who = move || state.with(|s| s.host_name()).unwrap_or_else(|| session.label(store));
    view()
        .absolute()
        .inset_0()
        .pointer_events(PointerEvents::BoxNone)
        .child(when_asked(
            session,
            |d| matches!(d, Dialog::Note { .. }),
            // Escape skips the note, as its button does.
            move || session.note(store, String::new()),
            || t!("dialog.note.title").to_string(),
            move || {
                let words = signal(String::new());
                view()
                    .gap_3()
                    .child(text(move || t!("dialog.note.body", who = who())))
                    .child(
                        ui::text_box(words)
                            .label(t!("session.noteLabel"))
                            .placeholder(t!("session.noteLabel"))
                            .auto_focus(true)
                            .test_id("note")
                            .on_submit(move |_: &str| session.note(store, words.get_untracked())),
                    )
                    .child(actions(
                        ui::button(Look::Quiet, || t!("dialog.note.skip"), move || session.note(store, String::new())),
                        ui::button(Look::Primary, || t!("common.save"), move || session.note(store, words.get_untracked())),
                    ))
            },
        ))
        .child(when_asked(
            session,
            |d| matches!(d, Dialog::Quality(..)),
            move || session.close_dialog(),
            || t!("dialog.quality.title").to_string(),
            move || {
                let picked = move || match state.with(|s| s.dialog) {
                    Some(Dialog::Quality(q, f)) => (q, f),
                    _ => (0, 0),
                };
                let change = move |f: &dyn Fn(u8, u16) -> (u8, u16)| {
                    session.state.update(|s| {
                        if let Some(Dialog::Quality(q, fps)) = s.dialog {
                            let (q, fps) = f(q, fps);
                            s.dialog = Some(Dialog::Quality(q, fps));
                        }
                    })
                };
                view()
                    .gap_3()
                    .child(stepper(
                        || t!("dialog.quality.image").to_string(),
                        move || format!("{}%", picked().0),
                        move |up| change(&|q, f| ((i16::from(q) + if up { 5 } else { -5 }).clamp(10, 95) as u8, f)),
                    ))
                    .child(stepper(
                        || t!("dialog.quality.fps").to_string(),
                        move || picked().1.to_string(),
                        move |up| change(&|q, f| (q, fps_stepped(f, up))),
                    ))
                    .child(ui::note(|| t!("dialog.quality.hint")))
                    .child(actions(
                        cancel(session),
                        ui::button(Look::Primary, || t!("common.ok"), move || {
                            let Some(Dialog::Quality(quality, fps)) = state.with_untracked(|s| s.dialog) else { return };
                            session.state.update(|s| {
                                s.custom_quality = Some((quality, fps));
                                s.dialog = None;
                            });
                            session.send(orbitdesk_proto::msg::Msg::SetQuality { quality, fps });
                        }),
                    ))
            },
        ))
        .child(when_asked(
            session,
            |d| matches!(d, Dialog::Scale(_)),
            move || session.close_dialog(),
            || t!("dialog.scale.title").to_string(),
            move || {
                let picked = move || match state.with(|s| s.dialog) {
                    Some(Dialog::Scale(p)) => p,
                    _ => 100,
                };
                view()
                    .gap_3()
                    .child(stepper(
                        || t!("dialog.scale.label").to_string(),
                        move || format!("{}%", picked()),
                        move |up| {
                            session.state.update(|s| {
                                if let Some(Dialog::Scale(p)) = s.dialog {
                                    s.dialog = Some(Dialog::Scale(scale_stepped(p, if up { 10 } else { -10 })));
                                }
                            })
                        },
                    ))
                    .child(ui::note(|| t!("dialog.scale.hint")))
                    .child(actions(
                        cancel(session),
                        ui::button(Look::Primary, || t!("common.ok"), move || {
                            let Some(Dialog::Scale(scale)) = state.with_untracked(|s| s.dialog) else { return };
                            session.close_dialog();
                            session.set_opts(store, |o| {
                                o.style = ViewStyle::Custom;
                                o.scale = scale;
                            });
                        }),
                    ))
            },
        ))
        .child(when_asked(
            session,
            |d| matches!(d, Dialog::OsPassword),
            move || session.close_dialog(),
            || t!("dialog.osPassword.title").to_string(),
            move || {
                let secret = signal(String::new());
                view()
                    .gap_3()
                    .child(text(|| t!("dialog.osPassword.body")))
                    .child(
                        ui::text_box(secret)
                            .label(t!("settings.security.password"))
                            .masked(true)
                            .auto_focus(true)
                            .test_id("os-password")
                            .on_submit(move |_: &str| session.type_os_password(secret.get_untracked())),
                    )
                    .child(actions(
                        cancel(session),
                        ui::button(Look::Primary, || t!("common.ok"), move || session.type_os_password(secret.get_untracked())),
                    ))
            },
        ))
        .child(when_asked(
            session,
            |d| matches!(d, Dialog::Restart),
            move || session.close_dialog(),
            || t!("dialog.restart.title").to_string(),
            move || {
                view()
                    .gap_3()
                    .child(text(move || t!("dialog.restart.body", who = who())))
                    .child(ui::note(|| t!("dialog.restart.hint", app = crate::screens::brand::name())))
                    .child(actions(cancel(session), ui::button(Look::Danger, || t!("dialog.restart.confirm"), move || session.restart())))
            },
        ))
}

/// The card over the screen while there is none to show: connecting, asking
/// for a password or code, restarting, or ended.
pub fn connect_card(store: Store, session: Session) -> View {
    let state = session.state;
    let up = move || state.with(|s| !s.connected || s.closed.is_some() || s.ask.is_some() || s.restarting.is_some());
    // The fields are made anew only when what is asked changes, so typing
    // survives a new status line.
    let asked = computed(move || {
        state.with(|s| {
            if s.closed.is_some() {
                None
            } else {
                s.ask.as_ref().map(|a| match a.kind {
                    AskKind::Password { .. } => 1_u8,
                    AskKind::Code => 2,
                    AskKind::Linux => 3,
                })
            }
        })
    });
    view()
        .absolute()
        .inset_0()
        .items_center()
        .justify_center()
        .p_6()
        .pointer_events(PointerEvents::BoxNone)
        .child(when(up, move || {
            ui::panel()
                .w(px(380.0))
                .max_w(relative(1.0))
                .gap_3()
                .test_id("connect-card")
                // Keyed by what is asked: a box for something else is a new
                // one and takes the cursor, not the last one in its place.
                .child(each(move || vec![asked.get()], |kind| *kind, move |kind, _| match kind.get_untracked() {
                    Some(kind) => ask_form(store, session, kind),
                    None => status(store, session),
                }))
        }))
}

fn ask_form(store: Store, session: Session, kind: u8) -> View {
    let state = session.state;
    let user = signal(String::new());
    let secret = signal(String::new());
    let remember = signal(false);
    let submit = move || session.answer(user.get_untracked(), secret.get_untracked(), remember.get_untracked());
    let error = move || state.with(|s| s.ask.as_ref().and_then(|a| a.error.clone())).unwrap_or_default();
    let title = match kind {
        1 => "session.passwordRequired",
        2 => "settings.twoStep.title",
        _ => "session.linuxSignIn",
    };
    let hint = match kind {
        2 => Some("session.enterAppCode"),
        3 => Some("session.noDesktop"),
        _ => None,
    };
    let mut form = view().gap_3().child(ui::title(move || t!(title))).child(ui::note(move || session.label(store)));
    if let Some(hint) = hint {
        form = form.child(text(move || t!(hint)));
    }
    // Waiting for a click there, or a password here: either gets in.
    if kind == 1 {
        form = form.child(when(
            move || state.with(|s| matches!(&s.ask, Some(a) if a.kind == AskKind::Password { waiting: true })),
            move || text(|| t!("session.waitingAccept")),
        ));
    }
    if kind == 3 {
        form = form.child(
            ui::text_box(user)
                .label(t!("signin.userName"))
                .placeholder(t!("signin.userName"))
                .auto_focus(true)
                .test_id("linux-user")
                .on_submit(move |_: &str| submit()),
        );
    }
    let words = if kind == 2 { "signin.verificationCode" } else { "settings.security.password" };
    let mut field = ui::text_box(secret)
        .label(t!(words))
        .placeholder(t!(words))
        .test_id("secret")
        .on_submit(move |_: &str| submit());
    // A password can be looked at before it is sent.
    let seen = signal(false);
    if kind != 2 {
        field = field.masked(move || !seen.get());
    }
    if kind != 3 {
        field = field.auto_focus(true);
    }
    form = if kind == 2 {
        form.child(field)
    } else {
        let eye = dynamic(move || {
            let (which, words) =
                if seen.get() { (Icon::EyeOff, "session.hidePassword") } else { (Icon::Eye, "session.showPassword") };
            ui::icon_button(Look::Quiet, which, move || t!(words), move || seen.update(|s| *s = !*s))
        });
        form.child(view().flex_row().items_center().gap_2().child(field.flex_1().min_w(px(0.0))).child(eye))
    };
    form = form.child(when(
        move || !error().is_empty(),
        move || text(error).text_size(px(13.0)).text_color(move || theme().destructive),
    ));
    if kind != 3 {
        let words = if kind == 2 { "session.trustDevice" } else { "session.remember" };
        form = form.child(
            view()
                .flex_row()
                .items_center()
                .gap_3()
                .child(ui::switch(move || t!(words).into(), move || remember.get(), move |on| remember.set(on)))
                .child(text(move || t!(words))),
        );
    }
    form.child(actions(
        ui::button(Look::Quiet, || t!("common.cancel"), move || session.close(store)),
        ui::button(Look::Primary, || t!("common.ok"), submit),
    ))
}

/// Connecting, restarting or ended: words and what can be done about it.
fn status(store: Store, session: Session) -> View {
    let state = session.state;
    let ended = computed(move || state.with(|s| s.closed.is_some()));
    let restarting = computed(move || state.with(|s| s.restarting));
    // Counts up while waiting for the other computer to come back.
    let waited = signal(0_u64);
    set_interval(std::time::Duration::from_secs(1), move || {
        if let Some(since) = restarting.get_untracked() {
            waited.set(Instant::now().duration_since(since).as_secs());
        }
    });
    view()
        .gap_3()
        .child(ui::title(move || {
            if ended.get() {
                state.with(|s| if s.was_on { t!("session.disconnected") } else { t!("session.error") }).to_string()
            } else if restarting.get().is_some() {
                t!("session.restartingShort").to_string()
            } else {
                t!("session.connecting").to_string()
            }
        }))
        .child(ui::note(move || session.label(store)))
        .child(text(move || state.with(|s| s.closed.clone().unwrap_or_else(|| s.status.clone()))).test_id("session-status"))
        .child(when(
            move || restarting.get().is_some() && !ended.get(),
            move || {
                view()
                    .gap_2()
                    .child(ui::note(|| t!("session.waitingBackHint")))
                    .child(ui::note(move || t!("session.waitingFor", time = crate::recording::clock((waited.get() * 1000).min(u64::from(u32::MAX)) as u32))))
            },
        ))
        .child(dynamic(move || {
            if ended.get() {
                actions(
                    ui::button(Look::Quiet, || t!("common.close"), move || session.close(store)),
                    ui::button(Look::Primary, || t!("session.reconnect"), move || session.reconnect(store)),
                )
            } else if restarting.get().is_some() {
                view().flex_row().justify_end().child(ui::button(Look::Soft, || t!("session.stopWaiting"), move || session.close(store)))
            } else {
                view().flex_row().justify_end().child(ui::button(Look::Quiet, || t!("common.cancel"), move || session.close(store)))
            }
        }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_rates_step_up_to_240() {
        assert_eq!(fps_stepped(60, true), 75);
        assert_eq!(fps_stepped(240, true), 240);
        assert_eq!(fps_stepped(144, false), 120);
        assert_eq!(fps_stepped(5, false), 5);
        assert_eq!(fps_stepped(33, true), 35);
    }

    #[test]
    fn large_scales_step_further() {
        assert_eq!(scale_stepped(100, 10), 110);
        assert_eq!(scale_stepped(200, 10), 250);
        assert_eq!(scale_stepped(250, -10), 200);
        assert_eq!(scale_stepped(10, -10), 10);
        assert_eq!(scale_stepped(1000, 10), 1000);
    }
}

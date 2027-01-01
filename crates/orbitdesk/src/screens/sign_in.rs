//! Signing in to the server's account: a code by email on the two sides of
//! one card, a password, or a browser; and the account once signed in.

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::Duration;

use nsh_base::{ButtonElement, OtpInput, OtpInputApi, otp_input, theme};
use nsh_core::animation::{KeyframeTiming, MotionChannel, MotionSpec};
use nsh_core::element::{component_ref, set_clipboard_text};
use nsh_core::prelude::*;
use orbitdesk_proto::rendezvous::{EmailOffer, LoginResult, SsoBegin, SsoButton};

use super::job::Jobs;
use super::peers::{Tab, known};
use super::scene::{self, Body};
use super::session::engine_words;
use super::store::{Store, store};
use crate::config::SceneMode;
use crate::ui::{self, Icon, Look, motion as tokens, radius, toasts};

/// How long before a new code can be asked for.
const RESEND_AFTER: u32 = 30;
const CODE_LENGTH: u32 = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    /// The address.
    Email,
    /// The code from the email.
    Code,
    /// The code from the authenticator app.
    App,
    /// User name and password.
    Password,
    /// Waiting for the browser.
    Browser,
}

/// The code a password login still asks for.
#[derive(Clone, PartialEq)]
enum Second {
    /// The authenticator app gives it.
    App,
    /// The server emailed it to this address, partly hidden.
    Mail(String),
}

#[derive(Clone, Copy)]
struct Flow {
    store: Store,
    jobs: Jobs,
    toasts: ui::Toasts,
    step: Signal<Step>,
    email: Signal<String>,
    code: Signal<String>,
    /// The emailed code, kept while the authenticator's is asked for.
    mail_code: Stored<String>,
    sent_to: Signal<String>,
    user: Signal<String>,
    password: Signal<String>,
    /// The password login also needs a code.
    need_code: Signal<Option<Second>>,
    offer: Signal<Option<EmailOffer>>,
    providers: Signal<Vec<SsoButton>>,
    browser: Signal<Option<SsoBegin>>,
    cancel: Stored<Arc<AtomicBool>>,
    busy: Signal<bool>,
    error: Signal<SharedString>,
    wait: Signal<u32>,
    /// Presses on the page, wherever they landed.
    pressed: Signal<u32>,
}

pub fn sign_in() -> View {
    let store = store();
    let drawable = scene::available();
    view()
        .flex_1()
        .relative()
        .overflow_hidden()
        // The plate behind, a veil over it, and the card in the middle.
        .child(when(
            move || drawable && store.graphics.get().plate() && store.cfg.get().scene != SceneMode::Off,
            move || plate(store),
        ))
        .child(view().absolute().inset_0().bg(ui::theme::veil))
        // As in Settings, not a cover: while this computer's settings are
        // locked there is nothing of the page to reach, and whatever was typed
        // or waiting goes with it.
        .child(dynamic(move || {
            if store.shut.get() { locked().into_element() } else { untracked(|| page(store).into_element()) }
        }))
}

/// In place of the page while someone controls this computer without leave to
/// change its settings: signing in or out would change them.
fn locked() -> View {
    view().absolute().inset_0().items_center().justify_center().p_6().child(
        ui::panel().w(px(400.0)).max_w(relative(1.0)).items_center().child(
            text(|| t!("settings.lockedWhileControlled"))
                .max_w(px(360.0))
                .font_weight(FontWeight::MEDIUM)
                .test_id("sign-in-locked"),
        ),
    )
}

/// The card, or the account once signed in.
fn page(store: Store) -> impl IntoElement {
    let flow = Flow {
        store,
        jobs: Jobs::new(),
        toasts: toasts(),
        step: signal(Step::Email),
        email: signal(String::new()),
        code: signal(String::new()),
        mail_code: stored(String::new()),
        sent_to: signal(String::new()),
        user: signal(String::new()),
        password: signal(String::new()),
        need_code: signal(None),
        offer: signal(None),
        providers: signal(Vec::new()),
        browser: signal(None),
        cancel: stored(Arc::new(AtomicBool::new(false))),
        busy: signal(false),
        error: signal(SharedString::default()),
        wait: signal(0),
        pressed: signal(0),
    };
    // Asked again on every new connection: what is offered is the server's say.
    effect(move || {
        flow.store.link.get();
        untracked(|| flow.ask_the_server());
    });
    // The password's page goes with the password, where there is another way
    // to sign in.
    effect(move || {
        let hidden = flow.store.cfg.get().flag("hide-account-password-login");
        if hidden && flow.step.get_untracked() == Step::Password && flow.offer.get_untracked().is_some() {
            flow.step.set(Step::Email);
        }
    });
    let wait = flow.wait;
    set_interval(Duration::from_secs(1), move || {
        if wait.get_untracked() > 0 {
            wait.update(|w| *w -= 1);
        }
    });
    scroll().absolute().inset_0().child(
        view()
            .w_full()
            // As tall as the room, so a card shorter than it sits in the middle.
            .flex_grow(1.0)
            .justify_center()
            .items_center()
            .p_6()
            .on_mouse_up(move |_: &MouseEvent| flow.pressed.update(|n| *n += 1))
            .child(when(move || flow.store.account.get().is_some(), move || account(flow)))
            .child(when(move || flow.store.account.get().is_none(), move || card(flow))),
    )
}

/// The computers this one knows, standing behind the card.
fn plate(store: Store) -> impl IntoElement {
    scene::backdrop(
        move || {
            let cfg = store.cfg.get();
            let online = store.online.get();
            known(&cfg, Tab::Recent)
                .into_iter()
                .map(|(id, peer)| Body {
                    online: online.contains(&id),
                    name: if peer.alias.is_empty() { id.clone() } else { peer.alias },
                    id,
                    open: false,
                })
                .collect()
        },
        move || store.cfg.get().scene == SceneMode::Still,
    )
}

impl Flow {
    fn ask_the_server(self) {
        let core = self.store.core();
        let engine = core.clone();
        self.jobs.run(&core, async move { (engine.sso_providers().await, engine.email_offer().await) }, move |r| {
            let Some((providers, offer)) = r else { return };
            if let Ok(list) = providers {
                self.providers.set(list);
            }
            let offer = offer.ok().flatten();
            self.offer.set(offer);
            match self.step.get_untracked() {
                Step::Email if offer.is_none() => self.step.set(Step::Password),
                // Back to the address, unless a password is being typed.
                Step::Password if offer.is_some() && self.user.with_untracked(|u| u.is_empty()) => {
                    self.step.set(Step::Email)
                }
                _ => {}
            }
        });
    }

    fn fail(self, why: impl Into<SharedString>) {
        // The server says its refusals in English.
        let why: SharedString = why.into();
        self.error.set(engine_words(&why).into());
    }

    fn signed_in(self, account: &str) {
        self.code.set(String::new());
        self.password.set(String::new());
        self.mail_code.replace(String::new());
        self.step.set(if self.offer.get_untracked().is_some() { Step::Email } else { Step::Password });
        self.store.refresh();
        self.toasts.say(t!("signin.loggedInAs", user = account));
    }

    /// Asks for a code (`resend`, or the address was just typed), or sends
    /// the one typed, then the authenticator's when it is needed.
    fn by_email(self, resend: bool) {
        let step = self.step.get_untracked();
        if self.busy.get_untracked() || (resend && self.wait.get_untracked() > 0) || !self.store.may_change() {
            return;
        }
        let email = self.email.get_untracked().trim().to_string();
        let typed = self.code.get_untracked().trim().to_string();
        let ask = resend || step == Step::Email;
        if email.is_empty() {
            return self.fail(t!("signin.enterEmail"));
        }
        if !ask && typed.is_empty() {
            return self.fail(t!("signin.enterCode"));
        }
        let (code, totp) = match (ask, step) {
            (true, _) => (None, None),
            (_, Step::App) => (Some(self.mail_code.get()), Some(typed.clone())),
            _ => (Some(typed.clone()), None),
        };
        let core = self.store.core();
        self.busy.set(true);
        self.error.set(SharedString::default());
        let engine = core.clone();
        self.jobs.run(
            &core,
            async move { engine.email_sign_in(&email, code.as_deref(), totp.as_deref()).await },
            move |r| {
                self.busy.set(false);
                match r {
                    Some(Ok(LoginResult::Ok { account, .. })) => self.signed_in(&account),
                    Some(Ok(LoginResult::NeedEmailCode { to })) => {
                        self.code.set(String::new());
                        self.sent_to.set(to);
                        self.wait.set(RESEND_AFTER);
                        self.step.set(Step::Code);
                    }
                    Some(Ok(LoginResult::NeedCode)) => {
                        self.mail_code.replace(typed);
                        self.code.set(String::new());
                        self.step.set(Step::App);
                    }
                    Some(Ok(LoginResult::Failed(e))) => {
                        self.code.set(String::new());
                        self.fail(e);
                    }
                    Some(Err(e)) => self.fail(format!("{e:#}")),
                    None => self.fail(t!("signin.failed")),
                }
            },
        );
    }

    fn by_password(self) {
        if self.busy.get_untracked() || !self.store.may_change() {
            return;
        }
        let user = self.user.get_untracked().trim().to_string();
        let password = self.password.get_untracked();
        let code = self.code.get_untracked().trim().to_string();
        if user.is_empty() || password.is_empty() {
            return self.fail(t!("signin.missingCredentials"));
        }
        let core = self.store.core();
        self.busy.set(true);
        self.error.set(SharedString::default());
        let engine = core.clone();
        self.jobs.run(&core, async move { engine.login(&user, &password, Some(&code)).await }, move |r| {
            self.busy.set(false);
            match r {
                Some(Ok(LoginResult::Ok { account, .. })) => self.signed_in(&account),
                Some(Ok(LoginResult::NeedCode)) => self.need_code.set(Some(Second::App)),
                Some(Ok(LoginResult::NeedEmailCode { to })) => self.need_code.set(Some(Second::Mail(to))),
                Some(Ok(LoginResult::Failed(e))) => self.fail(e),
                Some(Err(e)) => self.fail(format!("{e:#}")),
                None => self.fail(t!("signin.failed")),
            }
        });
    }

    /// "Sign in with …": the server starts a browser sign-in for this
    /// computer; open it and wait.
    fn by_browser(self, provider: String) {
        if self.busy.get_untracked() || !self.store.may_change() {
            return;
        }
        let core = self.store.core();
        self.busy.set(true);
        self.error.set(SharedString::default());
        let engine = core.clone();
        let waiting = core.clone();
        self.jobs.run(&core, async move { engine.sso_start(&provider).await }, move |r| {
            self.busy.set(false);
            let begin = match r {
                Some(Ok(begin)) => begin,
                Some(Err(e)) => return self.fail(format!("{e:#}")),
                None => return self.fail(t!("signin.failed")),
            };
            // Someone may have taken control while the server answered.
            if !self.store.may_change() {
                return;
            }
            if let Err(e) = crate::sso::open_browser(&begin.url) {
                self.toasts.say(t!("signin.openYourself", error = format!("{e:#}")));
            }
            let cancel = Arc::new(AtomicBool::new(false));
            self.cancel.replace(cancel.clone());
            self.browser.set(Some(begin.clone()));
            self.step.set(Step::Browser);
            let engine = waiting.clone();
            self.jobs.run(
                &waiting,
                async move { engine.sso_wait(&begin, move || cancel.load(Ordering::Relaxed)).await },
                move |r| {
                    // Cancelled from here: the screen already moved on.
                    if self.step.get_untracked() != Step::Browser {
                        return;
                    }
                    self.browser.set(None);
                    self.step.set(self.first_step());
                    match r {
                        Some(Ok(LoginResult::Ok { account, .. })) => self.signed_in(&account),
                        Some(Ok(LoginResult::Failed(e))) => self.fail(e),
                        Some(Ok(_)) => self.fail(t!("signin.unexpected")),
                        Some(Err(e)) => self.fail(format!("{e:#}")),
                        None => self.fail(t!("signin.failed")),
                    }
                },
            );
        });
    }

    fn first_step(self) -> Step {
        if self.offer.get_untracked().is_some() { Step::Email } else { Step::Password }
    }

    fn go(self, step: Step) {
        self.error.set(SharedString::default());
        self.code.set(String::new());
        self.need_code.set(None);
        self.step.set(step);
    }

    fn stop_waiting(self) {
        self.cancel.with(|c| c.store(true, Ordering::Relaxed));
        self.browser.set(None);
        self.go(self.first_step());
    }
}

/// Which side of the card `step` is on: the card turns over between them.
fn side(step: Step) -> u8 {
    match step {
        Step::Email | Step::Password => 0,
        Step::Code | Step::App => 1,
        Step::Browser => 2,
    }
}

fn turn(from: f32, to: f32) -> MotionSpec {
    MotionSpec::new(KeyframeTiming::new(tokens::FLIP as f32 / 2.0).easing(tokens::CURVE))
        .values(MotionChannel::RotateY, [from, to])
}

/// The card, turning over when the step moves to its other side.
fn card(flow: Flow) -> impl IntoElement {
    let shown = signal(flow.step.get_untracked());
    let spin = nsh_core::element::motion();
    let jobs = Jobs::new();
    effect(move || {
        let next = flow.step.get();
        let now = untracked(|| shown.get());
        if next == now {
            return;
        }
        // The face is changed from a task: nothing is written while this runs.
        if side(next) == side(now) || reduce_motion() {
            jobs.later(async move { shown.set(next) });
            return;
        }
        let half = spin.play(turn(0.0, 90.0));
        jobs.later(async move {
            half.await;
            shown.set(next);
            spin.play(turn(-90.0, 0.0));
        });
    });
    if !reduce_motion() {
        jobs.later(async move {
            spin.play(tokens::turn_in());
        });
    }
    // nsh gives depth to an element's children, so the perspective is on a
    // box around the card that turns.
    view().w(px(400.0)).max_w(relative(1.0)).perspective(px(1100.0)).child(
        ui::panel()
            .p(px(30.0))
            .gap_4()
            .bind_motion(&spin)
            .child(dynamic(move || face(flow, shown.get()))),
    )
}

/// A face's badge and heading.
fn heading(glyph: Icon, words: impl IntoReactive<SharedString>) -> View {
    view()
        .gap_3()
        .child(ui::badge(ui::icon::sized(glyph, 26.0, 1.8)))
        .child(ui::title(words).self_center().text_center())
}

fn error_line(flow: Flow) -> impl IntoElement {
    when(
        move || !flow.error.get().is_empty(),
        move || {
            text(move || flow.error.get())
                .text_size(px(13.0))
                .text_color(move || theme().destructive)
                .self_center()
                .text_center()
                .test_id("sign-in-error")
        },
    )
}

fn face(flow: Flow, step: Step) -> View {
    match step {
        Step::Email => email_face(flow),
        Step::Code => code_face(flow, false),
        Step::App => code_face(flow, true),
        Step::Password => password_face(flow),
        Step::Browser => browser_face(flow),
    }
}

fn link(words: fn() -> SharedString, on_press: impl Fn() + 'static) -> ButtonElement {
    ui::button(Look::Quiet, words, on_press)
}

fn email_face(flow: Flow) -> View {
    view()
        .gap_3()
        .child(heading(Icon::Mail, || t!("signin.byEmail")))
        .child(
            ui::note(move || {
                if flow.offer.get().is_some_and(|o| !o.create) { t!("signin.intro") } else { t!("signin.introCreates") }
            })
            .text_center(),
        )
        .child(
            view()
                .gap(px(6.0))
                .child(text(|| t!("signin.emailAddress")).font_weight(FontWeight::MEDIUM))
                .child(
                    ui::text_box(flow.email)
                        .placeholder("you@example.com")
                        .label(|| t!("signin.emailAddress"))
                        .test_id("email")
                        .auto_focus(true)
                        .on_submit(move |_: &str| flow.by_email(false)),
                ),
        )
        .child(error_line(flow))
        .child(
            ui::button(Look::Primary, || t!("signin.sendCode"), move || flow.by_email(false))
                .disabled(move || flow.busy.get())
                .test_id("send-code"),
        )
        .child(other_ways(flow))
}

/// The password and the browser buttons under the email field.
fn other_ways(flow: Flow) -> impl IntoElement {
    let password_allowed = move || !flow.store.cfg.get().flag("hide-account-password-login");
    view()
        .gap_2()
        .child(when(
            move || password_allowed() || !flow.providers.get().is_empty(),
            || ui::or_rule(|| t!("signin.or")),
        ))
        .child(when(password_allowed, move || {
            ui::button(Look::Soft, || t!("signin.usePassword"), move || flow.go(Step::Password))
        }))
        .child(providers(flow))
}

fn providers(flow: Flow) -> impl IntoElement {
    view().gap_2().child(each(
        move || flow.providers.get(),
        |p: &SsoButton| p.id.clone(),
        move |item: ReadSignal<SsoButton>, _| {
            let name = move || SharedString::from(item.get().label);
            ui::button(Look::Soft, name, move || flow.by_browser(item.with_untracked(|p| p.id.clone())))
                .disabled(move || flow.busy.get())
        },
    ))
}

fn code_face(flow: Flow, app: bool) -> View {
    let to = move || flow.sent_to.get();
    view()
        .gap_3()
        .child(heading(
            if app { Icon::Shield } else { Icon::Mail },
            move || if app { t!("signin.appCodeTitle") } else { t!("signin.checkEmail") },
        ))
        .child(if app {
            // A recovery code is longer than six digits and has letters.
            ui::text_box(flow.code)
                .label(|| t!("signin.verificationCode"))
                .placeholder(|| t!("signin.verificationCode"))
                .auto_focus(true)
                .on_submit(move |_: &str| flow.by_email(false))
                .test_id("app-code")
                .into_element()
        } else {
            // After a request, a complaint or a press anywhere on the page.
        let idle = move || {
            flow.error.get();
            flow.pressed.get();
            !flow.busy.get()
        };
        // A wrong code shakes them, once.
        let shake = nsh_core::element::motion();
        effect(move || {
            if !flow.error.get().is_empty() && !reduce_motion() {
                shake.play(tokens::shake());
            }
        });
        view()
            .bind_motion(&shake)
            .child(code_boxes(flow.code, idle, move || flow.by_email(false)))
            .into_element()
        })
        .child(error_line(flow))
        // Under the boxes: the emailed code's words say "above".
        .child(
            ui::note(move || {
                if app {
                    t!("signin.twoStepHint")
                } else if flow.offer.get().is_some_and(|o| o.open) {
                    t!("signin.codeSent", email = to())
                } else {
                    t!("signin.codeMaybeSent", email = to())
                }
            })
            .text_center(),
        )
        .child(
            ui::button(Look::Primary, || t!("signin.signIn"), move || flow.by_email(false))
                .disabled(move || flow.busy.get())
                .test_id("sign-in"),
        )
        // One under the other: side by side they would move as the countdown
        // ends, from under the pointer waiting on them.
        .child(
            view()
                .gap_2()
                .child(when(
                    move || !app,
                    move || {
                        // Its own words count down until it can be pressed.
                        let words = move || -> SharedString {
                            match flow.wait.get() {
                                0 => t!("signin.sendAgain").into(),
                                seconds => t!("signin.sendAgainIn", seconds = seconds).into(),
                            }
                        };
                        ui::button(Look::Soft, words, move || flow.by_email(true))
                            .disabled(move || flow.busy.get() || flow.wait.get() > 0)
                    },
                ))
                .child(ui::button(Look::Soft, || t!("signin.otherAddress"), move || flow.go(Step::Email))),
        )
}

/// The emailed code's boxes, with the cursor in them; `full` runs when the
/// last one is filled. Each time `idle` runs again and says so, the cursor
/// comes back from wherever a press took it, so a code can be typed or
/// pasted straight away.
fn code_boxes(
    code: Signal<String>,
    idle: impl Fn() -> bool + 'static,
    full: impl Fn() + 'static,
) -> impl IntoElement {
    let field = component_ref::<OtpInput>();
    let focus = move || {
        if let Some(boxes) = field.api::<OtpInputApi>() {
            boxes.focus();
        }
    };
    // Once the card has turned: what is typed next belongs to them.
    let _ = set_timeout(Duration::from_millis(tokens::FLIP as u64 / 2 + 30), focus);
    let owner = Owner::current();
    let first = std::cell::Cell::new(true);
    effect(move || {
        let idle = idle();
        if first.replace(false) || !idle {
            return;
        }
        // In a moment: a press gives its button the cursor after this.
        owner.run(move || {
            let _ = set_timeout(Duration::from_millis(30), focus);
        });
    });
    otp_input()
        .component_ref(&field)
        .length(CODE_LENGTH)
        .value(move || Some(SharedString::from(code.get())))
        .accessibility_label(|| Some(t!("signin.verificationCode").into()))
        .test_id("code")
        // The cells lie in a group of their own, which needs the row.
        .group_style(|s| s.flex_row().w_full().justify_center().gap_2())
        .cell_style(|s| {
            s.flex_1()
                .min_w(px(0.0))
                .h(px(60.0))
                .items_center()
                .justify_center()
                .rounded(px(radius::CONTROL))
                .border_1()
                .border_color(move || theme().input)
                .bg(move || theme().background)
                .text_size(px(25.0))
                .font_weight(FontWeight::BOLD)
        })
        .cell_class("data-filled:border-primary data-filled:bg-primary/10 focus:border-ring focus:border-2")
        .on_change(move |v: &SharedString| {
            code.set(v.to_string());
            if v.len() as u32 == CODE_LENGTH {
                full();
            }
        })
}

fn password_face(flow: Flow) -> View {
    let allowed = move || !flow.store.cfg.get().flag("hide-account-password-login");
    view()
        .gap_3()
        .child(heading(Icon::Lock, || t!("settings.account.title")))
        .child(when(allowed, move || {
            view()
                .gap_3()
                .child(ui::note(|| t!("settings.account.hint", app = super::brand::name())))
                .child(
                    ui::text_box(flow.user)
                        .placeholder(|| t!("signin.userName"))
                        .label(|| t!("signin.userName"))
                        .test_id("user")
                        .auto_focus(true)
                        .on_submit(move |_: &str| flow.by_password()),
                )
                .child(ui::password_box(
                    ui::text_box(flow.password)
                        .placeholder(|| t!("settings.security.password"))
                        .label(|| t!("settings.security.password"))
                        .test_id("password")
                        .on_submit(move |_: &str| flow.by_password()),
                ))
                .child(when(
                    move || flow.need_code.get().is_some(),
                    move || {
                        view()
                            .gap_2()
                            .child(
                                ui::text_box(flow.code)
                                    .placeholder(|| t!("signin.verificationCode"))
                                    .label(|| t!("signin.verificationCode"))
                                    .test_id("password-code")
                                    .auto_focus(true)
                                    .on_submit(move |_: &str| flow.by_password()),
                            )
                            // Which code, and where it is. Under the box: the
                            // words for an emailed one say "above".
                            .child(ui::note(move || match flow.need_code.get() {
                                Some(Second::Mail(to)) => t!("signin.codeSent", email = to),
                                _ => t!("signin.twoStepHint"),
                            }))
                    },
                ))
                .child(
                    ui::button(Look::Primary, || t!("signin.logIn"), move || flow.by_password())
                        .disabled(move || flow.busy.get())
                        .test_id("log-in"),
                )
        }))
        .child(when(
            move || !allowed() && flow.providers.get().is_empty(),
            move || ui::note(|| t!("signin.ssoOnly")),
        ))
        .child(error_line(flow))
        .child(providers(flow))
        .child(when(
            move || flow.offer.get().is_some(),
            move || link(|| t!("signin.byEmail").into(), move || flow.go(Step::Email)),
        ))
}

fn browser_face(flow: Flow) -> View {
    let code = move || flow.browser.get().map(|b| b.code).unwrap_or_default();
    let url = move || flow.browser.get_untracked().map(|b| b.url).unwrap_or_default();
    view()
        .gap_3()
        .child(heading(Icon::Window, || t!("signin.browserTitle")))
        .child(ui::note(|| t!("signin.browserCheck")))
        .child(
            text(code)
                .self_center()
                .text_size(px(30.0))
                .font_weight(FontWeight::BOLD)
                .tabular_nums(),
        )
        .child(ui::note(|| t!("signin.browserNoPage")))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .child(ui::icon_text_button(Look::Soft, Icon::Up, || t!("signin.openAgain"), move || {
                    if let Err(e) = crate::sso::open_browser(&url()) {
                        flow.fail(format!("{e:#}"));
                    }
                }))
                .child(ui::icon_text_button(Look::Soft, Icon::Copy, || t!("signin.copyLink"), move || {
                    let _ = set_clipboard_text(url());
                    flow.toasts.say(t!("signin.linkCopied"));
                })),
        )
        .child(error_line(flow))
        .child(link(|| t!("common.cancel").into(), move || flow.stop_waiting()))
}

/// Who is signed in, and signing out.
fn account(flow: Flow) -> impl IntoElement {
    let store = flow.store;
    let managed = move || store.cfg.get().is_managed();
    ui::panel()
        .w(px(400.0))
        .max_w(relative(1.0))
        .child(ui::title(|| t!("settings.account.title")))
        .child(ui::note(|| t!("settings.account.loggedInAs")))
        .child(
            text(move || store.account.get().unwrap_or_default())
                .text_size(px(20.0))
                .font_weight(FontWeight::BOLD)
                .test_id("account-name"),
        )
        .child(when(managed, move || ui::note(|| t!("settings.account.managed"))))
        .child(
            ui::button(Look::Soft, || t!("settings.account.logOut"), move || {
                if !store.may_change() {
                    return;
                }
                let core = store.core();
                let engine = core.clone();
                flow.jobs.run(&core, async move { engine.logout().await }, move |r| {
                    store.refresh();
                    match r {
                        Some(Err(e)) => flow.toasts.say(format!("{e:#}")),
                        _ => flow.toasts.say(t!("signin.loggedOut")),
                    }
                });
                store.refresh();
            })
            .test_id("log-out"),
        )
}

#[cfg(test)]
mod tests {
    use nsh_engine::{EngineConfig, Root};
    use nsh_testing::Headless;

    use super::*;

    #[component]
    fn Boxes() -> impl IntoElement {
        let code = signal(String::new());
        let busy = signal(false);
        view()
            .w(px(360.0))
            .child(code_boxes(code, move || !busy.get(), || {}))
            .child(text(move || format!("typed:{}", code.get())))
            // Somewhere else the cursor can go, as to a button that was pressed.
            .child(ui::text_box(signal(String::new())).test_id("elsewhere"))
            // As "Send a new code" does: a request runs and ends.
            .child(ui::button(Look::Soft, "resend", move || {
                busy.set(true);
                let _ = set_timeout(Duration::from_millis(20), move || busy.set(false));
            }))
    }

    #[test]
    fn the_cursor_comes_back_after_a_request() {
        let mut app = Headless::start(EngineConfig::new(Root::of::<Boxes>())).unwrap();
        app.wait_for("code").unwrap();
        std::thread::sleep(Duration::from_millis(tokens::FLIP as u64));
        app.settle();
        app.type_text("elsewhere", "x").unwrap();
        app.press("resend").unwrap();
        std::thread::sleep(Duration::from_millis(200));
        app.settle();
        app.press_key("7").unwrap();
        app.wait_for("text:typed:7").unwrap();
    }

    #[test]
    fn what_is_typed_next_goes_into_the_code_boxes() {
        let mut app = Headless::start(EngineConfig::new(Root::of::<Boxes>())).unwrap();
        app.wait_for("code").unwrap();
        // Past the turn of the card.
        std::thread::sleep(Duration::from_millis(tokens::FLIP as u64));
        app.settle();
        app.press_key("4").unwrap();
        app.press_key("2").unwrap();
        app.wait_for("text:typed:42").unwrap();
    }

    #[test]
    fn a_pasted_code_fills_the_boxes() {
        // As copied from a mail: with spaces and a line break around it.
        for copied in ["482913", "482 913", " 482913\n"] {
            let mut app = Headless::start(EngineConfig::new(Root::of::<Boxes>())).unwrap();
            app.wait_for("code").unwrap();
            std::thread::sleep(Duration::from_millis(tokens::FLIP as u64));
            app.settle();
            app.paste("code", &nsh_core::PasteEvent::new(copied)).unwrap();
            app.wait_for("text:typed:482913").unwrap();
        }
    }

    #[test]
    fn the_code_boxes_lie_in_a_row() {
        let mut app = Headless::start(EngineConfig::new(Root::of::<Boxes>())).unwrap();
        app.wait_for("code").unwrap();
        app.settle();
        let boxes = app.screen().layout("code").unwrap().expect("the code boxes");
        // One box high: stacked, the six would be six times that.
        assert!(boxes.bounds.size.height < px(70.0), "{:?}", boxes.bounds);
    }
}

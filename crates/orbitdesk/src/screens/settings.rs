//! Settings: General, Security, Network, Display, Account and About, one at a
//! time beside the list of them.

use nsh_base::theme;
use nsh_core::element::{clipboard_text, set_clipboard_text};
use nsh_core::geometry::Axis;
use nsh_core::element::ImageSrc;
use nsh_core::prelude::*;

use super::job::Jobs;
use super::session::engine_words;
use super::store::{Place, Store, store};
use crate::config::{Accept, AccessMode, CodecPref, Config, PERM_KEYS, Quality, SceneMode, ThemePref, Verify};
use crate::i18n;
use crate::service::{Status, Way};
use crate::ui::{self, Icon, Look, radius, toasts};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Section {
    #[default]
    General,
    Security,
    Network,
    Display,
    Account,
    Updates,
    About,
}

impl Section {
    const ALL: [Section; 7] = [
        Section::General,
        Section::Security,
        Section::Network,
        Section::Display,
        Section::Account,
        Section::Updates,
        Section::About,
    ];

    /// A part a custom client or the server's strategy hides.
    fn hidden(self, cfg: &Config) -> bool {
        match self {
            Section::General | Section::Updates => cfg.flag("hide-general-settings"),
            Section::Security => cfg.flag("hide-security-settings"),
            Section::Network => cfg.flag("hide-network-settings"),
            Section::Account => cfg.flag("disable-account"),
            Section::Display | Section::About => false,
        }
    }

    fn label(self) -> fn() -> SharedString {
        match self {
            Section::General => || t!("settings.general.title").into(),
            Section::Security => || t!("settings.security.title").into(),
            Section::Network => || t!("settings.network.title").into(),
            Section::Display => || t!("settings.display.title").into(),
            Section::Account => || t!("settings.account.title").into(),
            Section::Updates => || t!("update.title").into(),
            Section::About => || t!("settings.about.tab").into(),
        }
    }

    fn icon(self) -> Icon {
        match self {
            Section::General => Icon::Gear,
            Section::Security => Icon::Shield,
            Section::Network => Icon::Globe,
            Section::Display => Icon::Screens,
            Section::Account => Icon::User,
            Section::Updates => Icon::Spin,
            Section::About => Icon::Info,
        }
    }
}

#[derive(Clone, Copy)]
struct Page {
    store: Store,
    jobs: Jobs,
    toasts: ui::Toasts,
    section: Signal<Section>,
    /// The security PIN was typed while this page is open.
    unlocked: Signal<bool>,
}

pub fn settings() -> View {
    let store = store();
    let first = Section::ALL.into_iter().find(|s| !s.hidden(&store.cfg.get_untracked())).unwrap_or(Section::About);
    let page = Page {
        store,
        jobs: Jobs::new(),
        toasts: toasts(),
        section: signal(first),
        unlocked: signal(false),
    };
    // The one looked at is left for the first there is once it is hidden.
    effect(move || {
        let cfg = store.cfg.get();
        if page.section.get_untracked().hidden(&cfg) {
            let first = Section::ALL.into_iter().find(|s| !s.hidden(&cfg)).unwrap_or(Section::About);
            page.section.set(first);
        }
    });
    view()
        .flex_1()
        .min_h(px(0.0))
        .p_5()
        .child(
            ui::panel()
                .p_0()
                .gap_0()
                .flex_1()
                .min_h(px(0.0))
                .overflow_hidden()
                // Not a cover over the settings: while they are locked there is
                // nothing of them to reach, by pointer or keyboard, and whatever
                // they had open goes with them.
                .child(dynamic(move || {
                    if page.store.shut.get() { locked() } else { open(page) }
                })),
        )
}

/// The list of sections and the one chosen.
fn open(page: Page) -> View {
    view()
        .flex_1()
        .min_h(px(0.0))
        .style_when(super::shell::narrow, |s| s.flex_col())
        .style_when(|| !super::shell::narrow(), |s| s.flex_row())
        .child(sections(page))
        .child(body(page))
}

/// While someone controls this computer without leave to change its
/// settings, they can't be changed.
fn locked() -> View {
    view().flex_1().items_center().justify_center().p_6().child(
        text(|| t!("settings.lockedWhileControlled"))
            .max_w(px(360.0))
            .font_weight(FontWeight::MEDIUM)
            .test_id("settings-locked"),
    )
}

fn sections(page: Page) -> impl IntoElement {
    let cfg = page.store.cfg;
    let offered = computed(move || cfg.with(|c| Section::ALL.into_iter().filter(|s| !s.hidden(c)).collect::<Vec<_>>()));
    dynamic(move || {
        ui::sections(
            offered.get().into_iter().map(|s| (s, s.icon(), s.label())).collect(),
            move || if super::shell::narrow() { Axis::Horizontal } else { Axis::Vertical },
            move || page.section.get(),
            move |s| page.section.set(s),
        )
    })
}

fn body(page: Page) -> impl IntoElement {
    let cfg = page.store.cfg;
    let gate = computed(move || {
        cfg.get().settings_pin.is_some()
            && !page.unlocked.get()
            && matches!(page.section.get(), Section::Security | Section::Network)
    });
    // A scroll view of its own for each section, so each starts at its top:
    // keyed by the section, as the one made again by `dynamic` would take over
    // the last one's place in it.
    each(move || vec![page.section.get()], |section| *section, move |section, _| {
        let section = section.get_untracked();
        scroll().flex_1().min_w(px(0.0)).child(
            view()
                .p_6()
                .gap_6()
                .max_w(px(640.0))
                .child(when(
                    move || cfg.get().is_managed() && section != Section::About,
                    move || managed_summary(page),
                ))
                .child(dynamic(move || {
                    if gate.get() {
                        return unlock(page);
                    }
                    match section {
                        Section::General => general(page),
                        Section::Security => security(page),
                        Section::Network => network(page),
                        Section::Display => display(page),
                        Section::Account => account(page),
                        Section::Updates => view().child(updates(page)),
                        Section::About => about(page),
                    }
                })),
        )
    })
}

/// A titled group of settings.
fn group(title: impl Fn() -> SharedString + 'static) -> View {
    view().gap_3().child(ui::subtitle(title))
}

fn hint(words: impl IntoReactive<SharedString>) -> Text {
    ui::note(words)
}

/// A switch beside what it turns on.
fn toggle(
    page: Page,
    label: impl Fn() -> SharedString + Clone + 'static,
    on: impl Fn(&Config) -> bool + 'static,
    disabled: impl Fn(&Config) -> bool + 'static,
    set: impl Fn(&mut Config, bool) + 'static,
) -> View {
    let cfg = page.store.cfg;
    let control = ui::switch(label.clone(), move || on(&cfg.get()), move |next| {
        page.store.choose(|c| set(c, next));
    })
    .disabled(move || disabled(&cfg.get()));
    ui::option_row(label, control)
}

/// Buttons at the right end of a group.
fn actions() -> View {
    view().flex_row().flex_wrap().justify_end().gap_2()
}

fn managed_summary(page: Page) -> impl IntoElement {
    let cfg = page.store.cfg;
    let lines = move || {
        let cfg = cfg.get();
        let m = &cfg.managed;
        let yes = |b: bool| if b { t!("common.yes").to_string() } else { t!("common.no").to_string() };
        let mut rows: Vec<(String, String)> = Vec::new();
        if let Some(v) = m.allow_incoming {
            let v = if v { t!("settings.allowed") } else { t!("settings.turnedOff") };
            rows.push((t!("settings.incoming").into(), v.into()));
        }
        if m.accept_mode.is_some() {
            let v = match cfg.accept_mode() {
                Accept::Password => t!("settings.byPassword"),
                Accept::Click => t!("settings.byClick"),
                Accept::Both => t!("settings.byEither"),
            };
            rows.push((t!("settings.accept").into(), v.into()));
        }
        if cfg.permanent_managed {
            rows.push((t!("settings.permanent").into(), t!("org.setByOrg").into()));
        }
        if let Some(n) = m.otp_length {
            let v = if n == 0 { t!("common.off").to_string() } else { t!("settings.security.characters", count = n).into() };
            rows.push((t!("settings.otp").into(), v));
        }
        if let Some(v) = m.require_login {
            rows.push((t!("settings.loggedInOnly").into(), yes(v)));
        }
        if let Some(v) = m.allow_direct {
            let v = if v { t!("settings.allowed") } else { t!("common.off") };
            rows.push((t!("settings.directIp").into(), v.into()));
        }
        if let Some(v) = m.always_notify {
            rows.push((t!("settings.alwaysAsk").into(), yes(v)));
        }
        if m.max_quality.is_some() || m.max_fps.is_some() {
            let (quality, fps) = cfg.quality_cap();
            rows.push((t!("settings.image").into(), t!("settings.display.hostLimit", quality = quality, fps = fps).into()));
        }
        if let Some(p) = m.perms {
            let off: Vec<String> = p.fields().iter().filter(|f| !f.2).map(|f| permission(f.0)).collect();
            let v = if off.is_empty() { t!("settings.nothingHeld").to_string() } else { off.join(", ") };
            rows.push((t!("settings.notInSessions").into(), v));
        }
        if let Some(v) = m.record_incoming {
            let v = if v { t!("settings.recordYes") } else { t!("common.no") };
            rows.push((t!("settings.recordIncoming").into(), v.into()));
        }
        if let Some(v) = m.allow_privacy {
            let v = if v { t!("settings.allowed") } else { t!("settings.notAllowed") };
            rows.push((t!("perm.privacyMode").into(), v.into()));
        }
        // Options fixed by the custom client or the strategy (passwords not shown).
        let fixed = cfg.fixed_options();
        if !fixed.is_empty() {
            let list: Vec<String> = fixed
                .iter()
                .map(|(k, v)| if k.contains("password") { format!("{k} = ••••") } else { format!("{k} = {v}") })
                .collect();
            rows.push((t!("settings.other").into(), list.join(", ")));
        }
        if cfg.locked() {
            rows.push((t!("settings.title", app = super::brand::name()).into(), t!("settings.locked").into()));
        }
        rows
    };
    group(|| t!("org.managedRow").into())
        .child(hint(move || if cfg.get().locked() { t!("org.lockedNotice") } else { t!("org.partialNotice") }))
        .child(dynamic(move || view().gap_1().children(lines().into_iter().map(|(k, v)| pair(k, v)))))
        .child(ui::separator())
}

/// A name and what it is.
fn pair(name: impl IntoReactive<SharedString>, value: impl Into<SharedString>) -> View {
    view()
        .flex_row()
        .gap_3()
        .child(hint(name).w(px(190.0)).flex_none())
        .child(text(value.into()).flex_1().min_w(px(0.0)).text_size(px(13.0)))
}

/// The words for a permission's field.
fn permission(field: &str) -> String {
    match field {
        "view" => t!("perm.field.screen"),
        "input" => t!("perm.field.input"),
        "clipboard" => t!("perm.clipboard"),
        "file_transfer" => t!("perm.files"),
        "tunnel" => t!("perm.field.tunnels"),
        "audio" => t!("perm.field.audio"),
        "actions" => t!("perm.field.actions"),
        "recording" => t!("perm.recording"),
        "privacy" => t!("perm.field.privacy"),
        "terminal" => t!("peer.terminal"),
        "camera" => t!("perm.field.camera"),
        "block_input" => t!("perm.field.blockInput"),
        "remote_config" => t!("perm.field.changeSettings"),
        "printer" => t!("perm.printer"),
        _ => return field.to_string(),
    }
    .into()
}

fn unlock(page: Page) -> View {
    let pin = signal(String::new());
    let go = move || {
        if page.store.cfg.get_untracked().pin_ok(&pin.get_untracked()) {
            page.unlocked.set(true);
        } else {
            // Empty for the next try.
            pin.set(String::new());
            page.toasts.say(t!("settings.security.wrongPin"));
        }
    };
    group(|| t!("settings.security.unlockTitle").into())
        .child(hint(|| t!("settings.security.unlockHint")))
        .child(
            ui::text_box(pin)
                .masked(true)
                .label(|| t!("settings.security.pin"))
                .placeholder(|| t!("settings.security.pin"))
                .test_id("pin-unlock")
                .on_submit(move |_: &str| go()),
        )
        .child(actions().child(ui::button(Look::Primary, || t!("settings.security.unlock"), go)))
}

fn general(page: Page) -> View {
    view()
        .gap_6()
        .child(appearance(page))
        .child(service(page))
        .child(windows(page))
        .child(notes(page))
        .child(recordings(page))
}

fn appearance(page: Page) -> impl IntoElement {
    let cfg = page.store.cfg;
    let themes: Vec<(ThemePref, fn() -> SharedString)> = vec![
        (ThemePref::Light, || t!("settings.general.light").into()),
        (ThemePref::Dark, || t!("settings.general.dark").into()),
        (ThemePref::System, || t!("settings.general.followSystem").into()),
    ];
    let scenes: Vec<(SceneMode, fn() -> SharedString)> = vec![
        (SceneMode::Full, || t!("settings.general.sceneFull").into()),
        (SceneMode::Still, || t!("settings.general.sceneStill").into()),
        (SceneMode::Off, || t!("common.off").into()),
    ];
    let languages = move || {
        let mut list: Vec<(SharedString, SharedString)> = vec![("system".into(), t!("common.systemDefault").into())];
        list.extend(i18n::LANGS.iter().map(|l| (l.code.into(), l.name.into())));
        list
    };
    view()
        .gap_4()
        .child(group(|| t!("settings.general.theme").into()).child(ui::choice(
            themes,
            move || cfg.get().theme,
            move |v| {
                if page.store.choose(|c| c.theme = v) {
                    super::apply_theme(v);
                }
            },
            || false,
        )))
        .child(
            group(|| t!("settings.general.scene").into())
                .child(ui::choice(
                    scenes,
                    move || cfg.get().scene,
                    move |v| {
                        page.store.choose(|c| c.scene = v);
                    },
                    // The saved choice stays for a computer that can draw it.
                    move || !page.store.graphics.get().plate(),
                ))
                .child(when(
                    move || !page.store.graphics.get().plate(),
                    || hint(|| t!("settings.general.sceneNoCard")).test_id("scene-no-card"),
                )),
        )
        .child(group(|| t!("settings.general.language").into()).child(ui::pick(
            || t!("settings.general.language").into(),
            languages,
            move || match cfg.get().language.as_str() {
                "" => "system".into(),
                code => code.to_string().into(),
            },
            move |code| {
                let code = if code == "system" { String::new() } else { code.to_string() };
                if page.store.choose(|c| c.language = code.clone()) {
                    super::speak(&code);
                }
            },
        )))
}

/// What changing the service takes.
#[derive(Clone, Copy)]
enum Change {
    On,
    Off,
    /// This copy moves to where a service may run from, and it is turned on
    /// there.
    Move,
}

impl Change {
    fn run(self) -> anyhow::Result<()> {
        #[cfg(windows)]
        return match self {
            Change::On => crate::service::run_elevated("install"),
            Change::Off => crate::service::run_elevated("uninstall"),
            Change::Move => crate::service::move_to_everyone(),
        };
        #[cfg(not(windows))]
        match self {
            Change::Off => crate::service::uninstall().map(drop),
            // Only Windows has copies that move.
            Change::On | Change::Move => crate::service::install().map(drop),
        }
    }
}

fn service(page: Page) -> impl IntoElement {
    let cfg = page.store.cfg;
    let found = signal(None::<(Status, Way)>);
    let busy = signal(false);
    // The question before this copy moves for everyone.
    let moving = signal(false);
    let core = page.store.core();
    let refresh = {
        let core = core.clone();
        move || {
            let engine = core.clone();
            page.jobs.run(&core, async move { tokio::task::spawn_blocking(move || crate::service::look(&engine)).await.ok() }, move |r| {
                busy.set(false);
                found.set(Some(r.flatten().unwrap_or_default()));
            });
        }
    };
    refresh();
    let installed = move || found.get().is_some_and(|f| f.0.installed);
    let way = move || found.get().map(|f| f.1).unwrap_or_default();
    let change = {
        let core = core.clone();
        let refresh = refresh.clone();
        move |what: Change| {
            busy.set(true);
            let refresh = refresh.clone();
            page.jobs.run(&core, async move { tokio::task::spawn_blocking(move || what.run()).await }, move |r| {
                match r {
                    Some(Ok(Ok(()))) => page.toasts.say(match what {
                        Change::Off => t!("service.removed"),
                        _ => t!("service.nowStarts", app = super::brand::name()),
                    }),
                    Some(Ok(Err(e))) => page.toasts.say(format!("{e:#}")),
                    _ => {}
                }
                refresh();
            });
        }
    };
    // Turns it on, or sets it up again: by way of an install for everyone
    // where this copy is no place to run a service from.
    let turn_on = {
        let change = change.clone();
        move || match way() {
            Way::Here => change(Change::On),
            Way::ForEveryone => moving.set(true),
            // Nothing moves, so there is nothing to ask before Windows does.
            Way::Again => change(Change::Move),
            Way::Installer => page.toasts.say(t!("settings.general.serviceNeedsInstall", app = super::brand::name())),
        }
    };
    let may = move || !busy.get_untracked() && page.store.may_change();
    let set = {
        let (change, turn_on) = (change.clone(), turn_on.clone());
        move |on: bool| {
            if !may() {
                return;
            }
            if on {
                turn_on();
            } else {
                change(Change::Off);
            }
        }
    };
    let again = move || {
        if may() {
            turn_on();
        }
    };
    let confirm = move || {
        moving.set(false);
        if may() {
            change(Change::Move);
        }
    };
    let dialog = ui::dialog(
        move || moving.get(),
        move || moving.set(false),
        || t!("settings.general.serviceMoveTitle", app = super::brand::name()).into(),
        move || {
            view()
                .gap_3()
                .child(hint(|| t!("settings.general.serviceMoveBody", app = super::brand::name())))
                .child(
                    actions()
                        .child(ui::button(Look::Quiet, || t!("common.cancel"), move || moving.set(false)))
                        .child(ui::button(Look::Primary, || t!("settings.general.serviceMoveConfirm"), confirm.clone())),
                )
        },
    );
    let how: fn() -> SharedString = if cfg!(target_os = "linux") {
        || t!("settings.general.systemdService").into()
    } else if cfg!(target_os = "macos") {
        || t!("settings.general.launchAgent").into()
    } else {
        || t!("settings.general.windowsService").into()
    };
    let host = core.host_mode;
    let panel = when(
        move || !cfg.get().flag("disable-installation"),
        move || {
            let control = ui::switch(|| t!("settings.general.asService").into(), installed, set.clone())
                .disabled(move || busy.get() || found.get().is_none() || cfg.get().locked());
            let again = again.clone();
            group(|| t!("settings.general.startWithSystem").into())
                .child(ui::option_row(|| t!("settings.general.asService"), control))
                .child(hint(how))
                .child(hint(move || match found.get().map(|f| (f.0.installed, f.0.running)) {
                    None => t!("common.working"),
                    _ if busy.get() => t!("common.working"),
                    Some((false, _)) => t!("settings.general.notInstalled"),
                    Some((true, true)) => t!("settings.general.running"),
                    _ => t!("settings.general.stopped"),
                }))
                .child(when(move || found.get().is_some_and(|f| f.0.exposed), move || {
                    let again = again.clone();
                    view()
                        .gap_2()
                        .child(hint(|| t!("settings.general.serviceExposed", app = super::brand::name())).text_color(move || theme().destructive))
                        .child(when(move || way() != Way::Installer, move || {
                            let button = ui::button(Look::Soft, || t!("settings.general.serviceAgain"), again.clone());
                            actions().child(button.disabled(move || busy.get() || cfg.get().locked()))
                        }))
                        .child(when(move || way() == Way::Installer, || hint(|| t!("settings.general.serviceNeedsInstall", app = super::brand::name()))))
                }))
                .child(when(move || !host, || hint(|| t!("settings.general.sharedElsewhere", app = super::brand::name()))))
                .child(when(move || cfg.get().permanent.is_none(), || hint(|| t!("settings.general.needPassword"))))
        },
    );
    view().child(panel).child(dialog)
}

fn windows(page: Page) -> impl IntoElement {
    group(|| t!("settings.general.remoteWindows").into())
        .child(toggle(
            page,
            || t!("settings.general.newWindow").into(),
            |c| c.new_window,
            Config::locked,
            |c, on| c.new_window = on,
        ))
        .child(toggle(
            page,
            || t!("settings.general.separateDisplays").into(),
            |c| c.displays_in_windows,
            Config::locked,
            |c, on| c.displays_in_windows = on,
        ))
}

fn notes(page: Page) -> impl IntoElement {
    let cfg = page.store.cfg;
    group(|| t!("settings.general.sessionNotes").into())
        .child(toggle(
            page,
            || t!("settings.general.askNote").into(),
            |c| c.ask_for_note(),
            |c| c.locked() || c.managed.ask_for_note.is_some(),
            |c, on| c.ask_for_note = on,
        ))
        .child(hint(|| t!("settings.general.notesHint")))
        .child(when(move || cfg.get().managed.ask_for_note.is_some(), || ui::managed(|| t!("org.setByOrgSentence"))))
}

fn recordings(page: Page) -> impl IntoElement {
    let cfg = page.store.cfg;
    let folder = crate::recording::dir().display().to_string();
    group(|| t!("settings.general.recordings").into())
        .child(hint(|| t!("settings.general.recordingsHint", format = super::brand::name())))
        .child(when(move || cfg.get().record_incoming(), || hint(|| t!("settings.general.orgRecords"))))
        .child(
            text(folder)
                .px_3()
                .py_2()
                .rounded(px(radius::INNER))
                .bg(move || theme().secondary)
                .text_size(px(13.0))
                .truncate(),
        )
        .child(
            actions()
                .child(ui::button(Look::Soft, || t!("settings.general.openFolder"), move || {
                    if let Err(e) = crate::recording::open_folder(&crate::recording::dir()) {
                        page.toasts.say(format!("{e:#}"));
                    }
                }))
                .child(ui::button(Look::Soft, || t!("settings.general.showRecordings"), move || {
                    page.store.place.set(Place::Recordings);
                })),
        )
}

fn updates(page: Page) -> impl IntoElement {
    let cfg = page.store.cfg;
    let allowed = move || crate::update::allowed(&cfg.get());
    group(|| t!("update.title").into())
        .child(hint(|| t!("update.thisVersion", version = crate::update::current())))
        .child(when(allowed, move || {
            view()
                .gap_3()
                .child(toggle(
                    page,
                    || t!("update.onStartup").into(),
                    |c| c.check_updates,
                    |_| false,
                    |c, on| c.check_updates = on,
                ))
                .child(when(
                    || cfg!(windows) && crate::update::installed(),
                    move || {
                        view()
                            .gap_2()
                            .child(toggle(
                                page,
                                || t!("update.automatic").into(),
                                |c| c.auto_update,
                                |_| false,
                                |c, on| c.auto_update = on,
                            ))
                            .child(hint(|| t!("update.automaticHint")))
                    },
                ))
                .child(actions().child(ui::button(Look::Soft, || t!("update.check"), move || {
                    super::updates::check(page.store, true)
                })))
        }))
        .child(when(move || !allowed(), || hint(|| t!("update.byOrg"))))
}

fn security(page: Page) -> View {
    let cfg = page.store.cfg;
    view()
        .gap_6()
        .child(access(page))
        .child(approval(page))
        .child(verification(page))
        .child(permanent_password(page))
        .child(one_time(page))
        .child(two_step(page))
        .child(incoming(page))
        .child(whitelist(page))
        .child(default_password(page))
        .child(when(move || !cfg.get().flag("disable-unlock-pin"), move || pin(page)))
}

fn access(page: Page) -> impl IntoElement {
    let cfg = page.store.cfg;
    let fixed = move || cfg.get().locked() || cfg.get().option_fixed("access-mode").is_some();
    let modes: Vec<(AccessMode, fn() -> SharedString)> = vec![
        (AccessMode::Full, || t!("settings.security.accessFull").into()),
        (AccessMode::View, || t!("settings.security.accessView").into()),
        (AccessMode::Custom, || t!("settings.security.accessCustom").into()),
    ];
    group(|| t!("perm.title").into())
        .child(ui::choice(modes, move || cfg.get().access_mode, move |mode| {
            if !(cfg.get_untracked().locked() || cfg.get_untracked().option_fixed("access-mode").is_some()) {
                page.store.choose(|c| c.access_mode = mode);
            }
        }, fixed))
        .child(when(
            move || cfg.get().access_mode == AccessMode::Custom,
            move || {
                let names: Vec<&'static str> =
                    cfg.get_untracked().own_perms.fields().into_iter().map(|f| f.0).filter(|n| *n != "view").collect();
                view().gap_2().pl_4().children(names.into_iter().map(move |name| {
                    toggle(
                        page,
                        move || permission(name).into(),
                        move |c| c.own_perms.fields().iter().any(|f| f.0 == name && f.2),
                        move |c| c.locked() || PERM_KEYS.iter().any(|(k, f)| *f == name && c.option_fixed(k).is_some()),
                        move |c, on| {
                            c.own_perms.set(name, on);
                        },
                    )
                }))
            },
        ))
        .child(when(
            move || fixed() && !cfg.get().locked(),
            || ui::managed(|| t!("settings.security.managedPermissions")),
        ))
}

fn approval(page: Page) -> impl IntoElement {
    let cfg = page.store.cfg;
    let fixed = move || cfg.get().locked() || cfg.get().managed.accept_mode.is_some();
    let modes = || {
        vec![
            (SharedString::from("password"), SharedString::from(t!("settings.security.viaPassword"))),
            ("click".into(), t!("settings.security.viaClick").into()),
            ("both".into(), t!("settings.security.viaBoth").into()),
        ]
    };
    group(|| t!("settings.security.acceptIncoming").into())
        .child(ui::pick(
            || t!("settings.security.acceptIncoming").into(),
            modes,
            move || {
                match cfg.get().accept_mode() {
                    Accept::Password => "password",
                    Accept::Click => "click",
                    Accept::Both => "both",
                }
                .into()
            },
            move |v| {
                let c = cfg.get_untracked();
                if c.locked() || c.managed.accept_mode.is_some() {
                    return;
                }
                let mode = match v {
                    "password" => Accept::Password,
                    "click" => Accept::Click,
                    _ => Accept::Both,
                };
                page.store.choose(|c| c.accept = mode);
            },
        ).disabled(fixed))
        .child(hint(|| t!("settings.security.windowClosedHint")))
        .child(when(fixed, || ui::managed(|| t!("settings.security.managedAccept"))))
}

fn verification(page: Page) -> impl IntoElement {
    let cfg = page.store.cfg;
    let ways = || {
        vec![
            (SharedString::from("otp"), SharedString::from(t!("settings.security.useOtp"))),
            ("permanent".into(), t!("settings.security.usePermanent").into()),
            ("both".into(), t!("settings.security.bothPasswords").into()),
        ]
    };
    group(|| t!("settings.security.verification").into()).child(ui::pick(
        || t!("settings.security.verification").into(),
        ways,
        move || {
            match cfg.get().verify {
                Verify::OneTime => "otp",
                Verify::Permanent => "permanent",
                Verify::Both => "both",
            }
            .into()
        },
        move |v| {
            if cfg.get_untracked().locked() {
                return;
            }
            let way = match v {
                "otp" => Verify::OneTime,
                "permanent" => Verify::Permanent,
                _ => Verify::Both,
            };
            page.store.choose(|c| c.verify = way);
        },
    ).disabled(move || cfg.get().locked()))
}

fn permanent_password(page: Page) -> impl IntoElement {
    let cfg = page.store.cfg;
    let (first, second) = (signal(String::new()), signal(String::new()));
    let set = move || {
        let (a, b) = (first.get_untracked(), second.get_untracked());
        if a.chars().count() < 6 {
            return page.toasts.say(t!("settings.security.passwordShort"));
        }
        if a != b {
            return page.toasts.say(t!("settings.security.passwordMismatch"));
        }
        first.set(String::new());
        second.set(String::new());
        if page.store.choose(|c| c.set_permanent(Some(&a))) {
            page.toasts.say(t!("settings.security.passwordSaved"));
        }
    };
    let state = computed(move || {
        let c = cfg.get();
        if c.permanent_managed {
            0
        } else if c.locked() || c.flag("disable-change-permanent-password") {
            1
        } else {
            2
        }
    });
    group(|| t!("settings.permanent").into()).child(dynamic(move || match state.get() {
        0 => view()
            .gap_2()
            .child(hint(|| t!("settings.security.orgPermanent")))
            .child(ui::managed(|| t!("settings.security.managedPermanent"))),
        1 => view()
            .gap_2()
            .child(hint(move || {
                if cfg.get().permanent.is_some() { t!("settings.security.passwordIsSet") } else { t!("settings.security.noPassword") }
            }))
            .child(ui::managed(|| t!("settings.security.managed"))),
        _ => view()
            .gap_3()
            .child(hint(move || {
                if cfg.get().permanent.is_some() {
                    t!("settings.security.passwordSetHint")
                } else {
                    t!("settings.security.passwordUnsetHint")
                }
            }))
            .child(
                ui::text_box(first)
                    .masked(true)
                    .label(|| t!("settings.security.password"))
                    .placeholder(|| t!("settings.security.password"))
                    .test_id("permanent-password"),
            )
            .child(
                ui::text_box(second)
                    .masked(true)
                    .label(|| t!("settings.security.confirmPassword"))
                    .placeholder(|| t!("settings.security.confirmPassword"))
                    .test_id("permanent-password-again")
                    .on_submit(move |_: &str| set()),
            )
            .child(
                actions()
                    .child(when(
                        move || cfg.get().permanent.is_some(),
                        move || {
                            ui::button(Look::Danger, || t!("peer.remove"), move || {
                                if page.store.choose(|c| c.set_permanent(None)) {
                                    page.toasts.say(t!("settings.security.passwordRemoved"));
                                }
                            })
                            .test_id("remove-permanent-password")
                        },
                    ))
                    .child(ui::button(Look::Primary, || t!("common.set"), set).test_id("set-permanent-password")),
            ),
    }))
}

/// Settings are locked, or there is no one-time password to set anything about.
fn no_one_time(c: &Config) -> bool {
    c.locked() || c.managed.otp_length == Some(0)
}

fn one_time(page: Page) -> impl IntoElement {
    let cfg = page.store.cfg;
    let lengths: Vec<(usize, fn() -> SharedString)> = vec![
        (6, || t!("settings.security.characters", count = 6).into()),
        (8, || t!("settings.security.characters", count = 8).into()),
        (10, || t!("settings.security.characters", count = 10).into()),
    ];
    let lengths = stored(lengths);
    group(|| t!("settings.otp").into())
        .child(hint(move || {
            let c = cfg.get();
            if c.managed.otp_length == Some(0) {
                t!("settings.security.otpOffByOrg")
            } else if c.otp_length() == 0 {
                t!("settings.security.onlyPermanent")
            } else {
                t!("settings.security.otpRenews", length = c.otp_length())
            }
        }))
        .child(when(
            move || cfg.get().verify.one_time(),
            move || {
                view()
                    .gap_3()
                    .child(ui::choice(lengths.get(), move || cfg.get().otp_length(), move |len| {
                        let c = cfg.get_untracked();
                        if !(c.locked() || c.managed.otp_length.is_some()) {
                            page.store.choose(|c| c.otp_len = len as u8);
                        }
                    }, move || cfg.get().locked() || cfg.get().managed.otp_length.is_some()))
                    .child(toggle(
                        page,
                        || t!("settings.security.numbersOnly").into(),
                        |c| c.otp_digits,
                        no_one_time,
                        |c, on| c.otp_digits = on,
                    ))
                    .child(actions().child(
                        ui::button(Look::Soft, || t!("settings.security.makeOtpNow"), move || {
                            if no_one_time(&cfg.get_untracked()) || !page.store.may_change() {
                                return;
                            }
                            page.store.core().new_otp();
                            page.store.refresh();
                            page.toasts.say(t!("settings.security.otpMade"));
                        })
                        .disabled(move || no_one_time(&cfg.get()))
                        .test_id("make-otp"),
                    ))
            },
        ))
        .child(when(
            move || cfg.get().managed.otp_length.is_some(),
            || ui::managed(|| t!("settings.security.otpLengthManaged")),
        ))
}

/// The key of an authenticator app being set up, as a picture to scan.
fn qr(data: &str) -> View {
    use qrcode::{Color, EcLevel, QrCode};
    let Ok(code) = QrCode::with_error_correction_level(data.as_bytes(), EcLevel::M) else { return view() };
    let width = code.width();
    let mut path = String::new();
    for (i, color) in code.to_colors().into_iter().enumerate() {
        if color == Color::Dark {
            path.push_str(&format!("M{} {}h1v1h-1z", i % width, i / width));
        }
    }
    // A quiet zone around it, as scanners need.
    let markup = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"-4 -4 {0} {0}\"><path fill=\"#000\" d=\"{path}\"/></svg>",
        width + 8
    );
    view()
        .self_center()
        .rounded(px(radius::INNER))
        .bg(AdaptiveColor::from(nsh_core::Color::rgba(255, 255, 255, 255)))
        .child(svg(ImageSrc::svg_markup(&markup)).size(px(190.0)))
}

fn two_step(page: Page) -> impl IntoElement {
    let cfg = page.store.cfg;
    let secret = signal(None::<String>);
    let code = signal(String::new());
    let cancel = move || {
        secret.set(None);
        code.set(String::new());
    };
    let turn_on = move || {
        let Some(key) = secret.get_untracked() else { return };
        let now = crate::recording::now_unix();
        let Some(step) = orbitdesk_proto::totp::totp_verify(&key, &code.get_untracked(), now, 0) else {
            return page.toasts.say(t!("settings.twoStep.wrongCode"));
        };
        let turned_on = page.store.choose(|c| {
            c.two_factor = Some(key);
            c.two_factor_step = step;
            c.trusted.clear();
        });
        if turned_on {
            cancel();
            page.toasts.say(t!("settings.twoStep.on"));
        }
    };
    let state = computed(move || {
        let c = cfg.get();
        if c.locked() {
            0
        } else if secret.get().is_some() {
            1
        } else if c.two_factor.is_none() {
            2
        } else {
            3
        }
    });
    group(|| t!("settings.twoStep.title").into())
        .child(hint(move || {
            if cfg.get().two_factor.is_some() { t!("settings.twoStep.onHint") } else { t!("settings.twoStep.hint") }
        }))
        .child(dynamic(move || match state.get() {
            1 => {
                let key = secret.get_untracked().unwrap_or_default();
                let id = page.store.id.get_untracked();
                let label = if id.is_empty() { "Orbitdesk".into() } else { orbitdesk_proto::id::pretty(&id) };
                let uri = orbitdesk_proto::totp::otpauth_uri("Orbitdesk", &label, &key);
                let spaced =
                    key.as_bytes().chunks(4).map(|c| String::from_utf8_lossy(c).into_owned()).collect::<Vec<_>>().join(" ");
                view()
                    .gap_3()
                    .child(hint(|| t!("settings.twoStep.scan")))
                    .child(qr(&uri))
                    .child(text(spaced).self_center().tabular_nums())
                    .child(
                        ui::text_box(code)
                            .label(|| t!("settings.twoStep.code"))
                            .placeholder(|| t!("settings.twoStep.code"))
                            .test_id("two-step-code")
                            .on_submit(move |_: &str| turn_on()),
                    )
                    .child(
                        actions()
                            .child(ui::button(Look::Quiet, || t!("common.cancel"), cancel))
                            .child(ui::button(Look::Primary, || t!("settings.twoStep.turnOn"), turn_on)),
                    )
            }
            2 => view().child(actions().child(ui::button(Look::Primary, || t!("settings.twoStep.setUp"), move || {
                secret.set(Some(orbitdesk_proto::totp::new_totp_secret()));
            }))),
            3 => trusted_devices(page),
            _ => view(),
        }))
}

fn trusted_devices(page: Page) -> View {
    let cfg = page.store.cfg;
    // The time is read when the list changes, not when the page opened: a
    // device trusted since would have a day too many.
    let trusted = computed(move || {
        let now = crate::recording::now_unix();
        cfg.get().trusted.iter().filter(|d| d.until > now).cloned().collect::<Vec<_>>()
    });
    view()
        .gap_2()
        .child(text(|| t!("settings.twoStep.devices")).font_weight(FontWeight::MEDIUM))
        .child(when(move || trusted.with(|t| t.is_empty()), || hint(|| t!("settings.twoStep.noDevices"))))
        .child(dynamic(move || {
            let now = crate::recording::now_unix();
            view().gap_1().children(trusted.get().into_iter().map(move |d| {
                let days = d.until.saturating_sub(now).div_ceil(86_400);
                let name = match &d.id {
                    Some(id) => format!("{} ({})", d.name, orbitdesk_proto::id::pretty(id)),
                    None => d.name.clone(),
                };
                let key = d.key.clone();
                view()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(text(name).flex_1().min_w(px(0.0)))
                    .child(hint(t!("settings.twoStep.daysLeft", count = days).to_string()))
                    .child(ui::button(Look::Quiet, || t!("peer.remove"), move || {
                        let key = key.clone();
                        page.store.choose(|c| c.trusted.retain(|d| d.key != key));
                    }))
            }))
        }))
        .child(
            actions()
                .child(when(
                    move || trusted.with(|t| !t.is_empty()),
                    move || {
                        ui::button(Look::Soft, || t!("settings.twoStep.removeAll"), move || {
                            if page.store.choose(|c| c.trusted.clear()) {
                                page.toasts.say(t!("settings.twoStep.devicesRemoved"));
                            }
                        })
                    },
                ))
                .child(ui::button(Look::Danger, || t!("settings.security.turnOff"), move || {
                    let turned_off = page.store.choose(|c| {
                        c.two_factor = None;
                        c.two_factor_step = 0;
                        c.trusted.clear();
                    });
                    if turned_off {
                        page.toasts.say(t!("settings.twoStep.off"));
                    }
                })),
        )
}

fn incoming(page: Page) -> impl IntoElement {
    let cfg = page.store.cfg;
    let minutes: Vec<(u16, fn() -> SharedString)> = vec![
        (5, || t!("settings.security.minutes", count = 5).into()),
        (10, || t!("settings.security.minutes", count = 10).into()),
        (30, || t!("settings.security.minutes", count = 30).into()),
        (60, || t!("settings.security.minutes", count = 60).into()),
    ];
    let minutes = stored(minutes);
    group(|| t!("settings.incoming").into())
        .child(toggle(
            page,
            || t!("settings.security.whileOpen", app = super::brand::name()).into(),
            |c| c.only_window_open,
            Config::locked,
            |c, on| c.only_window_open = on,
        ))
        .child(when(
            || cfg!(target_os = "linux"),
            move || {
                toggle(
                    page,
                    || t!("settings.security.linuxHeadless").into(),
                    |c| c.linux_headless,
                    |c| c.locked() || c.option_fixed("allow-linux-headless").is_some(),
                    |c, on| c.linux_headless = on,
                )
            },
        ))
        .child(toggle(
            page,
            || t!("settings.security.idleClose").into(),
            |c| c.idle_minutes > 0,
            Config::locked,
            |c, on| c.idle_minutes = if on { 10 } else { 0 },
        ))
        .child(when(
            move || cfg.get().idle_minutes > 0,
            move || {
                ui::choice(minutes.get(), move || cfg.get().idle_minutes, move |m| {
                    if !cfg.get_untracked().locked() {
                        page.store.choose(|c| c.idle_minutes = m);
                    }
                }, move || cfg.get().locked())
            },
        ))
}

fn whitelist(page: Page) -> impl IntoElement {
    let cfg = page.store.cfg;
    let list = signal(cfg.get_untracked().ip_whitelist.join(", "));
    let save = move || {
        let typed = list.get_untracked();
        match orbitdesk_proto::ipmatch::parse_list(typed.split([',', ' ', '\n'])) {
            Ok(w) => {
                let on = !w.is_empty();
                if page.store.choose(|c| c.ip_whitelist = w) {
                    page.toasts.say(if on {
                        t!("settings.security.whitelistSaved")
                    } else {
                        t!("settings.security.whitelistOff")
                    });
                }
            }
            Err(e) => page.toasts.say(engine_words(&e)),
        }
    };
    let fixed = move || cfg.get().locked() || cfg.get().managed.ip_whitelist.is_some();
    group(|| t!("settings.security.whitelist").into())
        .child(hint(move || {
            let c = cfg.get();
            if c.ip_whitelist().is_empty() {
                t!("settings.security.whitelistOpen")
            } else {
                t!("settings.security.whitelistOnly", list = c.ip_whitelist().join(", "))
            }
        }))
        .child(when(fixed, || ui::managed(|| t!("settings.security.whitelistManaged"))))
        .child(when(move || !fixed(), move || {
            view()
                .gap_3()
                .child(
                    ui::text_box(list)
                        .label(|| t!("settings.security.whitelist"))
                        .placeholder("192.168.1.0/24, 10.0.0.5")
                        .test_id("whitelist")
                        .on_submit(move |_: &str| save()),
                )
                .child(
                    actions()
                        .child(when(
                            move || !cfg.get().ip_whitelist.is_empty(),
                            move || {
                                ui::button(Look::Soft, || t!("settings.security.turnOff"), move || {
                                    if page.store.choose(|c| c.ip_whitelist.clear()) {
                                        list.set(String::new());
                                        page.toasts.say(t!("settings.security.whitelistOff"));
                                    }
                                })
                            },
                        ))
                        .child(ui::button(Look::Primary, || t!("common.save"), save)),
                )
        }))
}

fn default_password(page: Page) -> impl IntoElement {
    let cfg = page.store.cfg;
    let password = signal(String::new());
    let set = move || {
        let p = password.get_untracked().trim().to_string();
        if p.is_empty() {
            return;
        }
        password.set(String::new());
        if page.store.choose(|c| c.default_password = p) {
            page.toasts.say(t!("settings.security.defaultPasswordSaved"));
        }
    };
    group(|| t!("settings.security.defaultPassword").into())
        .child(hint(move || {
            if cfg.get().default_password.is_empty() {
                t!("settings.security.defaultPasswordHint")
            } else {
                t!("settings.security.defaultPasswordSet")
            }
        }))
        .child(
            ui::text_box(password)
                .masked(true)
                .label(|| t!("settings.security.defaultPassword"))
                .placeholder(|| t!("settings.security.password"))
                .test_id("default-password")
                .on_submit(move |_: &str| set()),
        )
        .child(
            actions()
                .child(when(
                    move || !cfg.get().default_password.is_empty(),
                    move || {
                        ui::button(Look::Soft, || t!("peer.remove"), move || {
                            if page.store.choose(|c| c.default_password.clear()) {
                                password.set(String::new());
                                page.toasts.say(t!("settings.security.defaultPasswordRemoved"));
                            }
                        })
                            .test_id("remove-default-password")
                    },
                ))
                .child(ui::button(Look::Primary, || t!("common.set"), set)),
        )
}

fn pin(page: Page) -> impl IntoElement {
    let cfg = page.store.cfg;
    let (first, second) = (signal(String::new()), signal(String::new()));
    let set = move || {
        let (a, b) = (first.get_untracked().trim().to_string(), second.get_untracked().trim().to_string());
        if a.chars().count() < 4 {
            return page.toasts.say(t!("settings.security.pinShort"));
        }
        if a != b {
            return page.toasts.say(t!("settings.security.pinMismatch"));
        }
        first.set(String::new());
        second.set(String::new());
        if page.store.may_change() {
            // Whoever set it is not asked for it on this page.
            page.unlocked.set(true);
            page.store.change(|c| c.set_pin(Some(&a)));
            page.toasts.say(t!("settings.security.pinSaved"));
        }
    };
    group(|| t!("settings.security.pinTitle").into())
        .child(hint(move || {
            if cfg.get().settings_pin.is_some() { t!("settings.security.pinIsSet") } else { t!("settings.security.pinUnset") }
        }))
        .child(when(move || !cfg.get().locked(), move || {
            view()
                .gap_3()
                .child(
                    ui::text_box(first)
                        .masked(true)
                        .label(|| t!("settings.security.pin"))
                        .placeholder(|| t!("settings.security.pin"))
                        .test_id("new-pin"),
                )
                .child(
                    ui::text_box(second)
                        .masked(true)
                        .label(|| t!("settings.security.confirmPin"))
                        .placeholder(|| t!("settings.security.confirmPin"))
                        .test_id("new-pin-again")
                        .on_submit(move |_: &str| set()),
                )
                .child(
                    actions()
                        .child(when(
                            move || cfg.get().settings_pin.is_some(),
                            move || {
                                ui::button(Look::Soft, || t!("peer.remove"), move || {
                                    if page.store.choose(|c| c.set_pin(None)) {
                                        page.toasts.say(t!("settings.security.pinRemoved"));
                                    }
                                })
                                .test_id("remove-pin")
                            },
                        ))
                        .child(ui::button(Look::Primary, || t!("common.set"), set)),
                )
        }))
}

fn network(page: Page) -> View {
    let cfg = page.store.cfg;
    view()
        .gap_6()
        .child(when(move || !cfg.get().flag("hide-server-settings"), move || server(page)))
        .child(lan(page))
        .child(when(move || !cfg.get().flag("hide-proxy-settings"), move || proxy(page)))
}

fn server(page: Page) -> impl IntoElement {
    let cfg = page.store.cfg;
    let address = signal(cfg.get_untracked().server.clone());
    // A server set from elsewhere (the command line, say) shows at once.
    let saved = computed(move || cfg.with(|c| c.server.clone()));
    effect(move || address.set(saved.get()));
    let locked = move || cfg.get().locked();
    let save = move |server: String| {
        address.set(server.clone());
        if page.store.choose(|c| c.server = server) {
            page.store.core().reconnect();
            page.toasts.say(t!("settings.network.saved"));
        }
    };
    let apply = move || {
        if !cfg.get_untracked().locked() {
            save(address.get_untracked().trim().to_string());
        }
    };
    group(|| t!("settings.network.idServer").into())
        .child(hint(|| t!("settings.network.serverHint")))
        .child(
            ui::text_box(address)
                .label(|| t!("settings.network.idServer"))
                .placeholder("ws://server:21114")
                .readonly(locked)
                .test_id("server")
                .on_submit(move |_: &str| apply()),
        )
        .child(when(locked, || ui::managed(|| t!("settings.network.serverManaged"))))
        .child(
            actions()
                .child(ui::button(Look::Quiet, || t!("settings.network.export"), move || {
                    let _ = set_clipboard_text(cfg.get_untracked().server_config_string());
                    page.toasts.say(t!("settings.network.exported"));
                }))
                .child(
                    ui::button(Look::Quiet, || t!("settings.network.import"), move || {
                        let read = clipboard_text();
                        page.jobs.later(async move {
                            let text = read.await;
                            match Config::parse_server_config(&text) {
                                Some(server) => save(server),
                                None => page.toasts.say(t!("settings.network.nothingToImport")),
                            }
                        });
                    })
                    .disabled(locked),
                )
                .child(ui::button(Look::Primary, || t!("common.apply"), apply).disabled(locked)),
        )
}

fn lan(page: Page) -> impl IntoElement {
    let cfg = page.store.cfg;
    let direct_fixed =
        |c: &Config| c.locked() || c.managed.allow_direct == Some(false) || !c.incoming_allowed();
    group(|| t!("settings.network.local").into())
        .child(toggle(
            page,
            || t!("settings.network.directIp").into(),
            |c| c.direct_on(),
            direct_fixed,
            |c, on| c.direct_access = on,
        ))
        .child(hint(move || t!("settings.network.directIpHint", port = cfg.get().direct_port)))
        .child(when(move || direct_fixed(&cfg.get()), || ui::managed(|| t!("settings.network.directIpManaged"))))
        .child(toggle(
            page,
            || t!("settings.network.discoverable").into(),
            |c| c.lan_discovery,
            Config::locked,
            |c, on| c.lan_discovery = on,
        ))
        .child(hint(|| t!("settings.network.discoverableHint")))
        .child(toggle(
            page,
            || t!("settings.network.holePunch").into(),
            |c| c.punch_on(),
            |c| c.locked() || c.managed.allow_direct == Some(false),
            |c, on| c.punch = on,
        ))
        .child(hint(|| t!("settings.network.holePunchHint")))
}

fn proxy(page: Page) -> impl IntoElement {
    let cfg = page.store.cfg;
    let saved = cfg.get_untracked().proxy.clone();
    let address = signal(saved.as_ref().map(|p| p.url()).unwrap_or_default());
    let user = signal(saved.as_ref().map(|p| p.user.clone()).unwrap_or_default());
    let password = signal(saved.map(|p| p.pass).unwrap_or_default());
    let locked = move || cfg.get().locked();
    let remove = move || {
        if page.store.choose(|c| c.proxy = None) {
            for field in [address, user, password] {
                field.set(String::new());
            }
            page.toasts.say(t!("settings.network.proxyRemoved"));
        }
    };
    let apply = move || {
        if cfg.get_untracked().locked() {
            return;
        }
        let typed = address.get_untracked();
        if typed.trim().is_empty() {
            return remove();
        }
        match crate::config::ProxySetting::parse(&typed, user.get_untracked().trim(), &password.get_untracked()) {
            Some(p) => {
                if page.store.choose(|c| c.proxy = Some(p)) {
                    page.toasts.say(t!("settings.network.proxySaved"));
                }
            }
            None => page.toasts.say(t!("settings.network.proxyFormat")),
        }
    };
    group(|| t!("settings.network.proxy").into())
        .child(hint(move || match &cfg.get().proxy {
            Some(p) => t!("settings.network.proxyVia", proxy = p.url()),
            None => t!("settings.network.proxyHint"),
        }))
        .child(
            ui::text_box(address)
                .label(|| t!("settings.network.proxy"))
                .placeholder("socks5://host:1080")
                .readonly(locked),
        )
        .child(
            view()
                .flex_row()
                .gap_2()
                .child(
                    ui::text_box(user)
                        .label(|| t!("signin.userName"))
                        .placeholder(|| t!("signin.userName"))
                        .readonly(locked)
                        .flex_1()
                        .min_w(px(0.0)),
                )
                .child(
                    ui::text_box(password)
                        .masked(true)
                        .label(|| t!("settings.security.password"))
                        .placeholder(|| t!("settings.security.password"))
                        .readonly(locked)
                        .flex_1()
                        .min_w(px(0.0)),
                ),
        )
        .child(
            actions()
                .child(when(
                    move || cfg.get().proxy.is_some(),
                    move || ui::button(Look::Soft, || t!("peer.remove"), remove).disabled(locked),
                ))
                .child(ui::button(Look::Primary, || t!("common.apply"), apply).disabled(locked)),
        )
}

fn display(page: Page) -> View {
    let cfg = page.store.cfg;
    let qualities = || {
        vec![
            (SharedString::from("best"), SharedString::from(t!("quality.good"))),
            ("balanced".into(), t!("quality.balanced").into()),
            ("fast".into(), t!("quality.speed").into()),
        ]
    };
    let codecs = || {
        vec![
            (SharedString::from("auto"), SharedString::from(t!("codec.auto"))),
            ("h264".into(), "H.264".into()),
            ("jpeg".into(), t!("codec.jpeg").into()),
        ]
    };
    view()
        .gap_6()
        .child(
            group(|| t!("settings.display.codec").into())
                .child(ui::pick(
                    || t!("settings.display.codec").into(),
                    codecs,
                    move || {
                        match cfg.get().codec {
                            CodecPref::Auto => "auto",
                            CodecPref::H264 => "h264",
                            CodecPref::Jpeg => "jpeg",
                        }
                        .into()
                    },
                    move |v| {
                        if cfg.get_untracked().locked() {
                            return;
                        }
                        let codec = match v {
                            "h264" => CodecPref::H264,
                            "jpeg" => CodecPref::Jpeg,
                            _ => CodecPref::Auto,
                        };
                        page.store.choose(|c| c.codec = codec);
                    },
                ).disabled(move || cfg.get().locked()))
                .child(hint(|| t!("settings.display.codecHint"))),
        )
        .child(
            group(|| t!("common.defaultQuality").into())
                .child(ui::pick(
                    || t!("common.defaultQuality").into(),
                    qualities,
                    move || {
                        match cfg.get().quality {
                            Quality::Best => "best",
                            Quality::Balanced => "balanced",
                            Quality::Fast => "fast",
                        }
                        .into()
                    },
                    move |v| {
                        if cfg.get_untracked().locked() {
                            return;
                        }
                        let quality = match v {
                            "best" => Quality::Best,
                            "fast" => Quality::Fast,
                            _ => Quality::Balanced,
                        };
                        page.store.choose(|c| c.quality = quality);
                    },
                ).disabled(move || cfg.get().locked()))
                .child(when(
                    move || cfg.get().managed.max_quality.is_some() || cfg.get().managed.max_fps.is_some(),
                    move || {
                        hint(move || {
                            let (quality, fps) = cfg.get().quality_cap();
                            t!("settings.display.hostLimitHint", quality = quality, fps = fps)
                        })
                    },
                ))
                .child(when(move || cfg.get().locked(), || ui::managed(|| t!("settings.security.managed")))),
        )
}

fn account(page: Page) -> View {
    let store = page.store;
    let cfg = store.cfg;
    let online = move || store.link.get() == crate::core::Link::Online;
    let (id_dialog, change) = change_id(page.store, page.jobs, page.toasts);
    view()
        .gap_6()
        .child(
            group(|| t!("settings.account.title").into())
                .child(when(move || store.account.get().is_some(), move || {
                    view()
                        .gap_3()
                        .child(pair(|| t!("settings.account.loggedInAs"), store.account.get_untracked().unwrap_or_default()))
                        .child(hint(|| t!("settings.account.managed")))
                        .child(actions().child(ui::button(Look::Soft, || t!("settings.account.logOut"), move || {
                            if !store.may_change() {
                                return;
                            }
                            let core = store.core();
                            let engine = core.clone();
                            page.jobs.run(&core, async move { engine.logout().await }, move |r| {
                                store.refresh();
                                match r {
                                    Some(Err(e)) => page.toasts.say(format!("{e:#}")),
                                    _ => page.toasts.say(t!("signin.loggedOut")),
                                }
                            });
                            store.refresh();
                        })))
                }))
                .child(when(move || store.account.get().is_none(), move || {
                    view()
                        .gap_3()
                        .child(hint(|| t!("settings.account.hint", app = super::brand::name())))
                        .child(actions().child(
                            ui::button(Look::Primary, || t!("signin.logIn"), move || store.place.set(Place::SignIn))
                                .disabled(move || !online()),
                        ))
                })),
        )
        .child(
            group(|| t!("home.id").into())
                .child(
                    text(move || {
                        let id = store.id.get();
                        if id.is_empty() { "…".into() } else { orbitdesk_proto::id::pretty(&id) }
                    })
                    .text_size(px(22.0))
                    .font_weight(FontWeight::BOLD)
                    .tabular_nums(),
                )
                .child(when(move || !cfg.get().flag("disable-change-id"), move || {
                    view()
                        .gap_3()
                        .child(hint(|| t!("id.pickHint")))
                        .child(actions().child(
                            ui::button(Look::Soft, || t!("home.changeId"), change)
                                .disabled(move || !online())
                                .test_id("change-id"),
                        ))
                })),
        )
        .child(id_dialog)
}

/// The dialog that changes the ID, and what opens it.
pub(super) fn change_id(store: Store, jobs: Jobs, toasts: ui::Toasts) -> (impl IntoElement, impl Fn() + Copy + 'static) {
    let open = signal(false);
    let new = signal(String::new());
    let busy = signal(false);
    let error = signal(SharedString::default());
    let start = move || {
        new.set(store.id.get_untracked().to_string());
        busy.set(false);
        error.set(SharedString::default());
        open.set(true);
    };
    let finish = move || {
        if busy.get_untracked() {
            return;
        }
        let typed = new.get_untracked().trim().to_string();
        let current = store.id.get_untracked();
        if orbitdesk_proto::id::normalize(&typed).is_some_and(|n| n == current.as_ref() as &str) {
            return open.set(false);
        }
        if !store.may_change() {
            return open.set(false);
        }
        // The organization can take the change away while this is open.
        if store.cfg.with_untracked(|c| c.flag("disable-change-id")) {
            toasts.say(t!("org.managed"));
            return open.set(false);
        }
        busy.set(true);
        error.set(SharedString::default());
        let core = store.core();
        let engine = core.clone();
        jobs.run(&core, async move { engine.change_id(&typed).await }, move |r| {
            busy.set(false);
            match r {
                Some(Ok(id)) => {
                    open.set(false);
                    store.refresh();
                    toasts.say(t!("id.changed", id = orbitdesk_proto::id::pretty(&id)));
                }
                Some(Err(e)) => error.set(format!("{e:#}").into()),
                None => error.set(t!("signin.failed").into()),
            }
        });
    };
    let dialog = ui::dialog(
        move || open.get(),
        move || open.set(false),
        || t!("home.changeId").into(),
        move || {
            view()
                .gap_3()
                .child(hint(|| t!("id.changeHint")))
                .child(
                    ui::text_box(new)
                        .label(|| t!("id.newId"))
                        .placeholder(|| t!("id.newId"))
                        .auto_focus(true)
                        .test_id("new-id")
                        .on_submit(move |_: &str| finish()),
                )
                .child(when(
                    move || !error.get().is_empty(),
                    move || text(move || error.get()).text_size(px(13.0)).text_color(move || theme().destructive),
                ))
                .child(
                    actions()
                        .child(ui::button(Look::Quiet, || t!("common.cancel"), move || open.set(false)))
                        .child(
                            ui::button(
                                Look::Primary,
                                move || if busy.get() { t!("id.changing") } else { t!("common.ok") },
                                finish,
                            )
                            .disabled(move || busy.get()),
                        ),
                )
        },
    );
    (dialog, start)
}

fn about(page: Page) -> View {
    let cfg = page.store.cfg.get_untracked();
    let provisioned = cfg
        .provision_key
        .as_deref()
        .and_then(|k| hex::decode(k).ok())
        .and_then(|b| <[u8; 32]>::try_from(b).ok());
    let mut body = view().gap_6();
    if let Some(key) = provisioned {
        body = body.child(
            group(|| t!("settings.title", app = super::brand::name()).into())
                .child(pair(t!("settings.about.server"), cfg.server.clone()))
                .child(pair(t!("settings.about.signedBy"), orbitdesk_proto::config::key_fingerprint(&key)))
                .child(pair(t!("settings.about.configuration"), cfg.provision.client.clone().unwrap_or_default())),
        );
    }
    body.child(
        group(|| t!("settings.about.title", app = super::brand::name()).into())
            .child(pair(t!("settings.about.version"), env!("CARGO_PKG_VERSION")))
            .child(pair(t!("settings.about.license"), t!("settings.about.mit")))
            .child(pair(t!("settings.about.fingerprint"), orbitdesk_proto::crypto::fingerprint(&cfg.keypair.public)))
            .child(pair(t!("settings.about.look"), "nsh (Apache-2.0)"))
            .child(pair(t!("settings.about.icons"), "Orbitdesk (MIT)")),
    )
}


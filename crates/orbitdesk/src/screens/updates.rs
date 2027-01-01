//! A newer version: asking whether there is one, saying so, installing it.

use nsh_base::theme;
use nsh_core::element::desktop::quit;
use nsh_core::prelude::*;

use super::store::Store;
use crate::ui::{self, Look, radius};
use crate::update;

/// Looks for a newer release: at the start, when Settings says to, or because
/// the person asked, who then hears every answer.
pub fn check(store: Store, asked: bool) {
    let core = store.core();
    let cfg = core.cfg();
    if !update::allowed(&cfg) {
        if asked {
            store.toasts.say(t!("update.byOrg"));
        }
        return;
    }
    if !asked && !cfg.check_updates {
        return;
    }
    store.jobs().run(&core, update::latest(), move |answer| match answer {
        Some(Ok(release)) if update::newer(&release.version, update::current()) => {
            let at_once = store.core().cfg().auto_update && update::installer(&release).is_some();
            store.update.set(Some(release));
            if at_once {
                install(store);
            }
        }
        Some(Ok(_)) if asked => store.toasts.say(t!("update.latest")),
        Some(Err(e)) if asked => store.toasts.say(t!("update.checkFailed", error = e)),
        Some(Err(e)) => tracing::info!("update check: {e:#}"),
        _ => {}
    });
}

/// Installs the release found, or opens its page where the app can't.
pub fn install(store: Store) {
    let Some(release) = store.update.get_untracked() else { return };
    if update::installer(&release).is_none() {
        if let Err(e) = crate::sso::open_browser(&release.page) {
            store.toasts.say(e.to_string());
        }
        return;
    }
    if store.updating.get_untracked() {
        return;
    }
    store.updating.set(true);
    // Put away in the tray, it is to come back there.
    let hidden = super::tray::out_of_sight();
    store.jobs().run(&store.core(), async move { update::install(&release, hidden).await }, move |answer| {
        store.updating.set(false);
        match answer {
            // The installer replaces this copy and opens the new one.
            Some(Ok(())) => quit(),
            Some(Err(e)) => store.toasts.say(t!("update.installFailed", error = e)),
            None => {}
        }
    });
}

/// Says a newer version is out, above whichever place is shown.
pub fn banner(store: Store) -> impl IntoElement {
    when(
        move || store.update.with(|u| u.is_some()),
        move || {
            let version = move || store.update.with(|u| u.as_ref().map(|r| r.version.clone()).unwrap_or_default());
            let installs = move || store.update.with(|u| u.as_ref().is_some_and(|r| update::installer(r).is_some()));
            let label = move || -> SharedString {
                if store.updating.get() {
                    t!("update.installing").into()
                } else if installs() {
                    t!("update.install").into()
                } else {
                    t!("update.download").into()
                }
            };
            view()
                .flex_row()
                .items_center()
                .gap_3()
                .mx(px(20.0))
                .mt(px(20.0))
                .px_4()
                .py(px(10.0))
                .rounded(px(radius::CONTROL))
                .bg(move || theme().card)
                .text_color(move || theme().card_foreground)
                .child(
                    text(move || -> SharedString { t!("update.available", app = super::brand::name(), version = version()).into() })
                        .flex_1()
                        .min_w(px(0.0))
                        .truncate(),
                )
                .child(
                    ui::button(Look::Primary, label, move || install(store))
                        .disabled(move || store.updating.get())
                        .test_id("update-now"),
                )
        },
    )
}

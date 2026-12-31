//! A newer version: asking whether there is one, and offering it.

use nsh_core::prelude::*;

use super::job::Jobs;
use super::store::Store;
use crate::ui::{self, Look, Toasts};

/// A release newer than this one.
#[derive(Clone, PartialEq)]
pub struct Found {
    pub version: String,
    /// Where to download it.
    pub page: String,
}

/// The person asked: says what came of it, and puts a newer one in `found`.
pub fn check(store: Store, jobs: Jobs, toasts: Toasts, found: Signal<Option<Found>>) {
    jobs.run(&store.core(), crate::update::latest(), move |r| match r {
        Some(Ok(release)) if crate::update::newer(&release.version, crate::update::current()) => {
            found.set(Some(Found { version: release.version, page: release.page }));
        }
        Some(Ok(_)) => toasts.say(t!("update.latest")),
        Some(Err(e)) => toasts.say(t!("update.checkFailed", error = e)),
        None => {}
    });
}

/// Asks whether to go and get what `found` holds.
pub fn offer(found: Signal<Option<Found>>, toasts: Toasts) -> impl IntoElement {
    let open = signal(false);
    effect(move || open.set(found.with(|f| f.is_some())));
    effect(move || {
        if !open.get() {
            found.set(None);
        }
    });
    let download = move || {
        if let Some(release) = found.get_untracked() {
            if let Err(e) = crate::sso::open_browser(&release.page) {
                toasts.say(e.to_string());
            }
        }
        open.set(false);
    };
    ui::dialog(
        open,
        move || {
            let version = found.with(|f| f.as_ref().map(|f| f.version.clone()).unwrap_or_default());
            t!("update.available", app = "Orbitdesk", version = version).into()
        },
        move || {
            view()
                .flex_row()
                .justify_end()
                .gap_2()
                .child(ui::button(Look::Quiet, || t!("common.cancel"), move || open.set(false)))
                .child(ui::button(Look::Primary, || t!("update.download"), download))
        },
    )
}

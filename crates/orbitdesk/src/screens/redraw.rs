//! A window that can't be drawn any more. When the display adapter goes and
//! comes back (switched off and on, or its driver updated), nsh may never
//! manage to make a window's swap chain again: the window stays white. What it
//! logs then is heard, and the app gets itself new windows showing what the old
//! ones did; if those can't be drawn either, it starts itself again.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use nsh_core::prelude::*;
use tracing::field::{Field, Visit};
use tracing_subscriber::layer::{Context, Layer};

use super::{job::Jobs, store::Store};
use crate::core::Core;

/// New windows help once in a while; asked for twice in this long, they don't.
const AGAIN_WITHIN: Duration = Duration::from_secs(60);

static STUCK: AtomicBool = AtomicBool::new(false);

/// Part of the program's log: hears nsh say that a window can't be drawn.
pub struct Watch;

impl<S: tracing::Subscriber> Layer<S> for Watch {
    fn on_event(&self, event: &tracing::Event<'_>, _: Context<'_, S>) {
        let mut said = Said(false);
        event.record(&mut said);
        if said.0 {
            STUCK.store(true, Ordering::Release);
        }
    }
}

struct Said(bool);

impl Visit for Said {
    fn record_str(&mut self, field: &Field, value: &str) {
        self.0 |= field.name() == "message" && stuck_for_good(value);
    }

    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        self.0 |= field.name() == "message" && stuck_for_good(&format!("{value:?}"));
    }
}

/// Windows refuses a window a second swap chain while its first one lives
/// ("access is denied", in the system's language), and nsh doesn't get rid of
/// the first. Its other failures it retries.
fn stuck_for_good(message: &str) -> bool {
    message.starts_with("cannot create a window's swap chain") && message.contains("0x80070005")
}

#[cfg(not(test))]
fn take(_: &Core) -> bool {
    STUCK.swap(false, Ordering::AcqRel)
}

/// A test says it itself: the log is the whole test program's.
#[cfg(test)]
fn take(core: &Core) -> bool {
    std::mem::take(&mut core.state.lock().unwrap().window_stuck)
}

/// A window's id after its `made` replacements: a new id is a new window.
pub fn id(name: &str, made: u32) -> String {
    match made {
        0 => name.to_string(),
        n => format!("{name}-again{n}"),
    }
}

/// Looks, for as long as the app runs, for a window that can't be drawn.
pub fn watch(store: Store) {
    let jobs = Jobs::new();
    let last = stored(None::<Instant>);
    let _ = set_interval(Duration::from_secs(1), move || {
        if !take(&store.core()) {
            return;
        }
        let again = last.with(|at| {
            let again = at.is_some_and(|at| at.elapsed() < AGAIN_WITHIN);
            *at = Some(Instant::now());
            again
        });
        if again {
            tracing::warn!("the new window can't be drawn either: starting again");
            restart(store, jobs);
        } else {
            tracing::warn!("a window can't be drawn any more: making new ones");
            // The new one starts as an ordinary window.
            store.full_screen.set(false);
            store.redraws.update(|made| *made += 1);
        }
    });
}

#[cfg(test)]
fn restart(store: Store, _: Jobs) {
    store.core().state.lock().unwrap().restarted = true;
}

/// Starts the program in place of this one, in the tray if it was there. With
/// somebody connected, either way, the person here is told first: that ends.
#[cfg(not(test))]
fn restart(store: Store, jobs: Jobs) {
    let busy = store.connected.get_untracked() > 0 || store.sessions.list.get_untracked().iter().any(|s| s.state.with_untracked(|s| s.connected));
    let words = t!("window.cantDraw", app = super::brand::name()).to_string();
    let hidden = super::tray::out_of_sight();
    jobs.run(&store.core(), async move { tokio::task::spawn_blocking(move || !busy || agreed(&words)).await }, move |agreed| {
        if matches!(agreed, Some(Ok(true))) && start_again(hidden) {
            nsh_core::element::desktop::quit();
        }
    });
}

#[cfg(not(test))]
fn start_again(hidden: bool) -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    let mut again = std::process::Command::new(exe);
    if hidden {
        again.arg("--tray");
    }
    again.spawn().inspect_err(|e| tracing::warn!("can't start again: {e}")).is_ok()
}

/// Says it in a box Windows draws itself, which shows though the app's windows
/// can't be drawn.
#[cfg(all(windows, not(test)))]
fn agreed(words: &str) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{IDOK, MB_ICONWARNING, MB_OKCANCEL, MB_SETFOREGROUND, MB_TOPMOST, MessageBoxW};
    use windows::core::HSTRING;
    let style = MB_OKCANCEL | MB_ICONWARNING | MB_SETFOREGROUND | MB_TOPMOST;
    unsafe { MessageBoxW(None, &HSTRING::from(words), &HSTRING::from(super::brand::name()), style) == IDOK }
}

/// Only Windows' drawing gets stuck this way.
#[cfg(all(not(windows), not(test)))]
fn agreed(_: &str) -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_refused_swap_chain_counts() {
        let refused = "cannot create a window's swap chain: Access is denied. (0x80070005)";
        assert!(stuck_for_good(refused));
        assert!(!stuck_for_good("cannot create a window's swap chain: Not enough memory (0x8007000E)"));
        assert!(!stuck_for_good("the graphics device was lost; recreating it"));
    }

    /// What nsh logs reaches the watch also through the `log` crate, which is
    /// what it writes with.
    #[test]
    fn the_watch_hears_the_log() {
        use tracing_subscriber::prelude::*;
        let subscriber = tracing_subscriber::registry().with(Watch);
        STUCK.store(false, Ordering::Release);
        tracing::subscriber::with_default(subscriber, || {
            tracing::error!("cannot create a window's swap chain: {}", "Access is denied. (0x80070005)");
        });
        assert!(STUCK.swap(false, Ordering::AcqRel));
    }

    #[test]
    fn a_new_window_has_a_new_id() {
        assert_eq!(id("main", 0), "main");
        assert_ne!(id("main", 1), id("main", 2));
    }
}

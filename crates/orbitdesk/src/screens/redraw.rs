//! A window that can't be drawn any more. When the display adapter goes and
//! comes back (switched off and on, or its driver updated), nsh may never
//! manage to make a window's swap chain again: the window stays white. What it
//! logs then is heard, and the app gets itself new windows showing what the old
//! ones did; if that doesn't help either, it starts itself again.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use nsh_core::prelude::*;
use tracing::field::{Field, Visit};
use tracing_subscriber::layer::{Context, Layer};

use super::{job::Jobs, store::Store};
use crate::core::Core;

/// New windows help, also more than once in a row (a driver update loses the
/// display going and coming back); after this many within a minute, they don't.
const TRIES: usize = 3;
const WITHIN: Duration = Duration::from_secs(60);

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

/// What has been done about windows that can't be drawn.
#[derive(Default)]
struct Tries {
    /// When new windows were made, within the last minute.
    made: Vec<Instant>,
    /// The box that asks to start again is open.
    asking: bool,
    /// The person here said no: when a window last couldn't be drawn.
    declined: Option<Instant>,
}

#[derive(Debug, PartialEq)]
enum Step {
    Nothing,
    /// New windows.
    Replace,
    /// Start again; `ask` first, as somebody is connected and that ends.
    Restart { ask: bool },
}

impl Tries {
    /// Once a second: whether a window just couldn't be drawn, and whether
    /// somebody is connected, either way.
    fn look(&mut self, now: Instant, stuck: bool, busy: bool) -> Step {
        if self.asking {
            return Step::Nothing;
        }
        if let Some(last) = self.declined {
            if stuck {
                self.declined = Some(now);
            } else if now.duration_since(last) >= WITHIN {
                // Not a word for a minute: they are drawn again.
                *self = Tries::default();
                return Step::Nothing;
            }
            // Nobody left to cut off: no need to ask.
            if busy {
                return Step::Nothing;
            }
            self.declined = None;
            return Step::Restart { ask: false };
        }
        if !stuck {
            return Step::Nothing;
        }
        self.made.retain(|at| now.duration_since(*at) < WITHIN);
        if self.made.len() < TRIES {
            self.made.push(now);
            return Step::Replace;
        }
        self.asking = busy;
        Step::Restart { ask: busy }
    }

    #[cfg_attr(test, allow(dead_code))]
    fn answered(&mut self, yes: bool, now: Instant) {
        self.asking = false;
        if !yes {
            self.declined = Some(now);
        }
    }
}

/// Looks, for as long as the app runs, for a window that can't be drawn.
pub fn watch(store: Store) {
    let jobs = Jobs::new();
    let tries = stored(Tries::default());
    let _ = set_interval(Duration::from_secs(1), move || {
        let stuck = take(&store.core());
        let busy = store.connected.get_untracked() > 0 || store.sessions.list.get_untracked().iter().any(|s| s.state.with_untracked(|s| s.connected));
        match tries.with(|t| t.look(Instant::now(), stuck, busy)) {
            Step::Nothing => {}
            Step::Replace => {
                tracing::warn!("a window can't be drawn any more: making new ones");
                // The new one starts as an ordinary window.
                store.full_screen.set(false);
                store.redraws.update(|made| *made += 1);
            }
            Step::Restart { ask } => {
                tracing::warn!("new windows don't help: starting again");
                restart(store, jobs, tries, ask);
            }
        }
    });
}

#[cfg(test)]
fn restart(store: Store, _: Jobs, _: Stored<Tries>, _: bool) {
    store.core().state.lock().unwrap().restarted = true;
}

/// Starts the program in place of this one, in the tray if it was there. With
/// somebody connected, either way, the person here is told first: that ends.
#[cfg(not(test))]
fn restart(store: Store, jobs: Jobs, tries: Stored<Tries>, ask: bool) {
    let words = t!("window.cantDraw", app = super::brand::name()).to_string();
    let hidden = super::tray::out_of_sight();
    jobs.run(&store.core(), async move { tokio::task::spawn_blocking(move || !ask || agreed(&words)).await }, move |agreed| {
        let yes = matches!(agreed, Some(Ok(true)));
        tries.with(|t| t.answered(yes, Instant::now()));
        if yes && start_again(hidden) {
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
    fn new_windows_a_few_times_and_then_a_new_start() {
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        let mut tries = Tries::default();
        for seconds in [0, 1, 20] {
            assert_eq!(tries.look(at(seconds), true, false), Step::Replace);
        }
        assert_eq!(tries.look(at(30), true, false), Step::Restart { ask: false });
        // Long after, the next loss is an ordinary one again.
        assert_eq!(tries.look(at(200), true, false), Step::Replace);
    }

    /// A window that fails at every paint brings one box, not one a second.
    #[test]
    fn one_box_and_none_after_a_no() {
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        let mut tries = Tries::default();
        for seconds in 0..3 {
            assert_eq!(tries.look(at(seconds), true, true), Step::Replace);
        }
        assert_eq!(tries.look(at(3), true, true), Step::Restart { ask: true });
        assert_eq!(tries.look(at(4), true, true), Step::Nothing);
        tries.answered(false, at(5));
        for seconds in 6..300 {
            assert_eq!(tries.look(at(seconds), true, true), Step::Nothing);
        }
        // Once nobody is connected, without asking.
        assert_eq!(tries.look(at(300), false, false), Step::Restart { ask: false });
    }

    #[test]
    fn drawn_again_a_no_is_forgotten() {
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        let mut tries = Tries::default();
        for seconds in 0..4 {
            tries.look(at(seconds), true, true);
        }
        tries.answered(false, at(5));
        assert_eq!(tries.look(at(66), false, true), Step::Nothing);
        assert_eq!(tries.look(at(70), true, true), Step::Replace);
    }

    #[test]
    fn a_new_window_has_a_new_id() {
        assert_eq!(id("main", 0), "main");
        assert_ne!(id("main", 1), id("main", 2));
    }
}

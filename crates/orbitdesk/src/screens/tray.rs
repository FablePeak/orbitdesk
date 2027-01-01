//! The icon in the system tray (the menu bar on macOS): this computer's ID,
//! Open and Quit. While it is up and this computer can be shared, closing the
//! main window hides it, so the app keeps sharing.
//!
//! On Linux it is a StatusNotifierItem; desktops without a tray don't show it,
//! and there the window is minimised rather than hidden.

use std::sync::atomic::{AtomicBool, Ordering};

use nsh_core::element::ImageSrc;
use nsh_core::element::desktop::{MenuItem, WindowRef, on_reopen, quit, set_tray, tray};
use nsh_core::prelude::*;

use super::{brand, store::Store};
use crate::ui;

/// Started with `--tray` (by the installer, after an update asked for from the
/// tray): the main window is not shown.
static OPEN_HIDDEN: AtomicBool = AtomicBool::new(false);
/// Whether the main window is hidden or minimized now.
static OUT_OF_SIGHT: AtomicBool = AtomicBool::new(false);

pub fn open_hidden() {
    OPEN_HIDDEN.store(true, Ordering::Relaxed);
}

/// Whether the person has the window put away, for an update to open the app
/// the same way.
pub fn out_of_sight() -> bool {
    OUT_OF_SIGHT.load(Ordering::Relaxed)
}

/// A custom client (`hide-tray`) or this variable turns the icon off.
fn wanted(store: Store) -> bool {
    std::env::var_os("ORBITDESK_NO_TRAY").is_none() && !store.cfg.get().flag("hide-tray")
}

/// Whether closing the main window only hides it: another process shares this
/// computer otherwise, or nobody may connect, and there is nothing to keep.
pub fn keeps_running(store: Store) -> bool {
    wanted(store) && store.core().host_mode && store.cfg.get().incoming_allowed()
}

/// Whether something on this desktop shows tray icons. GNOME, say, shows none
/// by itself: a hidden window would then have no way back. Asked each time, as
/// a panel may start or stop while the app runs; taken as no when it can't be
/// asked.
fn tray_shown() -> bool {
    if !cfg!(target_os = "linux") {
        return true;
    }
    std::process::Command::new("dbus-send")
        .args(["--session", "--print-reply", "--dest=org.freedesktop.DBus", "/org/freedesktop/DBus"])
        // The call and whom it asks about: names on the bus, not words of ours.
        .args([concat!("org", ".freedesktop.DBus.NameHasOwner"), "string:org.kde.StatusNotifierWatcher"])
        .output()
        .is_ok_and(|reply| String::from_utf8_lossy(&reply.stdout).contains("boolean true"))
}

/// The app's mark as pixels: an SVG icon would be painted in one color.
fn mark() -> ImageSrc {
    match nsh_core::svg::rasterize(ui::MARK.as_bytes(), 64) {
        Ok(mut drawn) => {
            // It is drawn premultiplied; an image source takes straight color.
            for pixel in drawn.pixels.chunks_exact_mut(4) {
                let alpha = pixel[3] as u32;
                if alpha > 0 && alpha < 255 {
                    for c in &mut pixel[..3] {
                        *c = ((*c as u32 * 255 + alpha / 2) / alpha).min(255) as u8;
                    }
                }
            }
            ImageSrc::rgba(drawn.width, drawn.height, drawn.pixels)
        }
        Err(_) => ImageSrc::svg_markup(ui::MARK),
    }
}

/// Puts up the icon and keeps its words current; `window` is the main one.
pub fn attach(store: Store, window: WindowRef) {
    let open = {
        let window = window.clone();
        move || {
            window.show();
            window.focus();
        }
    };
    window.on_close_press({
        let window = window.clone();
        move |_| {
            if untracked(|| keeps_running(store)) {
                if tray_shown() {
                    window.hide();
                } else {
                    window.minimize();
                }
            }
        }
    });
    // Hidden before it has ever shown. Without a tray there would be no way
    // back to it, so then it shows.
    if OPEN_HIDDEN.swap(false, Ordering::Relaxed) && untracked(|| wanted(store)) && tray_shown() {
        window.hide();
    }
    let seen = window.clone();
    effect(move || OUT_OF_SIGHT.store(seen.state().is_some_and(|s| !s.visible), Ordering::Relaxed));
    // The other computer asked to switch sides: the window it is shown in may
    // be hidden.
    let asked = window.clone();
    effect(move || {
        if store.switched.get() > 0 {
            asked.show();
            asked.focus();
        }
    });
    // A click on the Dock icon.
    on_reopen(open.clone());
    effect(move || {
        if !wanted(store) {
            set_tray(None);
            return;
        }
        let id = store.id.get();
        let tooltip = if id.is_empty() {
            brand::name()
        } else {
            format!("{}\n{} {}", brand::name(), t!("home.id"), orbitdesk_proto::id::pretty(&id))
        };
        let (from_menu, from_click) = (open.clone(), open.clone());
        set_tray(
            tray()
                .icon(mark())
                .tooltip(tooltip)
                .menu([
                    MenuItem::new(t!("tray.open", app = brand::name())).on_select(from_menu),
                    MenuItem::new(t!("tray.quit")).on_select(quit),
                ])
                .on_click(move |_| from_click()),
        );
    });
}

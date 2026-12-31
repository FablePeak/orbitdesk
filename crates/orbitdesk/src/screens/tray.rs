//! The icon in the system tray (the menu bar on macOS): this computer's ID,
//! Open and Quit. While it is up and this computer can be shared, closing the
//! main window hides it, so the app keeps sharing.
//!
//! On Linux it is a StatusNotifierItem; desktops without a tray don't show it.

use nsh_core::element::ImageSrc;
use nsh_core::element::desktop::{MenuItem, WindowRef, on_reopen, quit, set_tray, tray};
use nsh_core::prelude::*;

use super::store::Store;
use crate::ui;

const APP: &str = "Orbitdesk";

/// A custom client (`hide-tray`) or this variable turns the icon off.
fn wanted(store: Store) -> bool {
    std::env::var_os("ORBITDESK_NO_TRAY").is_none() && !store.cfg.get().flag("hide-tray")
}

/// Whether closing the main window only hides it: another process shares this
/// computer otherwise, or nobody may connect, and there is nothing to keep.
pub fn keeps_running(store: Store) -> bool {
    wanted(store) && store.core().host_mode && store.cfg.get().incoming_allowed()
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
                window.hide();
            }
        }
    });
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
            APP.to_string()
        } else {
            format!("{APP}\n{} {}", t!("home.id"), orbitdesk_proto::id::pretty(&id))
        };
        let (from_menu, from_click) = (open.clone(), open.clone());
        set_tray(
            tray()
                .icon(mark())
                .tooltip(tooltip)
                .menu([
                    MenuItem::new(t!("tray.open", app = APP)).on_select(from_menu),
                    MenuItem::new(t!("tray.quit")).on_select(quit),
                ])
                .on_click(move |_| from_click()),
        );
    });
}

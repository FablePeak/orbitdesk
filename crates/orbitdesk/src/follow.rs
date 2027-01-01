//! "Follow remote cursor" and "follow remote window focus": the host looks
//! a few times a second at which display the mouse pointer, or the window in
//! front, is on, and says so when it changes.

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;

pub const CURSOR: u8 = 1;
pub const WINDOW: u8 = 2;

pub struct Follow {
    want: Arc<AtomicU8>,
    stop: Arc<AtomicBool>,
}

impl Follow {
    /// Starts the watcher; `out` gets a display index each time the followed
    /// thing moves to another display.
    pub fn spawn(out: mpsc::Sender<u8>) -> Self {
        let want = Arc::new(AtomicU8::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let (w, s) = (want.clone(), stop.clone());
        let _ = std::thread::Builder::new().name("orbitdesk-follow".into()).spawn(move || watch(w, s, out));
        Follow { want, stop }
    }

    pub fn set(&self, cursor: bool, window: bool) {
        self.want.store(if cursor { CURSOR } else { 0 } | if window { WINDOW } else { 0 }, Ordering::Relaxed);
    }
}

impl Drop for Follow {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// A display's place in the injector's coordinate space.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Rect {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

/// Which of `rects` holds the point.
fn display_at(rects: &[Rect], x: i32, y: i32) -> Option<u8> {
    rects.iter().position(|r| x >= r.x && y >= r.y && x < r.x + r.w && y < r.y + r.h).map(|i| i as u8)
}

fn rects() -> Vec<Rect> {
    xcap::Monitor::all()
        .map(|ms| {
            ms.iter()
                .map(|m| {
                    let (x, y, w, h) = crate::capture::place(m);
                    Rect { x, y, w: w as i32, h: h as i32 }
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Which of `rects` holds the middle of a window. The window is placed in the
/// screen's pixels, `scale` of which make one of the displays' numbers.
fn display_of_window(rects: &[Rect], (x, y, w, h): (i32, i32, u32, u32), scale: f32) -> Option<u8> {
    let scale = if scale > 0.0 { scale } else { 1.0 };
    let middle = |at: i32, size: u32| ((at as f32 + size as f32 / 2.0) / scale) as i32;
    display_at(rects, middle(x, w), middle(y, h))
}

/// The `scale` of the displays' numbers: one, except under Wayland, where they
/// are still the library's, divided by the desktop's (see `capture::place`).
fn displays_scale() -> Option<f32> {
    #[cfg(target_os = "linux")]
    if crate::wayland::active() {
        return xcap::Monitor::all().ok()?.first()?.scale_factor().ok();
    }
    Some(1.0)
}

/// The display the window in front is on.
fn focused_display() -> Option<u8> {
    let windows = xcap::Window::all().ok()?;
    let w = windows.iter().find(|w| w.is_focused().unwrap_or(false) && !w.is_minimized().unwrap_or(false))?;
    // On Linux the library's own answer mixes up the axes (xcap 0.10.1): with
    // displays side by side it is always the first one.
    if cfg!(target_os = "linux") {
        return display_of_window(&rects(), (w.x().ok()?, w.y().ok()?, w.width().ok()?, w.height().ok()?), displays_scale()?);
    }
    let id = w.current_monitor().ok()?.id().ok()?;
    let ms = xcap::Monitor::all().ok()?;
    ms.iter().position(|m| m.id().ok() == Some(id)).map(|i| i as u8)
}

fn watch(want: Arc<AtomicU8>, stop: Arc<AtomicBool>, out: mpsc::Sender<u8>) {
    let mut pointer: Option<enigo::Enigo> = None;
    let (mut last_cursor, mut last_window) = (None, None);
    while !stop.load(Ordering::Relaxed) && !out.is_closed() {
        std::thread::sleep(Duration::from_millis(300));
        let w = want.load(Ordering::Relaxed);
        if w & CURSOR != 0 {
            if pointer.is_none() {
                pointer = enigo::Enigo::new(&enigo::Settings::default()).ok();
            }
            use enigo::Mouse;
            let at = pointer.as_ref().and_then(|p| p.location().ok());
            let d = at.and_then(|(x, y)| display_at(&rects(), x, y));
            if d.is_some() && d != last_cursor {
                // Not on the first look: only a move is news.
                if last_cursor.is_some() && out.blocking_send(d.unwrap()).is_err() {
                    break;
                }
                last_cursor = d;
            }
        } else {
            last_cursor = None;
        }
        if w & WINDOW != 0 {
            let d = focused_display();
            if d.is_some() && d != last_window {
                if last_window.is_some() && out.blocking_send(d.unwrap()).is_err() {
                    break;
                }
                last_window = d;
            }
        } else {
            last_window = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_is_on_the_display_under_its_middle() {
        let beside = [Rect { x: 0, y: 0, w: 1920, h: 1080 }, Rect { x: 1920, y: 0, w: 1920, h: 1080 }];
        assert_eq!(display_of_window(&beside, (2000, 100, 800, 600), 1.0), Some(1));
        // Its edge over the second, most of it on the first.
        assert_eq!(display_of_window(&beside, (1400, 0, 800, 600), 1.0), Some(0));
        // Wayland with a desktop scaled to twice: the displays are told halved.
        assert_eq!(display_of_window(&beside, (4000, 200, 1600, 1200), 2.0), Some(1));
        assert_eq!(display_of_window(&beside, (-4000, 0, 800, 600), 1.0), None);
        let above = [Rect { x: 0, y: 0, w: 1920, h: 1080 }, Rect { x: 0, y: 1080, w: 1920, h: 1080 }];
        assert_eq!(display_of_window(&above, (100, 1200, 800, 600), 1.0), Some(1));
    }

    #[test]
    fn each_display_of_a_layout_is_found_by_its_own_pixels() {
        let r = |x, y, w, h| Rect { x, y, w, h };
        // Side by side with an odd width, one above the other, and the second
        // left of the first and higher.
        for layout in [
            [r(0, 0, 1367, 768), r(1367, 0, 1920, 1080)],
            [r(0, 0, 1920, 1080), r(0, 1080, 1280, 1024)],
            [r(1366, 200, 2560, 1440), r(0, 0, 1366, 768)],
        ] {
            for (i, d) in layout.iter().enumerate() {
                let i = Some(i as u8);
                assert_eq!(display_at(&layout, d.x, d.y), i);
                assert_eq!(display_at(&layout, d.x + d.w - 1, d.y + d.h - 1), i);
                assert_eq!(display_of_window(&layout, (d.x + 10, d.y + 10, d.w as u32 - 20, d.h as u32 - 20), 1.0), i);
            }
        }
    }

    #[test]
    fn finds_the_display_under_a_point() {
        let r = [Rect { x: 0, y: 0, w: 1920, h: 1080 }, Rect { x: 1920, y: -200, w: 1280, h: 1024 }];
        assert_eq!(display_at(&r, 10, 10), Some(0));
        assert_eq!(display_at(&r, 1920, -100), Some(1));
        assert_eq!(display_at(&r, 3200, 0), None);
        assert_eq!(display_at(&r, -1, 0), None);
    }
}

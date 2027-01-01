//! Input injection on the host. Runs on its own thread because the
//! platform input handles are not `Send` everywhere.

use crate::capture::{Control, Geometry};
use crate::pointer::Buttons;
use enigo::{Axis, Coordinate, Direction, Enigo, Keyboard, Mouse, Settings};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};
use orbitdesk_proto::msg::{Key, MouseButton, Msg, RemoteAction};
use tracing::warn;

/// How long after the other side's last press a press that arrives here is
/// still taken for theirs.
const THEIRS: Duration = Duration::from_secs(1);

/// The pause after each letter typed from a text. enigo hands Windows a whole
/// text in one burst, and a program that isn't keeping up can take a letter
/// for another: the first one has come out as the last.
const BETWEEN_LETTERS: Duration = Duration::from_millis(5);

/// Types `text` a letter at a time, in order, until `cut`.
fn letter_by_letter<E>(text: &str, cut: impl Fn() -> bool, mut press: impl FnMut(&str) -> Result<(), E>) -> Result<(), E> {
    for (nth, (at, letter)) in text.char_indices().enumerate() {
        if nth > 0 {
            std::thread::sleep(BETWEEN_LETTERS);
        }
        if cut() {
            break;
        }
        press(&text[at..at + letter.len_utf8()])?;
    }
    Ok(())
}

/// When the other side last pressed a button or a key here: the screens can't
/// tell where a press came from, and mustn't let one from a session give the
/// session more. Every session's injector writes it.
#[derive(Clone, Default)]
pub struct Pressed(Arc<Mutex<Option<Instant>>>);

impl Pressed {
    /// About to inject a press, or just did.
    pub fn now(&self) {
        *self.0.lock().unwrap() = Some(Instant::now());
    }

    /// Whether a press that arrives now may well be theirs.
    pub fn lately(&self) -> bool {
        self.0.lock().unwrap().is_some_and(|at| at.elapsed() < THEIRS)
    }
}

/// Whether injecting `m` can press something. Moving the pointer and
/// scrolling can't.
fn presses(m: &Msg) -> bool {
    matches!(m, Msg::MouseButton { .. } | Msg::Key { .. } | Msg::Text(_) | Msg::Action(RemoteAction::CtrlAltDel))
}

pub struct Injector {
    tx: mpsc::Sender<Cmd>,
    /// How often the other side's input has been stopped. A text still being
    /// typed, or waiting to be, ends there.
    cuts: Arc<AtomicUsize>,
}

enum Cmd {
    /// With `Injector::cuts` as it was when this was sent.
    Input(Msg, usize),
    /// Let go of every key and mouse button the other side holds down.
    ReleaseAll,
}

/// Keys and mouse buttons the other side holds down here, so they can be
/// let go of when its input stops (turned off, or the session ended) before
/// the "up" arrives.
#[derive(Default)]
pub(crate) struct Held {
    keys: Vec<Key>,
    buttons: Vec<MouseButton>,
}

impl Held {
    /// Follow a message about to be applied.
    pub(crate) fn note(&mut self, m: &Msg) {
        fn track<T: PartialEq + Copy>(v: &mut Vec<T>, x: T, down: bool) {
            if !down {
                v.retain(|h| *h != x);
            } else if !v.contains(&x) {
                v.push(x);
            }
        }
        match *m {
            Msg::Key { key, down } => track(&mut self.keys, key, down),
            Msg::MouseButton { button, down } => track(&mut self.buttons, button, down),
            _ => {}
        }
    }

    /// The messages that let go of everything held (forgotten after).
    pub(crate) fn releases(&mut self) -> Vec<Msg> {
        let buttons = std::mem::take(&mut self.buttons).into_iter().map(|button| Msg::MouseButton { button, down: false });
        let keys = std::mem::take(&mut self.keys).into_iter().rev().map(|key| Msg::Key { key, down: false });
        buttons.chain(keys).collect()
    }
}

impl Injector {
    #[cfg(not(target_os = "linux"))]
    pub fn spawn(ctl: Arc<Control>, pressed: Pressed) -> Self {
        Self::spawn_enigo(ctl, pressed)
    }

    /// On Wayland the desktop portal moves the mouse and types, when it
    /// offered to; otherwise enigo does (X11, or wlroots' virtual input).
    #[cfg(target_os = "linux")]
    pub fn spawn(ctl: Arc<Control>, pressed: Pressed, portal: Option<Arc<crate::wayland::Portal>>) -> Self {
        let Some(portal) = portal else { return Self::spawn_enigo(ctl, pressed) };
        let (tx, rx) = mpsc::channel::<Cmd>();
        std::thread::Builder::new()
            .name("orbitdesk-input".into())
            .spawn(move || {
                // Dropping it at the end lets go of anything still held.
                let mut input = crate::wayland::PortalInput::new(portal);
                while let Ok(c) = rx.recv() {
                    match c {
                        Cmd::Input(m, _) => {
                            let press = presses(&m);
                            if press {
                                pressed.now();
                            }
                            input.apply(&ctl, m);
                            if press {
                                pressed.now();
                            }
                        }
                        // Letting go completes a click that was held.
                        Cmd::ReleaseAll => {
                            pressed.now();
                            input.release_all();
                        }
                    }
                }
                pressed.now();
            })
            .expect("spawn input");
        Injector { tx, cuts: Arc::default() }
    }

    fn spawn_enigo(ctl: Arc<Control>, pressed: Pressed) -> Self {
        let (tx, rx) = mpsc::channel::<Cmd>();
        let cuts = Arc::new(AtomicUsize::new(0));
        let stopped = cuts.clone();
        std::thread::Builder::new()
            .name("orbitdesk-input".into())
            .spawn(move || {
                let mut enigo = match Enigo::new(&Settings::default()) {
                    Ok(e) => e,
                    Err(e) => {
                        warn!("input injection unavailable: {e}");
                        return;
                    }
                };
                let mut held = Held::default();
                let mut buttons = Buttons::new();
                // Whether it is written down that this program presses keys.
                #[cfg(target_os = "linux")]
                let mut noted = false;
                let mut desk = crate::desktop::Follow::default();
                let release = |enigo: &mut Enigo, buttons: &mut Buttons, held: &mut Held| {
                    let ups = held.releases();
                    // Letting go completes a click that was held.
                    if !ups.is_empty() {
                        pressed.now();
                    }
                    for m in ups {
                        let _ = apply(enigo, buttons, &ctl, m);
                    }
                };
                while let Ok(c) = rx.recv() {
                    desk.sync();
                    match c {
                        Cmd::Input(m, sent) => {
                            held.note(&m);
                            // Before and after: a long text takes a while.
                            let press = presses(&m);
                            if press {
                                pressed.now();
                            }
                            #[cfg(target_os = "linux")]
                            if press && !std::mem::replace(&mut noted, true) {
                                crate::leftovers::here().typing();
                            }
                            let done = match m {
                                Msg::Text(text) if cfg!(windows) => {
                                    letter_by_letter(&text, || stopped.load(Ordering::SeqCst) != sent, |letter| {
                                        pressed.now();
                                        enigo.text(letter)
                                    })
                                }
                                m => apply(&mut enigo, &mut buttons, &ctl, m),
                            };
                            if let Err(e) = done {
                                warn!("input: {e}");
                            }
                            if press {
                                pressed.now();
                            }
                        }
                        Cmd::ReleaseAll => release(&mut enigo, &mut buttons, &mut held),
                    }
                }
                // Release anything still held so the host isn't left with a
                // stuck key or a button down mid-drag.
                release(&mut enigo, &mut buttons, &mut held);
            })
            .expect("spawn input");
        Injector { tx, cuts }
    }

    pub fn send(&self, m: Msg) {
        let _ = self.tx.send(Cmd::Input(m, self.cuts.load(Ordering::SeqCst)));
    }

    /// Let go of every key and button held from the other side (its input
    /// was just turned off, so their "up" won't come through).
    pub fn release_all(&self) {
        self.cuts.fetch_add(1, Ordering::SeqCst);
        let _ = self.tx.send(Cmd::ReleaseAll);
    }
}

/// The session is over: nothing more is typed for it.
impl Drop for Injector {
    fn drop(&mut self) {
        self.cuts.fetch_add(1, Ordering::SeqCst);
    }
}

fn apply(e: &mut Enigo, buttons: &mut Buttons, ctl: &Control, m: Msg) -> Result<(), enigo::InputError> {
    match m {
        Msg::MouseMove { x, y } => {
            let g = *ctl.geometry.lock().unwrap();
            let (sx, sy) = scale(&g, x, y);
            e.move_mouse(g.x + sx, g.y + sy, Coordinate::Abs)?;
            buttons.moved(g.x + sx, g.y + sy);
        }
        Msg::MouseButton { button, down } => buttons.set(e, button, down)?,
        Msg::Scroll { dx, dy } => {
            if dy != 0 {
                e.scroll(dy, Axis::Vertical)?;
            }
            if dx != 0 {
                e.scroll(dx, Axis::Horizontal)?;
            }
        }
        Msg::Key { key, down } => {
            if let Some(k) = map_key(key) {
                e.key(k, if down { Direction::Press } else { Direction::Release })?;
                buttons.key(key, down);
            }
        }
        Msg::Text(s) => e.text(&s)?,
        Msg::Action(RemoteAction::CtrlAltDel) => {
            // Real Ctrl+Alt+Del needs a system service on Windows (later round);
            // send the combination so it at least works where it can.
            e.key(enigo::Key::Control, Direction::Press)?;
            e.key(enigo::Key::Alt, Direction::Press)?;
            e.key(enigo::Key::Delete, Direction::Click)?;
            e.key(enigo::Key::Alt, Direction::Release)?;
            e.key(enigo::Key::Control, Direction::Release)?;
            // Both are up now, whoever held them.
            buttons.key(Key::Alt, false);
            buttons.key(Key::Control, false);
        }
        _ => {}
    }
    Ok(())
}

/// Image pixels -> injector coordinates (handles HiDPI scaling).
pub(crate) fn scale(g: &Geometry, x: i32, y: i32) -> (i32, i32) {
    if g.img_w == 0 {
        // Nothing captured yet: pass the position through unchanged.
        return (x, y);
    }
    let x = x.clamp(0, g.img_w.max(1) as i32 - 1);
    let y = y.clamp(0, g.img_h.max(1) as i32 - 1);
    if g.img_w == 0 || g.img_w == g.mon_w {
        return (x, y);
    }
    (
        (x as i64 * g.mon_w as i64 / g.img_w as i64) as i32,
        (y as i64 * g.mon_h as i64 / g.img_h.max(1) as i64) as i32,
    )
}

fn map_key(k: Key) -> Option<enigo::Key> {
    use enigo::Key as E;
    Some(match k {
        Key::Char(c) => E::Unicode(c),
        Key::Enter => E::Return,
        Key::Escape => E::Escape,
        Key::Backspace => E::Backspace,
        Key::Tab => E::Tab,
        Key::Space => E::Space,
        Key::Delete => E::Delete,
        Key::Home => E::Home,
        Key::End => E::End,
        Key::PageUp => E::PageUp,
        Key::PageDown => E::PageDown,
        Key::Left => E::LeftArrow,
        Key::Right => E::RightArrow,
        Key::Up => E::UpArrow,
        Key::Down => E::DownArrow,
        Key::Shift => E::Shift,
        Key::Control => E::Control,
        Key::Alt => E::Alt,
        Key::Meta => E::Meta,
        Key::CapsLock => E::CapsLock,
        #[cfg(not(target_os = "macos"))]
        Key::Insert => E::Insert,
        #[cfg(not(target_os = "macos"))]
        Key::PrintScreen => E::PrintScr,
        Key::F(n) => match n {
            1 => E::F1,
            2 => E::F2,
            3 => E::F3,
            4 => E::F4,
            5 => E::F5,
            6 => E::F6,
            7 => E::F7,
            8 => E::F8,
            9 => E::F9,
            10 => E::F10,
            11 => E::F11,
            12 => E::F12,
            _ => return None,
        },
        #[allow(unreachable_patterns)]
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn held_keys_and_buttons_are_let_go() {
        let mut h = Held::default();
        for m in [
            Msg::Key { key: Key::Shift, down: true },
            Msg::MouseButton { button: MouseButton::Left, down: true },
            Msg::Key { key: Key::Char('a'), down: true },
            Msg::Key { key: Key::Char('a'), down: false },
            Msg::MouseButton { button: MouseButton::Right, down: true },
            Msg::MouseButton { button: MouseButton::Right, down: false },
            Msg::Key { key: Key::Control, down: true },
        ] {
            h.note(&m);
        }
        let r = h.releases();
        assert_eq!(
            format!("{r:?}"),
            format!(
                "{:?}",
                [
                    Msg::MouseButton { button: MouseButton::Left, down: false },
                    Msg::Key { key: Key::Control, down: false },
                    Msg::Key { key: Key::Shift, down: false },
                ]
            )
        );
        assert!(h.releases().is_empty(), "forgotten once let go");
    }

    #[test]
    fn moving_and_scrolling_press_nothing() {
        assert!(!presses(&Msg::MouseMove { x: 1, y: 1 }));
        assert!(!presses(&Msg::Scroll { dx: 0, dy: 1 }));
        assert!(presses(&Msg::MouseButton { button: MouseButton::Left, down: false }));
        assert!(presses(&Msg::Key { key: Key::Space, down: true }));
        assert!(presses(&Msg::Text("a".into())));
    }

    #[test]
    fn a_text_is_typed_a_letter_at_a_time_in_order() {
        let mut typed = Vec::new();
        let done: Result<(), ()> = letter_by_letter("Mật 😀|", || false, |letter| {
            typed.push(letter.to_owned());
            Ok(())
        });
        assert_eq!(done, Ok(()));
        assert_eq!(typed, ["M", "ậ", "t", " ", "😀", "|"]);
    }

    #[test]
    fn a_text_is_cut_off_when_their_input_is_stopped() {
        let typed = std::cell::Cell::new(0);
        let done: Result<(), ()> = letter_by_letter("secret", || typed.get() == 2, |_| {
            typed.set(typed.get() + 1);
            Ok(())
        });
        assert_eq!((done, typed.get()), (Ok(()), 2));
        let done = letter_by_letter("secret", || false, |_| Err("blocked"));
        assert_eq!(done, Err("blocked"));
    }

    /// Through the real injector, with a key no system has: nothing is typed.
    #[cfg(windows)]
    #[test]
    fn what_is_injected_is_remembered() {
        assert!(map_key(Key::F(24)).is_none());
        let pressed = Pressed::default();
        let injector = Injector::spawn(Control::new(), pressed.clone());
        assert!(!pressed.lately());
        injector.send(Msg::Key { key: Key::F(24), down: true });
        injector.send(Msg::Key { key: Key::F(24), down: false });
        let end = Instant::now() + Duration::from_secs(10);
        while !pressed.lately() {
            assert!(Instant::now() < end, "the press was never noted");
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

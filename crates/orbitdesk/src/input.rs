//! Input injection on the host. Runs on its own thread because the
//! platform input handles are not `Send` everywhere.

use crate::capture::{Control, Geometry};
use crate::pointer::Buttons;
use enigo::{Axis, Coordinate, Direction, Enigo, Keyboard, Mouse, Settings};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex, Weak};
use std::time::{Duration, Instant};
use orbitdesk_proto::msg::{Key, MouseButton, Msg, RemoteAction};
use tokio::sync::oneshot;
use tracing::warn;

/// How long after the other side's last press a press that arrives here is
/// still taken for theirs.
const THEIRS: Duration = Duration::from_secs(1);

/// The pause after each letter typed from a text. enigo hands Windows a whole
/// text in one burst, and a program that isn't keeping up can take a letter
/// for another: the first one has come out as the last.
const BETWEEN_LETTERS: Duration = Duration::from_millis(5);

/// The longest a program that is to quit waits for its input threads to let go.
const LET_GO: Duration = Duration::from_millis(400);

/// What the system is given to take a letting go in before the program ends:
/// as enigo notes of a Mac, events not yet handled when their sender goes are
/// lost.
const SETTLE: Duration = Duration::from_millis(100);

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
    /// Dropping it ends the input thread, which lets go of what is held.
    tx: Arc<mpsc::Sender<Cmd>>,
    /// How often the other side's input has been stopped. A text still being
    /// typed, or waiting to be, ends there.
    cuts: Arc<AtomicUsize>,
}

enum Cmd {
    /// With `Injector::cuts` as it was when this was sent.
    Input(Msg, usize),
    /// Let go of every key and mouse button the other side holds down.
    ReleaseAll,
    /// The program is to quit: let go, say so, and end.
    Quit(oneshot::Sender<()>),
}

/// The injectors of the sessions under way, so that a program which is to quit
/// has them all let go of what their visitors hold.
#[derive(Clone, Default)]
pub struct Injectors(Arc<Joined>);

#[derive(Default)]
struct Joined {
    /// The program is to quit: nothing more is pressed.
    quit: AtomicBool,
    all: Mutex<Vec<Weak<mpsc::Sender<Cmd>>>>,
}

impl Injectors {
    fn quitting(&self) -> bool {
        self.0.quit.load(Ordering::SeqCst)
    }

    fn join(&self, tx: &Arc<mpsc::Sender<Cmd>>) {
        let mut all = self.0.all.lock().unwrap();
        all.retain(|one| one.strong_count() > 0);
        all.push(Arc::downgrade(tx));
    }

    /// The program is to quit: from now on nothing is pressed here, and every
    /// key and button held for a session is let go. Waits for that, `LET_GO` at
    /// most; a thread that holds nothing answers at once.
    pub async fn let_go(&self) {
        self.0.quit.store(true, Ordering::SeqCst);
        let heard: Vec<_> = self
            .0
            .all
            .lock()
            .unwrap()
            .iter()
            .filter_map(Weak::upgrade)
            .filter_map(|tx| {
                let (done, heard) = oneshot::channel();
                tx.send(Cmd::Quit(done)).ok().map(|()| heard)
            })
            .collect();
        let _ = tokio::time::timeout(LET_GO, async {
            for one in heard {
                let _ = one.await;
            }
        })
        .await;
    }
}

/// What an input thread presses with.
trait Sink {
    /// `m` from the other side, sent when its input had been stopped `sent` times.
    fn input(&mut self, m: Msg, sent: usize);

    /// Let go of every key and button the other side holds: whether it held any.
    fn release(&mut self) -> bool;

    /// The program ends after this: see that the letting go gets there.
    fn settle(&mut self) {
        std::thread::sleep(SETTLE);
    }
}

/// An input thread's work, until its injector is dropped or the program is to
/// quit.
fn serve(rx: mpsc::Receiver<Cmd>, injectors: &Injectors, sink: &mut impl Sink) {
    while let Ok(c) = rx.recv() {
        match c {
            // What the other side still sends to a program that is to quit is
            // dropped.
            Cmd::Input(m, sent) => {
                if !injectors.quitting() {
                    sink.input(m, sent);
                }
            }
            Cmd::ReleaseAll => {
                sink.release();
            }
            Cmd::Quit(done) => {
                if sink.release() {
                    sink.settle();
                }
                let _ = done.send(());
                return;
            }
        }
    }
    // Release anything still held so the host isn't left with a stuck key or a
    // button down mid-drag.
    sink.release();
}

/// enigo, and what is held through it.
struct EnigoSink {
    enigo: Enigo,
    buttons: Buttons,
    held: Held,
    /// The keys pressed for their letters.
    #[cfg(target_os = "macos")]
    letters: crate::mac_keys::Letters,
    desk: crate::desktop::Follow,
    ctl: Arc<Control>,
    pressed: Pressed,
    /// `Injector::cuts`, and whether the program is to quit: a text ends there.
    stopped: Arc<AtomicUsize>,
    injectors: Injectors,
    /// Whether it is written down that this program presses keys.
    #[cfg(target_os = "linux")]
    noted: bool,
}

impl Sink for EnigoSink {
    fn input(&mut self, m: Msg, sent: usize) {
        self.desk.sync();
        self.held.note(&m);
        // Before and after: a long text takes a while.
        let press = presses(&m);
        if press {
            self.pressed.now();
        }
        #[cfg(target_os = "linux")]
        if press && !std::mem::replace(&mut self.noted, true) {
            crate::leftovers::here().typing();
        }
        let done = match m {
            Msg::Text(text) if cfg!(windows) => {
                let EnigoSink { enigo, pressed, stopped, injectors, .. } = self;
                letter_by_letter(&text, || stopped.load(Ordering::SeqCst) != sent || injectors.quitting(), |letter| {
                    pressed.now();
                    enigo.text(letter)
                })
            }
            m => self.apply(m),
        };
        if let Err(e) = done {
            warn!("input: {e}");
        }
        if press {
            self.pressed.now();
        }
    }

    fn release(&mut self) -> bool {
        self.desk.sync();
        let ups = self.held.releases();
        let any = !ups.is_empty();
        // Letting go completes a click that was held.
        if any {
            self.pressed.now();
        }
        for m in ups {
            let _ = self.apply(m);
        }
        any
    }
}

impl EnigoSink {
    fn apply(&mut self, m: Msg) -> Result<(), enigo::InputError> {
        #[cfg(target_os = "macos")]
        if let Msg::Key { key: Key::Char(letter), down } = m {
            return self.letter(letter, down);
        }
        apply(&mut self.enigo, &mut self.buttons, &self.ctl, m)
    }

    /// A letter on a Mac: by the key's code, never by its name, which enigo
    /// would look up in the keyboard layout from this thread (see `mac_keys`).
    /// enigo's own letting go, when it is dropped, is by the code then too.
    #[cfg(target_os = "macos")]
    fn letter(&mut self, letter: char, down: bool) -> Result<(), enigo::InputError> {
        use crate::mac_keys::Press;
        if !down {
            return match self.letters.release(letter) {
                Some(key) => self.enigo.raw(key, Direction::Release),
                None => Ok(()),
            };
        }
        match self.letters.press(letter, &crate::mac_keys::table(), self.held.shortcut()) {
            Press::Key(key) => self.enigo.raw(key, Direction::Press),
            Press::Text => self.enigo.text(&letter.to_string()),
            // Which letter is nobody's to read in a log.
            Press::Neither => {
                warn!("input: this keyboard layout has no key for a letter, so a shortcut with it was not pressed");
                Ok(())
            }
        }
    }
}

/// The desktop portal, which keeps its own list of what is held.
#[cfg(target_os = "linux")]
struct PortalSink {
    portal: crate::wayland::PortalInput,
    ctl: Arc<Control>,
    pressed: Pressed,
}

#[cfg(target_os = "linux")]
impl Sink for PortalSink {
    fn input(&mut self, m: Msg, _sent: usize) {
        let press = presses(&m);
        if press {
            self.pressed.now();
        }
        self.portal.apply(&self.ctl, m);
        if press {
            self.pressed.now();
        }
    }

    fn release(&mut self) -> bool {
        // Letting go completes a click that was held.
        self.pressed.now();
        self.portal.release_all()
    }

    fn settle(&mut self) {
        self.portal.flush();
    }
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

    /// Whether what goes down now may be a shortcut.
    #[cfg(target_os = "macos")]
    fn shortcut(&self) -> bool {
        self.keys.contains(&Key::Meta) || self.keys.contains(&Key::Control)
    }

    /// The messages that let go of everything held (forgotten after): mouse
    /// buttons, then modifiers, then other keys, then letters, the last pressed
    /// of each first: if one of them hangs, what matters most is up by then.
    pub(crate) fn releases(&mut self) -> Vec<Msg> {
        let buttons = std::mem::take(&mut self.buttons).into_iter().rev().map(|button| Msg::MouseButton { button, down: false });
        let mut keys = std::mem::take(&mut self.keys);
        keys.reverse();
        // Stable: each group stays in that order.
        keys.sort_by_key(|key| match key {
            Key::Shift | Key::Control | Key::Alt | Key::Meta => 0,
            Key::Char(_) => 2,
            _ => 1,
        });
        buttons.chain(keys.into_iter().map(|key| Msg::Key { key, down: false })).collect()
    }
}

impl Injector {
    #[cfg(not(target_os = "linux"))]
    pub fn spawn(ctl: Arc<Control>, pressed: Pressed, injectors: &Injectors) -> Self {
        Self::spawn_enigo(ctl, pressed, injectors)
    }

    /// On Wayland the desktop portal moves the mouse and types, when it
    /// offered to; otherwise enigo does (X11, or wlroots' virtual input).
    #[cfg(target_os = "linux")]
    pub fn spawn(ctl: Arc<Control>, pressed: Pressed, injectors: &Injectors, portal: Option<Arc<crate::wayland::Portal>>) -> Self {
        let Some(portal) = portal else { return Self::spawn_enigo(ctl, pressed, injectors) };
        Self::start(injectors, Arc::default(), move |rx, injectors| {
            // Dropping it at the end lets go of anything still held.
            let mut sink = PortalSink { portal: crate::wayland::PortalInput::new(portal), ctl, pressed };
            serve(rx, &injectors, &mut sink);
        })
    }

    fn spawn_enigo(ctl: Arc<Control>, pressed: Pressed, injectors: &Injectors) -> Self {
        let cuts = Arc::new(AtomicUsize::new(0));
        let stopped = cuts.clone();
        Self::start(injectors, cuts, move |rx, injectors| {
            let enigo = match Enigo::new(&Settings::default()) {
                Ok(e) => e,
                Err(e) => {
                    warn!("input injection unavailable: {e}");
                    return;
                }
            };
            let mut sink = EnigoSink {
                enigo,
                buttons: Buttons::new(),
                held: Held::default(),
                #[cfg(target_os = "macos")]
                letters: Default::default(),
                desk: Default::default(),
                ctl,
                pressed,
                stopped,
                injectors: injectors.clone(),
                #[cfg(target_os = "linux")]
                noted: false,
            };
            serve(rx, &injectors, &mut sink);
        })
    }

    /// An injector whose thread does `work`, and which `injectors` knows of.
    fn start(injectors: &Injectors, cuts: Arc<AtomicUsize>, work: impl FnOnce(mpsc::Receiver<Cmd>, Injectors) + Send + 'static) -> Self {
        let (tx, rx) = mpsc::channel::<Cmd>();
        let tx = Arc::new(tx);
        injectors.join(&tx);
        let theirs = injectors.clone();
        std::thread::Builder::new()
            .name("orbitdesk-input".into())
            .spawn(move || work(rx, theirs))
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
        // A Mac's letters don't come this way: see `EnigoSink::letter`.
        #[cfg(not(target_os = "macos"))]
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

        let key = |key, down| Msg::Key { key, down };
        let button = |button, down| Msg::MouseButton { button, down };
        for k in [Key::Meta, Key::Char('q'), Key::Tab, Key::Shift, Key::Char('w'), Key::F(1)] {
            h.note(&key(k, true));
        }
        h.note(&button(MouseButton::Left, true));
        h.note(&button(MouseButton::Right, true));
        let ups = [
            button(MouseButton::Right, false),
            button(MouseButton::Left, false),
            key(Key::Shift, false),
            key(Key::Meta, false),
            key(Key::F(1), false),
            key(Key::Tab, false),
            key(Key::Char('w'), false),
            key(Key::Char('q'), false),
        ];
        assert_eq!(h.releases(), ups);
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

    /// A made-up input thread, which writes down what it is to do.
    struct Written {
        held: Held,
        log: Arc<Mutex<Vec<String>>>,
        /// How long letting go takes.
        slow: Duration,
        /// Whether letting a letter go never returns.
        hangs: bool,
    }

    impl Sink for Written {
        fn input(&mut self, m: Msg, _sent: usize) {
            self.held.note(&m);
            self.log.lock().unwrap().push(format!("{m:?}"));
        }

        fn release(&mut self) -> bool {
            let ups = self.held.releases();
            if !ups.is_empty() {
                std::thread::sleep(self.slow);
            }
            for m in &ups {
                if self.hangs && matches!(m, Msg::Key { key: Key::Char(_), .. }) {
                    std::thread::sleep(Duration::from_secs(3600));
                }
                self.log.lock().unwrap().push(format!("{m:?}"));
            }
            !ups.is_empty()
        }

        fn settle(&mut self) {
            self.log.lock().unwrap().push("settled".into());
        }
    }

    fn written(injectors: &Injectors, slow: Duration) -> (Injector, Arc<Mutex<Vec<String>>>) {
        let log = Arc::new(Mutex::new(Vec::new()));
        let mut sink = Written { held: Held::default(), log: log.clone(), slow, hangs: false };
        let injector = Injector::start(injectors, Arc::default(), move |rx, injectors| serve(rx, &injectors, &mut sink));
        (injector, log)
    }

    /// Until the thread has written `n` lines.
    fn lines(log: &Mutex<Vec<String>>, n: usize) {
        let end = Instant::now() + Duration::from_secs(10);
        while log.lock().unwrap().len() < n {
            assert!(Instant::now() < end, "fewer than {n} lines");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn said(m: Msg) -> String {
        format!("{m:?}")
    }

    /// Told to quit while a visitor holds a key and a button: both are let go
    /// before the program is done, and nothing is pressed after.
    #[test]
    fn a_program_that_quits_lets_go_of_what_a_visitor_holds() {
        let core = crate::screens::testing::core(crate::screens::testing::NOWHERE, |_| {});
        let (injector, log) = written(&core.injectors, Duration::ZERO);
        injector.send(Msg::Key { key: Key::Meta, down: true });
        injector.send(Msg::MouseButton { button: MouseButton::Left, down: true });
        lines(&log, 2);
        let began = Instant::now();
        core.end_for_quit_blocking();
        assert!(began.elapsed() < Duration::from_secs(2), "{:?}", began.elapsed());
        let ups = [said(Msg::MouseButton { button: MouseButton::Left, down: false }), said(Msg::Key { key: Key::Meta, down: false }), "settled".into()];
        assert_eq!(log.lock().unwrap()[2..], ups);

        // Neither this session nor one let in later types any more.
        injector.send(Msg::Key { key: Key::Space, down: true });
        let (late, late_log) = written(&core.injectors, Duration::ZERO);
        late.send(Msg::Key { key: Key::Space, down: true });
        late.send(Msg::Text("x".into()));
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(log.lock().unwrap().len(), 5);
        assert!(late_log.lock().unwrap().is_empty());
    }

    #[test]
    fn quitting_waits_for_nothing_where_nothing_is_held_and_never_for_long() {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap();
        let injectors = Injectors::default();
        let (idle, log) = written(&injectors, Duration::ZERO);
        idle.send(Msg::MouseMove { x: 1, y: 1 });
        lines(&log, 1);
        let began = Instant::now();
        runtime.block_on(injectors.let_go());
        assert!(began.elapsed() < LET_GO, "{:?}", began.elapsed());
        assert_eq!(*log.lock().unwrap(), [said(Msg::MouseMove { x: 1, y: 1 })], "nothing to settle");

        // One that can't let go in time is not waited for.
        let injectors = Injectors::default();
        let (stuck, log) = written(&injectors, Duration::from_secs(5));
        stuck.send(Msg::Key { key: Key::Shift, down: true });
        lines(&log, 1);
        let began = Instant::now();
        runtime.block_on(injectors.let_go());
        let took = began.elapsed();
        assert!(took >= LET_GO && took < Duration::from_secs(3), "{took:?}");
    }

    /// Were letting a letter go ever to hang, as Cmd+Q's Q on the way out:
    /// Cmd is up by then.
    #[test]
    fn a_letter_that_never_goes_leaves_no_modifier_held() {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap();
        let injectors = Injectors::default();
        let log = Arc::new(Mutex::new(Vec::new()));
        let mut sink = Written { held: Held::default(), log: log.clone(), slow: Duration::ZERO, hangs: true };
        let stuck = Injector::start(&injectors, Arc::default(), move |rx, injectors| serve(rx, &injectors, &mut sink));
        stuck.send(Msg::Key { key: Key::Meta, down: true });
        stuck.send(Msg::Key { key: Key::Char('q'), down: true });
        lines(&log, 2);
        let began = Instant::now();
        runtime.block_on(injectors.let_go());
        assert!(began.elapsed() < Duration::from_secs(3), "{:?}", began.elapsed());
        assert_eq!(log.lock().unwrap()[2..], [said(Msg::Key { key: Key::Meta, down: false })]);
    }

    /// The list of injectors doesn't keep one going after its session.
    #[test]
    fn a_session_that_ends_still_lets_go() {
        let injectors = Injectors::default();
        let (injector, log) = written(&injectors, Duration::ZERO);
        injector.send(Msg::Key { key: Key::Alt, down: true });
        drop(injector);
        lines(&log, 2);
        assert_eq!(log.lock().unwrap()[1], said(Msg::Key { key: Key::Alt, down: false }));
    }

    /// enigo's own look-up of a letter ends a Mac's program with a window.
    #[cfg(target_os = "macos")]
    #[test]
    fn no_letter_goes_to_enigo_by_its_name() {
        assert_eq!(map_key(Key::Char('a')), None);
    }

    /// Through the real injector, with a key no system has: nothing is typed.
    #[cfg(windows)]
    #[test]
    fn what_is_injected_is_remembered() {
        assert!(map_key(Key::F(24)).is_none());
        let pressed = Pressed::default();
        let injector = Injector::spawn(Control::new(), pressed.clone(), &Injectors::default());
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

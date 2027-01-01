//! The mouse pointer of this computer: where it is, and its buttons.
//!
//! On a Mac both are done here rather than by enigo. enigo turns the pointer's
//! place over by the height of the display that was the main one when it was
//! made, and asks NSEvent for it, which a program without AppKit's loop may
//! count from an old height too. It posts a click at that place, so once the
//! displays have changed the click lands elsewhere and takes the pointer along.
//! CoreGraphics counts from the main display's top left, with nothing to turn
//! over: the place is asked of it, and the buttons are pressed with it. A move
//! just posted may not be carried out yet when asked, so a press right behind
//! one goes where that move went.

use enigo::NewConError;
#[cfg(not(target_os = "macos"))]
use enigo::{Enigo, InputError};
#[cfg(not(target_os = "macos"))]
use orbitdesk_proto::msg::{Key, MouseButton};

/// Tells where the pointer is, in the coordinates input is injected in.
pub struct Pointer {
    #[cfg(not(target_os = "macos"))]
    enigo: Enigo,
}

#[cfg(not(target_os = "macos"))]
impl Pointer {
    pub fn new() -> Result<Self, NewConError> {
        Ok(Pointer { enigo: Enigo::new(&enigo::Settings::default())? })
    }

    pub fn place(&self) -> Option<(i32, i32)> {
        use enigo::Mouse;
        self.enigo.location().ok()
    }
}

#[cfg(target_os = "macos")]
impl Pointer {
    pub fn new() -> Result<Self, NewConError> {
        Ok(Pointer {})
    }

    pub fn place(&self) -> Option<(i32, i32)> {
        mac::place().map(|at| (at.x.floor() as i32, at.y.floor() as i32))
    }
}

/// Presses and releases the mouse's buttons for the other side. It has to be
/// told of the moves made and the keys pressed too.
#[cfg(not(target_os = "macos"))]
pub struct Buttons;

#[cfg(not(target_os = "macos"))]
impl Buttons {
    pub fn new() -> Self {
        Buttons
    }

    pub fn set(&mut self, enigo: &mut Enigo, button: MouseButton, down: bool) -> Result<(), InputError> {
        use enigo::{Button, Direction, Mouse};
        let button = match button {
            MouseButton::Left => Button::Left,
            MouseButton::Right => Button::Right,
            MouseButton::Middle => Button::Middle,
            MouseButton::Back => Button::Back,
            MouseButton::Forward => Button::Forward,
        };
        enigo.button(button, if down { Direction::Press } else { Direction::Release })
    }

    /// Only a Mac's presses have to say where the pointer went and what keys
    /// are held.
    pub fn moved(&mut self, _x: i32, _y: i32) {}

    pub fn key(&mut self, _key: Key, _down: bool) {}
}

#[cfg(target_os = "macos")]
pub use mac::Buttons;

/// What a Mac's button events are to say, apart from the calls that make them
/// so that it is tested everywhere.
#[cfg(any(target_os = "macos", test))]
mod rules {
    use orbitdesk_proto::msg::{Key, MouseButton};
    use std::time::{Duration, Instant};

    /// The event's type, its CGMouseButton and, for a button beyond the first
    /// two, its number (CGEventTypes.h).
    pub fn event(button: MouseButton, down: bool) -> (u32, u32, Option<i64>) {
        let other = if down { 25 } else { 26 };
        match button {
            MouseButton::Left => (if down { 1 } else { 2 }, 0, None),
            MouseButton::Right => (if down { 3 } else { 4 }, 1, None),
            MouseButton::Middle => (other, 2, Some(2)),
            MouseButton::Back => (other, 2, Some(3)),
            MouseButton::Forward => (other, 2, Some(4)),
        }
    }

    /// A place as CoreGraphics counts it (CGPoint): from the main display's
    /// top left, in points.
    #[repr(C)]
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct Point {
        pub x: f64,
        pub y: f64,
    }

    /// For how long after a move was posted a press takes its place from it. By
    /// then the system has carried the move out.
    const FRESH: Duration = Duration::from_millis(250);

    /// Where a press or release goes. Right behind a move of the visitor's the
    /// system may still say where the pointer was, so a fresh move says it
    /// instead. Otherwise the system is asked, and so a person at the Mac who
    /// has moved the mouse since is not overruled. Nor is a move followed to a
    /// place on no display: the system holds the pointer at an edge there.
    pub fn place_of_press(
        moved: Option<(Point, Instant)>,
        now: Instant,
        system: Point,
        on_a_display: impl Fn(Point) -> bool,
    ) -> Point {
        match moved {
            Some((to, when)) if now.duration_since(when) < FRESH && on_a_display(to) => to,
            _ => system,
        }
    }

    /// How far apart, each way, two presses can be and still be one row, in
    /// points: less than half a row of a Finder list, so clicks on two things
    /// stay two. No less, for the hand shakes in the visitor's window, which
    /// usually shows the Mac smaller: 2560 points in 900 pixels make 8 points
    /// some 3 of their pixels.
    const APART: f64 = 8.0;

    /// Which click in a row a press is: another press of the same button, at
    /// about the same place and within the system's double-click time, makes a
    /// double click, then a triple one. An app learns it from the event, and for
    /// an event a program made, that program has to count.
    #[derive(Default)]
    pub struct Clicks {
        /// The last press: its button, when it was, and where its row began.
        last: Option<(MouseButton, Instant, Point)>,
        /// What each button's last press counted, for its release to say too.
        counts: [i64; 5],
    }

    impl Clicks {
        /// The count to send with `button` going down at `at`, or back up.
        pub fn count(&mut self, button: MouseButton, down: bool, at: Point, now: Instant, within: Duration) -> i64 {
            let count = &mut self.counts[button as usize];
            if down {
                let began = self.last.and_then(|(last, when, from)| {
                    let near = (at.x - from.x).abs() <= APART && (at.y - from.y).abs() <= APART;
                    (last == button && now.duration_since(when) < within && near).then_some(from)
                });
                *count = if began.is_some() { *count + 1 } else { 1 };
                self.last = Some((button, now, began.unwrap_or(at)));
            }
            *count
        }
    }

    /// What every event carries: not coalesced, and a bit that events from
    /// real hardware have (as enigo sets it).
    pub const FLAGS: u64 = 0x0000_0100 | 0x2000_0000;

    /// The event flags after `key` went down or up. An event made here has to
    /// say what is held, or Cmd+click is a plain click; these are the bits
    /// enigo keeps for the same keys.
    pub fn flags(held: u64, key: Key, down: bool) -> u64 {
        let of_key = match key {
            Key::Shift => 0x0002_0002,
            Key::Control => 0x0004_0001,
            Key::Alt => 0x0008_0020,
            Key::Meta => 0x0010_0008,
            // It stays on until pressed again.
            Key::CapsLock if down => return held ^ 0x0001_0080,
            _ => return held,
        };
        if down {
            held | of_key
        } else {
            held & !of_key
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn each_button_goes_down_and_up_as_itself() {
            let all = [
                (MouseButton::Left, (1, 0, None), (2, 0, None)),
                (MouseButton::Right, (3, 1, None), (4, 1, None)),
                (MouseButton::Middle, (25, 2, Some(2)), (26, 2, Some(2))),
                (MouseButton::Back, (25, 2, Some(3)), (26, 2, Some(3))),
                (MouseButton::Forward, (25, 2, Some(4)), (26, 2, Some(4))),
            ];
            for (button, down, up) in all {
                assert_eq!(event(button, true), down, "{button:?}");
                assert_eq!(event(button, false), up, "{button:?}");
            }
        }

        #[test]
        fn a_press_right_behind_a_move_goes_where_the_move_went() {
            let moved = Instant::now();
            let to = Point { x: 300.0, y: 200.0 };
            let before = Point { x: 10.0, y: 20.0 };
            let press = |after: u64, system: Point| {
                let now = moved + Duration::from_millis(after);
                place_of_press(Some((to, moved)), now, system, |_| true)
            };
            // While the move is fresh, carried out or not.
            assert_eq!(press(0, before), to);
            assert_eq!(press(249, before), to);
            // Later the system knows best: the move carried out, or the pointer
            // moved again by a person at the Mac.
            assert_eq!(press(250, to), to);
            let theirs = Point { x: 900.0, y: 900.0 };
            assert_eq!(press(2000, theirs), theirs);
            // No move yet, and a move to where there is no display.
            assert_eq!(place_of_press(None, moved, before, |_| true), before);
            assert_eq!(place_of_press(Some((to, moved)), moved, before, |at| at != to), before);
        }

        /// Presses of a button at a place, so many milliseconds in, and what
        /// each is counted as.
        fn clicking() -> impl FnMut(MouseButton, bool, (f64, f64), u64) -> i64 {
            let (start, mut clicks) = (Instant::now(), Clicks::default());
            move |button, down, (x, y), ms| {
                let now = start + Duration::from_millis(ms);
                clicks.count(button, down, Point { x, y }, now, Duration::from_millis(500))
            }
        }

        #[test]
        fn quick_presses_in_one_place_are_counted_up() {
            let mut click = clicking();
            assert_eq!(click(MouseButton::Left, true, (100.0, 100.0), 0), 1);
            assert_eq!(click(MouseButton::Left, false, (100.0, 100.0), 50), 1);
            assert_eq!(click(MouseButton::Left, true, (106.0, 95.0), 200), 2);
            assert_eq!(click(MouseButton::Left, false, (106.0, 95.0), 250), 2);
            assert_eq!(click(MouseButton::Left, true, (108.0, 92.0), 400), 3);
            // Too late to go on with the row.
            assert_eq!(click(MouseButton::Left, true, (108.0, 92.0), 900), 1);
        }

        #[test]
        fn quick_clicks_on_two_things_are_not_a_double_click() {
            let mut click = clicking();
            assert_eq!(click(MouseButton::Left, true, (100.0, 100.0), 0), 1);
            assert_eq!(click(MouseButton::Left, true, (300.0, 100.0), 100), 1);
            assert_eq!(click(MouseButton::Left, true, (300.0, 109.0), 150), 1);
            // A row doesn't creep along: each is held against where it began.
            assert_eq!(click(MouseButton::Left, true, (308.0, 109.0), 200), 2);
            assert_eq!(click(MouseButton::Left, true, (316.0, 109.0), 250), 1);
        }

        #[test]
        fn another_button_ends_the_row() {
            let mut click = clicking();
            let here = (100.0, 100.0);
            assert_eq!(click(MouseButton::Left, true, here, 0), 1);
            assert_eq!(click(MouseButton::Left, false, here, 30), 1);
            assert_eq!(click(MouseButton::Right, true, here, 60), 1);
            assert_eq!(click(MouseButton::Right, false, here, 90), 1);
            assert_eq!(click(MouseButton::Left, true, here, 120), 1);
            assert_eq!(click(MouseButton::Left, true, here, 150), 2);
            // A release says what its own press did.
            assert_eq!(click(MouseButton::Middle, true, here, 180), 1);
            assert_eq!(click(MouseButton::Left, false, here, 210), 2);
        }

        #[test]
        fn modifiers_are_said_for_as_long_as_they_are_held() {
            const SHIFT: u64 = 0x0002_0000;
            const CONTROL: u64 = 0x0004_0000;
            const OPTION: u64 = 0x0008_0000;
            const COMMAND: u64 = 0x0010_0000;
            const CAPS_LOCK: u64 = 0x0001_0000;
            let said = |held: u64| held & (SHIFT | CONTROL | OPTION | COMMAND | CAPS_LOCK);
            let mut held = FLAGS;
            for (key, bit) in [(Key::Shift, SHIFT), (Key::Control, CONTROL), (Key::Alt, OPTION), (Key::Meta, COMMAND)] {
                held = flags(held, key, true);
                assert_eq!(said(held), bit, "{key:?}");
                held = flags(held, key, false);
                assert_eq!(held, FLAGS, "{key:?}");
            }
            held = flags(flags(held, Key::Meta, true), Key::Shift, true);
            assert_eq!(said(held), COMMAND | SHIFT);
            held = flags(held, Key::Meta, false);
            assert_eq!(said(held), SHIFT);
            held = flags(held, Key::Shift, false);
            // On with one press, off with the next.
            held = flags(flags(held, Key::CapsLock, true), Key::CapsLock, false);
            assert_eq!(said(held), CAPS_LOCK);
            held = flags(flags(held, Key::CapsLock, true), Key::CapsLock, false);
            assert_eq!(held, FLAGS);
            assert_eq!(flags(held, Key::Char('a'), true), held);
        }
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use super::rules::{self, Clicks, Point};
    use enigo::{Enigo, InputError};
    use orbitdesk_proto::msg::{Key, MouseButton};
    use std::ffi::{c_char, c_void};
    use std::time::{Duration, Instant};

    const CLICK_STATE: u32 = 1; // kCGMouseEventClickState
    const BUTTON_NUMBER: u32 = 3; // kCGMouseEventButtonNumber
    const USER_DATA: u32 = 42; // kCGEventSourceUserData
    const PRIVATE: i32 = -1; // kCGEventSourceStatePrivate
    const HID_TAP: u32 = 0; // kCGHIDEventTap

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGGetDisplaysWithPoint(at: Point, most: u32, displays: *mut u32, count: *mut u32) -> i32;
        fn CGEventSourceCreate(state: i32) -> *mut c_void;
        fn CGEventCreate(source: *mut c_void) -> *mut c_void;
        fn CGEventGetLocation(event: *mut c_void) -> Point;
        fn CGEventCreateMouseEvent(source: *mut c_void, kind: u32, at: Point, button: u32) -> *mut c_void;
        fn CGEventSetIntegerValueField(event: *mut c_void, field: u32, value: i64);
        fn CGEventSetFlags(event: *mut c_void, flags: u64);
        fn CGEventPost(tap: u32, event: *mut c_void);
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFRelease(object: *const c_void);
    }

    // NSEvent is AppKit's.
    #[link(name = "AppKit", kind = "framework")]
    unsafe extern "C" {}

    #[link(name = "objc")]
    unsafe extern "C" {
        fn objc_getClass(name: *const c_char) -> *const c_void;
        fn sel_registerName(name: *const c_char) -> *const c_void;
        fn objc_msgSend();
    }

    /// An event or event source, released when dropped.
    struct Owned(*mut c_void);

    impl Drop for Owned {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { CFRelease(self.0) };
            }
        }
    }

    /// Where the pointer is, from the main display's top left, in points.
    pub fn place() -> Option<Point> {
        let event = Owned(unsafe { CGEventCreate(std::ptr::null_mut()) });
        (!event.0.is_null()).then(|| unsafe { CGEventGetLocation(event.0) })
    }

    fn on_a_display(at: Point) -> bool {
        let (mut display, mut count) = (0, 0);
        let asked = unsafe { CGGetDisplaysWithPoint(at, 1, &mut display, &mut count) };
        asked == 0 && count > 0
    }

    /// How soon a second press makes a double click: `NSEvent.doubleClickInterval`.
    fn double_click() -> Duration {
        let send = objc_msgSend as unsafe extern "C" fn();
        let seconds = unsafe {
            let ask: unsafe extern "C" fn(*const c_void, *const c_void) -> f64 = std::mem::transmute(send);
            ask(objc_getClass(c"NSEvent".as_ptr()), sel_registerName(c"doubleClickInterval".as_ptr()))
        };
        Duration::try_from_secs_f64(seconds).ok().filter(|d| !d.is_zero()).unwrap_or(Duration::from_millis(500))
    }

    pub struct Buttons {
        source: Owned,
        clicks: Clicks,
        /// As `rules::flags` counts them from the keys pressed.
        flags: u64,
        double_click: Duration,
        /// Where the visitor's last move went, and when it was posted.
        moved: Option<(Point, Instant)>,
    }

    impl Buttons {
        pub fn new() -> Self {
            Buttons {
                // A private one, as enigo's is. Null would do too.
                source: Owned(unsafe { CGEventSourceCreate(PRIVATE) }),
                clicks: Clicks::default(),
                flags: rules::FLAGS,
                double_click: double_click(),
                moved: None,
            }
        }

        /// A move to (x, y) has just been posted.
        pub fn moved(&mut self, x: i32, y: i32) {
            self.moved = Some((Point { x: x.into(), y: y.into() }, Instant::now()));
        }

        fn place_of_press(&self) -> Option<Point> {
            Some(rules::place_of_press(self.moved, Instant::now(), place()?, on_a_display))
        }

        /// The event for `button` going down or up at `at`, not yet sent.
        fn event(&mut self, button: MouseButton, down: bool, at: Point) -> Option<Owned> {
            let (kind, which, number) = rules::event(button, down);
            let event = Owned(unsafe { CGEventCreateMouseEvent(self.source.0, kind, at, which) });
            if event.0.is_null() {
                return None;
            }
            let count = self.clicks.count(button, down, at, Instant::now(), self.double_click);
            unsafe {
                if let Some(number) = number {
                    CGEventSetIntegerValueField(event.0, BUTTON_NUMBER, number);
                }
                CGEventSetIntegerValueField(event.0, CLICK_STATE, count);
                // What enigo marks its events with.
                CGEventSetIntegerValueField(event.0, USER_DATA, enigo::EVENT_MARKER.into());
                CGEventSetFlags(event.0, self.flags);
            }
            Some(event)
        }

        /// Posted where enigo posts, so block input knows it for ours by the
        /// process it comes from.
        pub fn set(&mut self, _: &mut Enigo, button: MouseButton, down: bool) -> Result<(), InputError> {
            let event = self
                .place_of_press()
                .and_then(|at| self.event(button, down, at))
                .ok_or(InputError::Simulate("failed making the mouse button's event"))?;
            unsafe { CGEventPost(HID_TAP, event.0) };
            Ok(())
        }

        pub fn key(&mut self, key: Key, down: bool) {
            self.flags = rules::flags(self.flags, key, down);
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        unsafe extern "C" {
            fn CGEventGetType(event: *mut c_void) -> u32;
            fn CGEventGetFlags(event: *mut c_void) -> u64;
            fn CGEventGetIntegerValueField(event: *mut c_void, field: u32) -> i64;
        }

        /// Made and read back, never posted: nothing is clicked.
        #[test]
        fn a_buttons_event_says_what_was_meant() {
            let mut buttons = Buttons::new();
            buttons.key(Key::Meta, true);
            let at = Point { x: -12.0, y: 34.0 };
            buttons.event(MouseButton::Forward, true, at).expect("first press");
            let event = buttons.event(MouseButton::Forward, true, at).expect("second press");
            unsafe {
                assert_eq!(CGEventGetType(event.0), 25);
                assert_eq!(CGEventGetLocation(event.0), at);
                assert_eq!(CGEventGetIntegerValueField(event.0, BUTTON_NUMBER), 4);
                assert_eq!(CGEventGetIntegerValueField(event.0, CLICK_STATE), 2);
                assert_eq!(CGEventGetIntegerValueField(event.0, USER_DATA), i64::from(enigo::EVENT_MARKER));
                assert_eq!(CGEventGetFlags(event.0) & 0x0010_0000, 0x0010_0000, "Command");
            }
            assert!(place().is_some());
        }

        /// Nothing is moved: the move is only noted.
        #[test]
        fn a_press_takes_its_place_from_a_move_just_made() {
            // The main display begins at (0, 0).
            assert!(on_a_display(Point { x: 1.0, y: 1.0 }));
            assert!(!on_a_display(Point { x: -1.0e6, y: -1.0e6 }));
            let mut buttons = Buttons::new();
            buttons.moved(5, 7);
            assert_eq!(buttons.place_of_press(), Some(Point { x: 5.0, y: 7.0 }));
        }
    }
}

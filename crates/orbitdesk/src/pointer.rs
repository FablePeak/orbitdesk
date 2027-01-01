//! The mouse pointer of this computer: where it is, and its buttons.
//!
//! On a Mac both are done here rather than by enigo. enigo turns the pointer's
//! place over by the height of the display that was the main one when it was
//! made, and asks NSEvent for it, which a program without AppKit's loop may
//! count from an old height too. It posts a click at that place, so once the
//! displays have changed the click lands elsewhere and takes the pointer along.
//! CoreGraphics counts from the main display's top left, with nothing to turn
//! over: the place is asked of it, and the buttons are pressed with it.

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
/// told of the keys pressed too.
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

    /// Only a Mac's clicks have to say what keys are held.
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

    /// Which click in a row a press is: another press of the same button within
    /// the system's double-click time makes a double click, then a triple one.
    /// An app learns it from the event, and for an event a program made, that
    /// program has to count.
    #[derive(Default)]
    pub struct Clicks([(i64, Option<Instant>); 5]);

    impl Clicks {
        /// The count to send with `button` going down, or back up.
        pub fn count(&mut self, button: MouseButton, down: bool, now: Instant, within: Duration) -> i64 {
            let (count, last) = &mut self.0[button as usize];
            if down {
                let in_a_row = last.is_some_and(|at| now.duration_since(at) < within);
                *count = if in_a_row { *count + 1 } else { 1 };
                *last = Some(now);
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
        fn quick_presses_of_a_button_are_counted_up() {
            let start = Instant::now();
            let at = |ms| start + Duration::from_millis(ms);
            let within = Duration::from_millis(500);
            let mut clicks = Clicks::default();
            let mut click = |button, down, ms| clicks.count(button, down, at(ms), within);
            assert_eq!(click(MouseButton::Left, true, 0), 1);
            assert_eq!(click(MouseButton::Left, false, 50), 1);
            assert_eq!(click(MouseButton::Left, true, 200), 2);
            // Another button has a count of its own.
            assert_eq!(click(MouseButton::Right, true, 250), 1);
            assert_eq!(click(MouseButton::Left, false, 300), 2);
            assert_eq!(click(MouseButton::Left, true, 400), 3);
            // Too late to go on with the row.
            assert_eq!(click(MouseButton::Left, true, 900), 1);
            assert_eq!(click(MouseButton::Left, false, 2000), 1);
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
    use super::rules::{self, Clicks};
    use enigo::{Enigo, InputError};
    use orbitdesk_proto::msg::{Key, MouseButton};
    use std::ffi::{c_char, c_void};
    use std::time::{Duration, Instant};

    const CLICK_STATE: u32 = 1; // kCGMouseEventClickState
    const BUTTON_NUMBER: u32 = 3; // kCGMouseEventButtonNumber
    const USER_DATA: u32 = 42; // kCGEventSourceUserData
    const PRIVATE: i32 = -1; // kCGEventSourceStatePrivate
    const HID_TAP: u32 = 0; // kCGHIDEventTap

    #[repr(C)]
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct Point {
        pub x: f64,
        pub y: f64,
    }

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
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
    }

    impl Buttons {
        pub fn new() -> Self {
            Buttons {
                // A private one, as enigo's is. Null would do too.
                source: Owned(unsafe { CGEventSourceCreate(PRIVATE) }),
                clicks: Clicks::default(),
                flags: rules::FLAGS,
                double_click: double_click(),
            }
        }

        /// The event for `button` going down or up at `at`, not yet sent.
        fn event(&mut self, button: MouseButton, down: bool, at: Point) -> Option<Owned> {
            let (kind, which, number) = rules::event(button, down);
            let event = Owned(unsafe { CGEventCreateMouseEvent(self.source.0, kind, at, which) });
            if event.0.is_null() {
                return None;
            }
            let count = self.clicks.count(button, down, Instant::now(), self.double_click);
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
            let event = place()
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
    }
}

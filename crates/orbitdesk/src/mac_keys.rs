//! Which key types which letter on a Mac.
//!
//! enigo asks the keyboard layout for it at every press and release, with the
//! system's text input source functions. In a program with a window macOS
//! allows those on the main thread only and ends one that calls them from
//! another, so the first letter a visitor typed ended Orbitdesk. Here the
//! layout is read into a table, on the main thread where there is a window,
//! and the input thread only looks into it and keeps the key it pressed.

use std::collections::HashMap;

#[cfg(target_os = "macos")]
pub use system::{table, watch};

/// The key for each letter a layout types, alone or with Shift.
type Keys = HashMap<char, u16>;

/// From what each key `types`, alone and with Shift. Where several type a
/// letter it is the last one's, as enigo has it.
fn keys(types: impl Fn(u16, bool) -> Option<char>) -> Keys {
    let mut keys = Keys::new();
    for key in 0..128 {
        for shift in [false, true] {
            if let Some(letter) = types(key, shift) {
                keys.insert(letter, key);
            }
        }
    }
    keys
}

/// The keys of the layouts a letter can be pressed by.
#[derive(Default)]
pub struct Table {
    /// The layout in use.
    layout: Keys,
    /// The ASCII capable one, macOS's own for shortcuts while the layout in
    /// use has no Latin letters, as a Russian or a Greek one has none.
    ascii: Keys,
}

impl Table {
    /// The key for `letter`. A shortcut has to come out as that letter's
    /// under any layout, so it is looked for in the ASCII capable one too; a
    /// letter merely typed isn't, as that key would type the other script.
    fn key(&self, letter: char, shortcut: bool) -> Option<u16> {
        if !shortcut {
            return self.layout.get(&letter).copied();
        }
        let latin = ('a'..='z').any(|a| self.layout.contains_key(&a));
        let (first, then) = if latin { (&self.layout, &self.ascii) } else { (&self.ascii, &self.layout) };
        first.get(&letter).or_else(|| then.get(&letter)).copied()
    }
}

/// What a letter going down is to do here.
#[derive(Debug, PartialEq)]
pub enum Press {
    /// Press this key.
    Key(u16),
    /// No key of the layout types it: type it as text.
    Text,
    /// A shortcut no layout has a key for: text would be no shortcut.
    Neither,
}

/// The letters held down for the other side, each with the key it went down
/// with.
#[derive(Default)]
pub struct Letters(HashMap<char, u16>);

impl Letters {
    /// `letter` goes down, or repeats; `shortcut`: Command or Control is held.
    pub fn press(&mut self, letter: char, table: &Table, shortcut: bool) -> Press {
        // A repeat is the same key, whatever the layout is by now.
        match self.0.get(&letter).copied().or_else(|| table.key(letter, shortcut)) {
            Some(key) => {
                self.0.insert(letter, key);
                Press::Key(key)
            }
            None if shortcut => Press::Neither,
            None => Press::Text,
        }
    }

    /// The key to let go as `letter` goes up: the one it went down with. None
    /// where it was typed as text, or never went down.
    pub fn release(&mut self, letter: char) -> Option<u16> {
        self.0.remove(&letter)
    }
}

#[cfg(target_os = "macos")]
mod system {
    use super::{keys, Keys, Table};
    use std::ffi::c_void;
    use std::sync::{Arc, Mutex};

    type Ref = *const c_void;
    type Callback = unsafe extern "C" fn(Ref, *mut c_void, Ref, Ref, Ref);

    const DISPLAY: u16 = 3; // kUCKeyActionDisplay
    const SHIFT: u32 = 2; // shiftKey >> 8
    const AT_ONCE: isize = 4; // CFNotificationSuspensionBehaviorDeliverImmediately

    #[link(name = "Carbon", kind = "framework")]
    unsafe extern "C" {
        static kTISPropertyUnicodeKeyLayoutData: Ref;
        static kTISNotifySelectedKeyboardInputSourceChanged: Ref;
        fn TISCopyCurrentKeyboardInputSource() -> Ref;
        fn TISCopyCurrentKeyboardLayoutInputSource() -> Ref;
        fn TISCopyCurrentASCIICapableKeyboardLayoutInputSource() -> Ref;
        fn TISGetInputSourceProperty(source: Ref, property: Ref) -> Ref;
        fn LMGetKbdType() -> u8;
        fn UCKeyTranslate(
            layout: *const u8,
            key: u16,
            action: u16,
            modifiers: u32,
            keyboard: u32,
            options: u32,
            dead_keys: *mut u32,
            most: usize,
            length: *mut usize,
            text: *mut u16,
        ) -> i32;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFDataGetBytePtr(data: Ref) -> *const u8;
        fn CFRelease(object: Ref);
        fn CFNotificationCenterGetDistributedCenter() -> Ref;
        fn CFNotificationCenterAddObserver(center: Ref, observer: Ref, callback: Callback, name: Ref, object: Ref, suspension: isize);
    }

    /// The table the window's main thread keeps, once `watch` was called.
    static KEPT: Mutex<Option<Arc<Table>>> = Mutex::new(None);

    /// The table of the layout in use. Where a window's main thread keeps it,
    /// that one, without waiting for that thread; else read here and now, as
    /// enigo does.
    pub fn table() -> Arc<Table> {
        let kept = KEPT.lock().unwrap().clone();
        kept.unwrap_or_else(|| Arc::new(read()))
    }

    /// For the program with the window, on its main thread before its loop
    /// runs: reads the layout, and again whenever another one is chosen.
    pub fn watch() {
        keep();
        // SAFETY: the observer is only a name for the registration, and stays.
        unsafe {
            CFNotificationCenterAddObserver(
                CFNotificationCenterGetDistributedCenter(),
                std::ptr::addr_of!(KEPT).cast(),
                chosen,
                kTISNotifySelectedKeyboardInputSourceChanged,
                std::ptr::null(),
                AT_ONCE,
            );
        }
    }

    fn keep() {
        let table = Arc::new(read());
        *KEPT.lock().unwrap() = Some(table);
    }

    /// Called by the main thread's loop.
    unsafe extern "C" fn chosen(_: Ref, _: *mut c_void, _: Ref, _: Ref, _: Ref) {
        keep();
    }

    /// With a window, only the main thread may call this.
    fn read() -> Table {
        // As enigo: a source without a layout's data, as an input method may
        // be, gives way to the layout under it, and that to the ASCII one.
        let layout = keys_of(TISCopyCurrentKeyboardInputSource)
            .or_else(|| keys_of(TISCopyCurrentKeyboardLayoutInputSource))
            .or_else(|| keys_of(TISCopyCurrentASCIICapableKeyboardLayoutInputSource));
        if layout.is_none() {
            tracing::warn!("input: the keyboard layout can't be read, so letters are typed as text");
        }
        let ascii = keys_of(TISCopyCurrentASCIICapableKeyboardLayoutInputSource);
        Table { layout: layout.unwrap_or_default(), ascii: ascii.unwrap_or_default() }
    }

    /// The keys of the input source `copy` gives, if it has a layout's data.
    fn keys_of(copy: unsafe extern "C" fn() -> Ref) -> Option<Keys> {
        // SAFETY: the data belongs to the source, which is released after the
        // last look at it.
        unsafe {
            let source = copy();
            if source.is_null() {
                return None;
            }
            let data = TISGetInputSourceProperty(source, kTISPropertyUnicodeKeyLayoutData);
            let found = (!data.is_null()).then(|| {
                let (layout, keyboard) = (CFDataGetBytePtr(data), u32::from(LMGetKbdType()));
                keys(|key, shift| types(layout, keyboard, key, shift))
            });
            CFRelease(source);
            found
        }
    }

    /// What `key` types on `layout`, if that is one letter.
    ///
    /// # Safety
    /// `layout` is the data of a source still held.
    unsafe fn types(layout: *const u8, keyboard: u32, key: u16, shift: bool) -> Option<char> {
        let (mut dead_keys, mut length, mut text) = (0, 0, [0u16; 1]);
        let modifiers = if shift { SHIFT } else { 0 };
        let status = unsafe { UCKeyTranslate(layout, key, DISPLAY, modifiers, keyboard, 0, &mut dead_keys, text.len(), &mut length, text.as_mut_ptr()) };
        if status != 0 || length != 1 {
            return None;
        }
        char::from_u32(text[0].into())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// CI's Mac has the US layout. Reads it as the host without a window
        /// does.
        #[test]
        fn the_table_has_the_letters_of_the_layout() {
            let table = table();
            for letter in ('a'..='z').chain('A'..='Z').chain('0'..='9') {
                assert!(table.layout.contains_key(&letter), "{letter}");
            }
            for (letter, key) in [('a', 0), ('A', 0), ('q', 12), ('!', 18)] {
                assert_eq!(table.layout.get(&letter), Some(&key), "{letter}");
            }
            assert_eq!(table.ascii.get(&'c'), Some(&8));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A layout with these keys: each types its first letter, and with Shift
    /// its second.
    fn of(layout: &[(u16, char, char)]) -> Keys {
        keys(|code, shift| layout.iter().find(|k| k.0 == code).map(|k| if shift { k.2 } else { k.1 }))
    }

    /// A Latin layout in use, which is the ASCII capable one as well.
    fn latin(layout: &[(u16, char, char)]) -> Table {
        Table { layout: of(layout), ascii: of(layout) }
    }

    #[test]
    fn a_letter_is_the_last_key_that_types_it() {
        // The keypad's 1 comes after the row's.
        let table = latin(&[(0, 'a', 'A'), (18, '1', '!'), (83, '1', '1')]);
        let mut held = Letters::default();
        for (letter, key) in [('a', 0), ('A', 0), ('!', 18), ('1', 83)] {
            assert_eq!(held.press(letter, &table, false), Press::Key(key), "{letter}");
        }
    }

    #[test]
    fn a_letter_the_layout_has_not_goes_as_text_and_not_as_a_shortcut() {
        let table = latin(&[(0, 'a', 'A')]);
        let mut held = Letters::default();
        assert_eq!(held.press('ậ', &table, false), Press::Text);
        assert_eq!(held.press('ậ', &table, true), Press::Neither);
        // Neither way is there anything to let go of.
        assert_eq!(held.release('ậ'), None);
    }

    #[test]
    fn a_shortcut_is_that_letters_under_any_layout() {
        let us = [(0, 'a', 'A'), (8, 'c', 'C'), (43, ',', '<')];
        let russian = Table { layout: of(&[(0, 'ф', 'Ф'), (8, 'с', 'С'), (22, '6', ',')]), ascii: of(&us) };
        let mut held = Letters::default();
        // Typed, the letter is the visitor's: the key for it would give ф.
        assert_eq!(held.press('a', &russian, false), Press::Text);
        // With Command or Control it is the ASCII layout's key, also for a
        // mark the layout in use has elsewhere.
        for (letter, key) in [('a', 0), ('c', 8), (',', 43)] {
            assert_eq!(held.press(letter, &russian, true), Press::Key(key), "{letter}");
        }

        // A Latin layout's own keys come first.
        let french = Table { layout: of(&[(0, 'q', 'Q'), (12, 'a', 'A')]), ascii: of(&us) };
        let mut held = Letters::default();
        assert_eq!(held.press('q', &french, true), Press::Key(0));
        assert_eq!(held.press('c', &french, true), Press::Key(8), "one it has not");
    }

    #[test]
    fn a_letter_goes_up_as_the_key_it_went_down_with() {
        let (us, french) = (latin(&[(0, 'a', 'A'), (12, 'q', 'Q')]), latin(&[(0, 'q', 'Q'), (12, 'a', 'A')]));
        let mut held = Letters::default();
        assert_eq!(held.press('q', &us, false), Press::Key(12));
        // Another layout is chosen while it is held, and it repeats.
        assert_eq!(held.press('q', &french, false), Press::Key(12));
        assert_eq!(held.release('q'), Some(12));
        assert_eq!(held.release('q'), None, "up already");
        assert_eq!(held.press('q', &french, false), Press::Key(0));
        assert_eq!(held.release('q'), Some(0));
    }
}

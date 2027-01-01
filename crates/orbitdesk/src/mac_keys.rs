//! Which key types which letter on a Mac.
//!
//! enigo asks the keyboard layout for it at every press and release, with the
//! system's text input source functions. In a program with a window macOS
//! allows those on the main thread only and ends one that calls them from
//! another, so the first letter a visitor typed ended Orbitdesk. Here the
//! layout is read into a table, on the main thread where there is a window,
//! and the input thread only looks into it and keeps the key it pressed.
//!
//! The other side sends a letter by name and the modifiers it holds, so the
//! key is chosen by what it types here with those.

use std::collections::HashMap;

use orbitdesk_proto::msg::Key;

#[cfg(target_os = "macos")]
pub use system::{table, watch};

/// The keypad's codes.
const KEYPAD: std::ops::RangeInclusive<u16> = 65..=92;
/// Where 0 to 9 are on a Mac keyboard's row, whatever a layout types there.
const DIGIT_ROW: [u16; 10] = [29, 18, 19, 20, 21, 23, 22, 26, 28, 25];

/// The keys of a layout, by what they type alone and with Shift.
#[derive(Default)]
struct Keys {
    alone: HashMap<char, u16>,
    shifted: HashMap<char, u16>,
}

/// From what each key `types`, alone and with Shift. Where several type the
/// same it is the first one: the main block's, not the keypad's or one left
/// over from an old keyboard.
fn keys(types: impl Fn(u16, bool) -> Option<char>) -> Keys {
    let mut keys = Keys::default();
    for key in 0..128 {
        for (shift, typed) in [(false, &mut keys.alone), (true, &mut keys.shifted)] {
            if let Some(letter) = types(key, shift).filter(|c| !c.is_control()) {
                typed.entry(letter).or_insert(key);
            }
        }
    }
    keys
}

impl Keys {
    /// The key that types `letter` with Shift as `shift` has it.
    fn with(&self, letter: char, shift: bool) -> Option<u16> {
        let typed = if shift { &self.shifted } else { &self.alone };
        typed.get(&letter).copied()
    }

    /// The key of `letter`, Shift or no Shift: one that types it alone before
    /// one that needs Shift.
    fn any(&self, letter: char) -> Option<u16> {
        self.with(letter, false).or_else(|| self.with(letter, true))
    }

    /// The key that types `digit` outside the keypad, alone or with Shift.
    fn beside_keypad(&self, digit: char) -> Option<u16> {
        [false, true].into_iter().filter_map(|shift| self.with(digit, shift)).find(|key| !KEYPAD.contains(key))
    }
}

/// The keys of the layouts a letter can be pressed by.
#[derive(Default)]
pub struct Table {
    /// The layout in use, by what a key types at once as it goes down: what
    /// is merely typed is pressed by these. A dead key types nothing then.
    typed: Keys,
    /// The layout in use, by what its keys show: for shortcuts and Option.
    layout: Keys,
    /// The ASCII capable one, macOS's own for shortcuts while the layout in
    /// use has no Latin letters, as a Russian or a Greek one has none.
    ascii: Keys,
}

impl Table {
    /// How `letter`, as it was sent, is typed while `held` is.
    fn press(&self, letter: char, held: &[Key]) -> Press {
        if held.contains(&Key::Meta) || held.contains(&Key::Control) {
            // A digit is its key in the row, which macOS's own shortcuts go
            // by: French wants Shift there, and Vietnamese types letters.
            if let Some(digit) = letter.to_digit(10) {
                let key = self.layout.beside_keypad(letter).or_else(|| self.ascii.beside_keypad(letter));
                return Press::Key(key.unwrap_or(DIGIT_ROW[digit as usize]));
            }
            // A shortcut is the letter's key, whatever Shift is. It has to
            // come out as that letter's under any layout, so the ASCII capable
            // one is asked too; text would be no shortcut.
            let latin = ('a'..='z').any(|a| self.layout.any(a).is_some());
            let (first, then) = if latin { (&self.layout, &self.ascii) } else { (&self.ascii, &self.layout) };
            return first.any(letter).or_else(|| then.any(letter)).map_or(Press::Neither, Press::Key);
        }
        let shift = held.contains(&Key::Shift);
        // What was typed there: the other side sends the small letter, and Shift.
        let typed = if shift { capital(letter) } else { letter };
        let key = if held.contains(&Key::Alt) {
            // Option makes other characters of a key, so it is the letter's
            // own key, of the layout in use: a digit's in the row, as above.
            let row = if letter.is_ascii_digit() { self.layout.beside_keypad(letter) } else { None };
            row.or_else(|| self.layout.any(letter))
        } else {
            // Merely typed: only a key that gives just that as it goes down,
            // with Shift as it is. A dead key waits for the next one instead,
            // and macOS loses the text of key events while it does.
            self.typed.with(typed, shift)
        };
        key.map_or(Press::Text(typed), Press::Key)
    }
}

/// `letter`'s capital, if that is one character.
fn capital(letter: char) -> char {
    let mut capitals = letter.to_uppercase();
    match (capitals.next(), capitals.next()) {
        (Some(capital), None) => capital,
        _ => letter,
    }
}

/// What a letter going down is to do here.
#[derive(Debug, PartialEq)]
pub enum Press {
    /// Press this key.
    Key(u16),
    /// No key gives it as things are: type this as text.
    Text(char),
    /// A shortcut no layout has a key for: text would be no shortcut.
    Neither,
}

/// The letters held down for the other side, each with the key it went down
/// with.
#[derive(Default)]
pub struct Letters(HashMap<char, u16>);

impl Letters {
    /// `letter` goes down, or repeats, while `held` is held.
    pub fn press(&mut self, letter: char, table: &Table, held: &[Key]) -> Press {
        // A repeat is the same key, whatever the layout and Shift are by now.
        if let Some(&key) = self.0.get(&letter) {
            return Press::Key(key);
        }
        let press = table.press(letter, held);
        if let Press::Key(key) = press {
            self.0.insert(letter, key);
        }
        press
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

    const DOWN: u16 = 0; // kUCKeyActionDown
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
        let in_use = keys_of(TISCopyCurrentKeyboardInputSource)
            .or_else(|| keys_of(TISCopyCurrentKeyboardLayoutInputSource))
            .or_else(|| keys_of(TISCopyCurrentASCIICapableKeyboardLayoutInputSource));
        if in_use.is_none() {
            tracing::warn!("input: the keyboard layout can't be read, so letters are typed as text");
        }
        let (typed, layout) = in_use.unwrap_or_default();
        let ascii = keys_of(TISCopyCurrentASCIICapableKeyboardLayoutInputSource).map(|(_, shown)| shown);
        Table { typed, layout, ascii: ascii.unwrap_or_default() }
    }

    /// The keys of the input source `copy` gives, if it has a layout's data: by
    /// what each types at once as it goes down, and by what it shows.
    fn keys_of(copy: unsafe extern "C" fn() -> Ref) -> Option<(Keys, Keys)> {
        with_layout(copy, |layout, keyboard| {
            // SAFETY: `with_layout` holds the layout while it is asked.
            let by = |action| keys(|key, shift| unsafe { types(layout, keyboard, key, shift, action) });
            (by(DOWN), by(DISPLAY))
        })
    }

    /// Looks at the layout of the input source `copy` gives, if it has the
    /// data of one: that data, and the kind of keyboard here.
    fn with_layout<T>(copy: unsafe extern "C" fn() -> Ref, look: impl FnOnce(*const u8, u32) -> T) -> Option<T> {
        // SAFETY: the data belongs to the source, which is released after the
        // last look at it.
        unsafe {
            let source = copy();
            if source.is_null() {
                return None;
            }
            let data = TISGetInputSourceProperty(source, kTISPropertyUnicodeKeyLayoutData);
            let found = (!data.is_null()).then(|| look(CFDataGetBytePtr(data), u32::from(LMGetKbdType())));
            CFRelease(source);
            found
        }
    }

    /// What `key` types on `layout`, if that is one letter: as it goes `DOWN`,
    /// where a dead key gives none, or as it would `DISPLAY` it.
    ///
    /// # Safety
    /// `layout` is the data of a source still held.
    unsafe fn types(layout: *const u8, keyboard: u32, key: u16, shift: bool, action: u16) -> Option<char> {
        let (mut dead_keys, mut length, mut text) = (0, 0, [0u16; 4]);
        let modifiers = if shift { SHIFT } else { 0 };
        let status = unsafe { UCKeyTranslate(layout, key, action, modifiers, keyboard, 0, &mut dead_keys, text.len(), &mut length, text.as_mut_ptr()) };
        if status != 0 || length != 1 || (action == DOWN && dead_keys != 0) {
            return None;
        }
        char::from_u32(text[0].into())
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::mac_keys::{Letters, Press};
        use orbitdesk_proto::msg::Key;

        /// CI's Mac has the US layout. Reads it as the host without a window
        /// does, and asks it again what each key chosen for a character types.
        #[test]
        fn every_ascii_character_comes_out_of_the_key_pressed_for_it() {
            let table = table();
            for character in ' '..='~' {
                // As a US keyboard's side sends it: the small letter, and Shift.
                let shift = character.is_ascii_uppercase() || "~!@#$%^&*()_+{}|:\"<>?".contains(character);
                let held: &[Key] = if shift { &[Key::Shift] } else { &[] };
                let press = Letters::default().press(character.to_ascii_lowercase(), &table, held);
                let Press::Key(key) = press else { panic!("{character:?}: {press:?}") };
                // SAFETY: `with_layout` holds the layout while it is asked.
                let typed = with_layout(TISCopyCurrentKeyboardInputSource, |layout, keyboard| unsafe { types(layout, keyboard, key, shift, DOWN) });
                assert_eq!(typed, Some(Some(character)), "key {key}, Shift {shift}");
            }
            // The main block's keys, not the keypad's.
            for (character, key) in [('a', 0), ('q', 12), ('1', 18), ('/', 44)] {
                assert_eq!(table.layout.any(character), Some(key), "{character}");
            }
            assert_eq!(table.layout.with('+', true), Some(24));
            assert_eq!(table.ascii.any('c'), Some(8));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHIFT: &[Key] = &[Key::Shift];
    const COMMAND: &[Key] = &[Key::Meta];
    const OPTION: &[Key] = &[Key::Alt];

    /// Some of the US layout: each key's letter, and with Shift. 70 and 77 are
    /// left over from an old keypad.
    const US: &[(u16, char, char)] = &[
        (0, 'a', 'A'),
        (8, 'c', 'C'),
        (18, '1', '!'),
        (19, '2', '@'),
        (21, '4', '$'),
        (24, '=', '+'),
        (43, ',', '<'),
        (44, '/', '?'),
        (47, '.', '>'),
        (69, '+', '+'),
        (70, '\u{1c}', '+'),
        (75, '/', '/'),
        (77, '\u{1e}', '/'),
        (83, '1', '1'),
        (86, '4', '4'),
    ];
    const FRENCH: &[(u16, char, char)] =
        &[(0, 'q', 'Q'), (12, 'a', 'A'), (19, 'é', '2'), (21, '\'', '4'), (33, '^', '¨'), (43, ';', '.'), (46, ',', '?'), (65, ',', '.'), (86, '4', '4')];
    const VIETNAMESE: &[(u16, char, char)] = &[(0, 'a', 'A'), (11, 'b', 'B'), (18, 'ă', '!'), (21, 'ô', '$'), (86, '4', '4')];
    const RUSSIAN: &[(u16, char, char)] = &[(0, 'ф', 'Ф'), (8, 'с', 'С'), (22, '6', ',')];

    fn on(layout: &[(u16, char, char)], code: u16, shift: bool) -> Option<char> {
        layout.iter().find(|k| k.0 == code).map(|k| if shift { k.2 } else { k.1 })
    }

    fn of(layout: &[(u16, char, char)]) -> Keys {
        keys(|code, shift| on(layout, code, shift))
    }

    /// A Latin layout in use, which is the ASCII capable one as well. The keys
    /// in `dead`, each alone or with Shift, wait for the next one.
    fn waiting(layout: &[(u16, char, char)], dead: &[(u16, bool)]) -> Table {
        let typed = keys(|code, shift| on(layout, code, shift).filter(|_| !dead.contains(&(code, shift))));
        Table { typed, layout: of(layout), ascii: of(layout) }
    }

    /// One with no dead keys.
    fn latin(layout: &[(u16, char, char)]) -> Table {
        waiting(layout, &[])
    }

    /// The Russian layout in use, with the US one as the ASCII capable one.
    fn russian() -> Table {
        Table { ascii: of(US), ..latin(RUSSIAN) }
    }

    /// What `letter` does as it first goes down.
    fn press(table: &Table, letter: char, held: &[Key]) -> Press {
        Letters::default().press(letter, table, held)
    }

    #[test]
    fn of_several_keys_the_first_is_the_one() {
        let us = latin(US);
        // Not the keypad's, nor what an old one left behind it.
        for (letter, key) in [('/', 44), ('1', 18), ('a', 0)] {
            assert_eq!(press(&us, letter, &[]), Press::Key(key), "{letter}");
        }
        for (letter, key) in [('?', 44), ('+', 24), ('/', 75)] {
            assert_eq!(press(&us, letter, SHIFT), Press::Key(key), "Shift {letter}");
        }
        // Without Shift only the keypad's key gives a plus.
        assert_eq!(press(&us, '+', &[]), Press::Key(69));
        assert_eq!(us.layout.any('\u{1e}'), None, "no key for a control character");
    }

    #[test]
    fn a_typed_letter_is_pressed_only_where_it_comes_out_as_sent() {
        let (us, french, russian) = (latin(US), latin(FRENCH), russian());
        // The capital while Shift is held, by its key or as text.
        assert_eq!(press(&us, 'a', SHIFT), Press::Key(0));
        assert_eq!(press(&us, 'é', SHIFT), Press::Text('É'));
        assert_eq!(press(&russian, 'a', SHIFT), Press::Text('A'));
        assert_eq!(press(&russian, 'ф', SHIFT), Press::Key(0));
        // One with two letters for a capital stays as it is.
        assert_eq!(press(&us, 'ß', SHIFT), Press::Text('ß'));
        // A German AltGr's "@" comes with no Shift, and "." needs Shift on a
        // French layout where it needs none on the other side's.
        assert_eq!(press(&us, '@', &[]), Press::Text('@'));
        assert_eq!(press(&french, '.', &[]), Press::Text('.'));
        assert_eq!(press(&french, '.', SHIFT), Press::Key(43));
        // Typed, a Latin letter is not the ASCII layout's key: that gives ф.
        assert_eq!(press(&russian, 'a', &[]), Press::Text('a'));
    }

    #[test]
    fn a_shortcut_is_that_letters_under_any_layout() {
        // The ASCII layout's key, also for a mark the layout in use has
        // elsewhere, whatever Shift is.
        for held in [COMMAND, &[Key::Control, Key::Shift]] {
            for (letter, key) in [('a', 0), ('c', 8), (',', 43), ('/', 44)] {
                assert_eq!(press(&russian(), letter, held), Press::Key(key), "{held:?} {letter}");
            }
        }
        // Command+Shift+"/" is the "/" key, whichever of its two it is sent as.
        for letter in ['/', '?'] {
            assert_eq!(press(&latin(US), letter, &[Key::Meta, Key::Shift]), Press::Key(44), "{letter}");
        }
        // A Latin layout's own keys come first, one that types the letter
        // alone before one that needs Shift.
        let french = Table { ascii: of(US), ..latin(FRENCH) };
        for (letter, key) in [('q', 0), (',', 46), ('.', 43), ('c', 8)] {
            assert_eq!(press(&french, letter, COMMAND), Press::Key(key), "{letter}");
        }
        assert_eq!(press(&french, 'ậ', COMMAND), Press::Neither);
    }

    #[test]
    fn a_shortcut_with_a_digit_is_the_rows_key_and_not_the_keypads() {
        // French wants Shift for it there.
        let french = latin(FRENCH);
        // Vietnamese types a letter there: the ASCII layout says where the
        // digit is, and where that is the Vietnamese one itself, the row does.
        let vietnamese = Table { ascii: of(US), ..latin(VIETNAMESE) };
        let only_vietnamese = latin(VIETNAMESE);
        for table in [&french, &vietnamese, &only_vietnamese] {
            for held in [COMMAND, &[Key::Meta, Key::Shift], &[Key::Control]] {
                assert_eq!(press(table, '4', held), Press::Key(21), "{held:?}");
            }
        }
        // Merely typed, it is whichever key gives it.
        assert_eq!(press(&french, '4', &[]), Press::Key(86));
    }

    #[test]
    fn a_character_is_typed_by_its_key_only_where_that_types_it_at_once() {
        // The Vietnamese vowels wait for a tone, and the text then is lost.
        let vietnamese = Table { ascii: of(US), ..waiting(VIETNAMESE, &[(0, false), (0, true), (18, false), (21, false)]) };
        assert_eq!(press(&vietnamese, 'a', &[]), Press::Text('a'));
        assert_eq!(press(&vietnamese, 'a', SHIFT), Press::Text('A'));
        assert_eq!(press(&vietnamese, 'ô', &[]), Press::Text('ô'));
        assert_eq!(press(&vietnamese, 'b', &[]), Press::Key(11));
        // A shortcut and Option find the key by what it shows.
        assert_eq!(press(&vietnamese, 'a', COMMAND), Press::Key(0));
        assert_eq!(press(&vietnamese, 'a', OPTION), Press::Key(0));
        // A French "^" would sit on the next letter.
        let french = waiting(FRENCH, &[(33, false), (33, true)]);
        assert_eq!(press(&french, '^', &[]), Press::Text('^'));
        assert_eq!(press(&french, 'a', &[]), Press::Key(12));
        assert_eq!(press(&french, '^', COMMAND), Press::Key(33));
    }

    #[test]
    fn with_option_it_is_the_letters_own_key() {
        assert_eq!(press(&latin(FRENCH), '4', OPTION), Press::Key(21), "the row's");
        assert_eq!(press(&latin(US), '@', OPTION), Press::Key(19));
        assert_eq!(press(&latin(US), 'ø', OPTION), Press::Text('ø'));
        // Of the layout in use only: Option makes its own characters of a key.
        assert_eq!(press(&russian(), 'a', OPTION), Press::Text('a'));
        assert_eq!(press(&russian(), 'a', &[Key::Alt, Key::Meta]), Press::Key(0), "a shortcut");
    }

    #[test]
    fn a_letter_goes_up_as_the_key_it_went_down_with() {
        let (us, french) = (latin(US), latin(FRENCH));
        let mut held = Letters::default();
        assert_eq!(held.press('a', &us, &[]), Press::Key(0));
        // It repeats when another layout is chosen, and Shift is held by now.
        assert_eq!(held.press('a', &french, SHIFT), Press::Key(0));
        assert_eq!(held.release('a'), Some(0));
        assert_eq!(held.release('a'), None, "up already");
        assert_eq!(held.press('a', &french, &[]), Press::Key(12));
        // Typed as text, there is nothing to let go of, and a repeat types it again.
        for _ in 0..2 {
            assert_eq!(held.press('ậ', &us, &[]), Press::Text('ậ'));
        }
        assert_eq!(held.release('ậ'), None);
    }
}

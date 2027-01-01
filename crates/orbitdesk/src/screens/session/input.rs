//! Keys, buttons and the wheel here, as messages for the other computer. No
//! interface here: what is held is kept, so nothing stays down over there.

use std::collections::BTreeSet;

use orbitdesk_proto::msg::{Key, MouseButton, Msg};

use crate::config::KeyboardMode;

/// A key that went down or up, as the view reports it.
#[derive(Clone, Copy, Debug, Default)]
pub struct KeyIn<'a> {
    /// The DOM's name: `"Enter"`, `"ArrowLeft"`, or the character typed.
    pub key: &'a str,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub cmd: bool,
    /// The character came from AltGr, so Control and Alt only typed it.
    pub alt_graph: bool,
}

/// The protocol's key for a DOM key name.
pub fn remote_key(name: &str) -> Option<Key> {
    Some(match name {
        "Enter" => Key::Enter,
        "Escape" => Key::Escape,
        "Backspace" => Key::Backspace,
        "Tab" => Key::Tab,
        " " => Key::Space,
        "Delete" => Key::Delete,
        "Insert" => Key::Insert,
        "Home" => Key::Home,
        "End" => Key::End,
        "PageUp" => Key::PageUp,
        "PageDown" => Key::PageDown,
        "ArrowLeft" => Key::Left,
        "ArrowRight" => Key::Right,
        "ArrowUp" => Key::Up,
        "ArrowDown" => Key::Down,
        "Shift" => Key::Shift,
        "Control" => Key::Control,
        "Alt" | "AltGraph" => Key::Alt,
        "Meta" => Key::Meta,
        _ => {
            if let Some(n) = name.strip_prefix('F').and_then(|n| n.parse::<u8>().ok()) {
                return (1..=24).contains(&n).then_some(Key::F(n));
            }
            let mut chars = name.chars();
            let c = chars.next()?;
            if chars.next().is_some() || c.is_control() {
                return None;
            }
            Key::Char(c.to_lowercase().next().unwrap_or(c))
        }
    })
}

fn modifier(key: Key) -> bool {
    matches!(key, Key::Shift | Key::Control | Key::Alt | Key::Meta)
}

/// What is held down here and sent as down over there.
#[derive(Default)]
pub struct Held {
    /// Keys sent down, by the name they came with.
    keys: Vec<(String, Key)>,
    buttons: BTreeSet<u8>,
    pointer: Option<(i32, i32)>,
    /// Wheel movement not yet a whole step.
    wheel: (f32, f32),
}

const BUTTONS: [MouseButton; 5] = [MouseButton::Left, MouseButton::Right, MouseButton::Middle, MouseButton::Back, MouseButton::Forward];

fn index(button: MouseButton) -> u8 {
    BUTTONS.iter().position(|b| *b == button).unwrap_or(0) as u8
}

impl Held {
    /// A key went down (or repeats) or up.
    ///
    /// `command_is_ctrl`: a Mac here controls another system, so Command
    /// means Control there.
    pub fn key(&mut self, k: KeyIn, down: bool, mode: KeyboardMode, command_is_ctrl: bool) -> Vec<Msg> {
        let mut out = Vec::new();
        let there = |key: Key| if key == Key::Meta && command_is_ctrl { Key::Control } else { key };
        let Some(key) = remote_key(k.key) else { return out };
        // Releases nobody reported (the window lost the focus, say).
        self.keys.retain(|(name, held)| {
            let gone = match name.as_str() {
                "Control" => !k.ctrl,
                "Alt" | "AltGraph" => !k.alt && !k.alt_graph,
                "Shift" => !k.shift,
                "Meta" => !k.cmd,
                _ => false,
            };
            if gone && name != k.key {
                out.push(Msg::Key { key: *held, down: false });
            }
            !(gone && name != k.key)
        });
        match mode {
            // Each key down and up over there as here.
            KeyboardMode::Map => {
                if down {
                    let held = self.keys.iter().any(|(name, _)| name == k.key);
                    // A held modifier's repeats say nothing new.
                    if !(held && modifier(key)) {
                        if !held {
                            self.keys.push((k.key.to_owned(), there(key)));
                        }
                        out.push(Msg::Key { key: there(key), down: true });
                    }
                } else {
                    self.release(k.key, &mut out);
                }
            }
            // Characters go as text (see `text`); this is every other key,
            // and shortcuts.
            KeyboardMode::Translate => {
                // Shift comes and goes with the key it belongs to.
                let mods = [
                    ("Control", k.ctrl && !k.alt_graph, Key::Control),
                    ("Alt", k.alt && !k.alt_graph, Key::Alt),
                    ("Meta", k.cmd, there(Key::Meta)),
                ];
                for (name, now, send) in mods {
                    let was = self.keys.iter().any(|(n, _)| n == name);
                    if now && !was && down {
                        self.keys.push((name.to_owned(), send));
                        out.push(Msg::Key { key: send, down: true });
                    } else if !now && was {
                        self.release(name, &mut out);
                    }
                }
                if modifier(key) {
                    if !down {
                        self.release(k.key, &mut out);
                    }
                    return out;
                }
                if down {
                    if k.shift {
                        out.push(Msg::Key { key: Key::Shift, down: true });
                    }
                    out.push(Msg::Key { key, down: true });
                    if k.shift {
                        out.push(Msg::Key { key: Key::Shift, down: false });
                    }
                    if !self.keys.iter().any(|(name, _)| name == k.key) {
                        self.keys.push((k.key.to_owned(), key));
                    }
                } else {
                    self.release(k.key, &mut out);
                }
            }
        }
        out
    }

    fn release(&mut self, name: &str, out: &mut Vec<Msg>) {
        // A character's name changes case with Shift.
        if let Some(at) = self.keys.iter().position(|(n, _)| n.eq_ignore_ascii_case(name)) {
            let (_, key) = self.keys.remove(at);
            out.push(Msg::Key { key, down: false });
        }
    }

    /// The pointer is over the remote pixel `at`.
    pub fn moved(&mut self, at: (i32, i32)) -> Option<Msg> {
        (self.pointer != Some(at)).then(|| {
            self.pointer = Some(at);
            Msg::MouseMove { x: at.0, y: at.1 }
        })
    }

    /// A button went down or up, over the remote pixel `at` if the screen is
    /// there. A press off the screen is not sent; a release always is.
    pub fn button(&mut self, at: Option<(i32, i32)>, button: MouseButton, down: bool, swapped: bool) -> Vec<Msg> {
        let button = match button {
            MouseButton::Left if swapped => MouseButton::Right,
            MouseButton::Right if swapped => MouseButton::Left,
            other => other,
        };
        let mut out = Vec::new();
        if down && at.is_none() {
            return out;
        }
        if !down && !self.buttons.contains(&index(button)) {
            return out;
        }
        if let Some(at) = at {
            out.extend(self.moved(at));
        }
        if down {
            self.buttons.insert(index(button));
        } else {
            self.buttons.remove(&index(button));
        }
        out.push(Msg::MouseButton { button, down });
        out
    }

    /// Releases buttons the view never saw let go (released outside it).
    pub fn release_buttons(&mut self) -> Vec<Msg> {
        std::mem::take(&mut self.buttons).into_iter().map(|i| Msg::MouseButton { button: BUTTONS[i as usize], down: false }).collect()
    }

    pub fn holds_button(&self) -> bool {
        !self.buttons.is_empty()
    }

    /// The wheel turned by `lines` across and down.
    pub fn wheel(&mut self, lines: (f32, f32), reversed: bool) -> Option<Msg> {
        let sign = if reversed { -1.0 } else { 1.0 };
        self.wheel.0 += lines.0 * sign;
        self.wheel.1 += lines.1 * sign;
        let (dx, dy) = (self.wheel.0.trunc(), self.wheel.1.trunc());
        self.wheel.0 -= dx;
        self.wheel.1 -= dy;
        (dx != 0.0 || dy != 0.0).then_some(Msg::Scroll { dx: dx as i32, dy: dy as i32 })
    }

    /// Lets go of everything held: the view lost the keyboard.
    pub fn release_all(&mut self) -> Vec<Msg> {
        let mut out: Vec<Msg> = self.keys.drain(..).map(|(_, key)| Msg::Key { key, down: false }).collect();
        out.extend(self.release_buttons());
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn k(key: &str) -> KeyIn<'_> {
        KeyIn { key, ..Default::default() }
    }

    fn key(key: Key, down: bool) -> Msg {
        Msg::Key { key, down }
    }

    #[test]
    fn dom_names_become_protocol_keys() {
        assert_eq!(remote_key("ArrowLeft"), Some(Key::Left));
        assert_eq!(remote_key("F12"), Some(Key::F(12)));
        assert_eq!(remote_key("A"), Some(Key::Char('a')));
        assert_eq!(remote_key("F"), Some(Key::Char('f')));
        assert_eq!(remote_key(" "), Some(Key::Space));
        assert_eq!(remote_key("Unidentified"), None);
        assert_eq!(remote_key("Dead"), None);
    }

    #[test]
    fn map_mode_sends_keys_as_they_are() {
        let mut held = Held::default();
        let shift = KeyIn { key: "Shift", shift: true, ..Default::default() };
        assert_eq!(held.key(shift, true, KeyboardMode::Map, false), vec![key(Key::Shift, true)]);
        // Its repeats say nothing.
        assert_eq!(held.key(shift, true, KeyboardMode::Map, false), vec![]);
        let a = KeyIn { key: "A", shift: true, ..Default::default() };
        assert_eq!(held.key(a, true, KeyboardMode::Map, false), vec![key(Key::Char('a'), true)]);
        // Released after Shift: the name is lower case by then.
        assert_eq!(
            held.key(k("a"), false, KeyboardMode::Map, false),
            vec![key(Key::Shift, false), key(Key::Char('a'), false)]
        );
    }

    #[test]
    fn translate_mode_sends_a_shortcut_with_its_modifiers() {
        let mut held = Held::default();
        let ctrl = KeyIn { key: "Control", ctrl: true, ..Default::default() };
        assert_eq!(held.key(ctrl, true, KeyboardMode::Translate, false), vec![key(Key::Control, true)]);
        let c = KeyIn { key: "c", ctrl: true, ..Default::default() };
        assert_eq!(held.key(c, true, KeyboardMode::Translate, false), vec![key(Key::Char('c'), true)]);
        assert_eq!(held.key(c, false, KeyboardMode::Translate, false), vec![key(Key::Char('c'), false)]);
        assert_eq!(held.key(k("Control"), false, KeyboardMode::Translate, false), vec![key(Key::Control, false)]);
        // Shift wraps its key.
        let tab = KeyIn { key: "Tab", shift: true, ..Default::default() };
        assert_eq!(
            held.key(tab, true, KeyboardMode::Translate, false),
            vec![key(Key::Shift, true), key(Key::Tab, true), key(Key::Shift, false)]
        );
        // Command on a Mac is Control on a PC.
        let mut held = Held::default();
        let cmd = KeyIn { key: "Meta", cmd: true, ..Default::default() };
        assert_eq!(held.key(cmd, true, KeyboardMode::Translate, true), vec![key(Key::Control, true)]);
    }

    #[test]
    fn nothing_stays_down_over_there() {
        let mut held = Held::default();
        held.key(KeyIn { key: "Alt", alt: true, ..Default::default() }, true, KeyboardMode::Map, false);
        assert_eq!(held.button(Some((1, 2)), MouseButton::Left, true, true).len(), 2);
        assert_eq!(held.release_all(), vec![key(Key::Alt, false), Msg::MouseButton { button: MouseButton::Right, down: false }]);
        assert_eq!(held.button(None, MouseButton::Left, false, false), vec![]);
        assert_eq!(held.button(None, MouseButton::Left, true, false), vec![]);
    }

    #[test]
    fn small_wheel_movements_add_up() {
        let mut held = Held::default();
        assert_eq!(held.wheel((0.0, 0.4), false), None);
        assert_eq!(held.wheel((0.0, 0.7), false), Some(Msg::Scroll { dx: 0, dy: 1 }));
        assert_eq!(held.wheel((0.0, 3.0), true), Some(Msg::Scroll { dx: 0, dy: -2 }));
    }
}

//! A terminal session: the other computer's shell, drawn from a vt100 screen
//! in a monospace grid. `Terminal` is plain state that says what to send; the
//! view is at the end.

use nsh_core::element::WheelEvent;
use nsh_core::keyboard::{KeyCapture, KeyEvent};
use nsh_core::keymap::Keystroke;
use nsh_core::platform::Os;
use nsh_core::prelude::*;
use nsh_core::WheelDelta;
use orbitdesk_proto::msg::Msg;

use super::Session;
use crate::ui::{self, Entry, radius, theme as tokens};

/// Text size and line height, in points.
const SIZE: f32 = 13.0;
const LINE: f32 = 18.0;
/// Around the grid.
const PAD: f32 = 10.0;
/// Lines kept above the screen.
const SCROLLBACK: usize = 2000;
/// Characters measured to learn one's width.
const MEASURED: usize = 20;

/// Characters drawn alike, in a box as wide as the columns they take.
#[derive(Clone, PartialEq, Debug)]
pub struct Run {
    pub text: String,
    pub cells: u16,
    pub fg: vt100::Color,
    pub bg: vt100::Color,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    /// Its two colors are swapped: asked by the program, or under the cursor.
    pub inverse: bool,
}

/// What programs ask the terminal itself, and what it answers. Windows'
/// console asks where the cursor is before it prints anything, and waits.
#[derive(Default)]
struct Answers(Vec<u8>);

impl vt100::Callbacks for Answers {
    fn unhandled_csi(&mut self, screen: &mut vt100::Screen, i1: Option<u8>, _: Option<u8>, params: &[&[u16]], c: char) {
        if i1.is_some() || c != 'n' {
            return;
        }
        match params.first().and_then(|p| p.first()) {
            Some(5) => self.0.extend_from_slice(b"\x1b[0n"),
            Some(6) => {
                let (row, col) = screen.cursor_position();
                self.0.extend_from_slice(format!("\x1b[{};{}R", row + 1, col + 1).as_bytes());
            }
            _ => {}
        }
    }
}

pub struct Terminal {
    parser: vt100::Parser<Answers>,
    /// The session is up, so sizes and keys may be sent.
    live: bool,
    /// Columns and rows last sent to the other computer.
    sent: Option<(u16, u16)>,
    /// The painted area and one character's width, in points.
    area: (f32, f32),
    cell: f32,
    /// Lines scrolled back from the bottom.
    scroll: usize,
    /// Why the shell ended.
    pub ended: Option<String>,
}

impl Default for Terminal {
    fn default() -> Self {
        Terminal {
            parser: vt100::Parser::new_with_callbacks(24, 80, SCROLLBACK, Answers::default()),
            live: false,
            sent: None,
            area: (0.0, 0.0),
            cell: 0.0,
            scroll: 0,
            ended: None,
        }
    }
}

impl Terminal {
    /// Takes in what the shell printed; what to answer, if it asked something.
    pub fn feed(&mut self, data: &[u8]) -> Option<Msg> {
        self.parser.process(data);
        // New output brings the view back to the bottom.
        self.scroll_to_bottom();
        let answers = std::mem::take(&mut self.parser.callbacks_mut().0);
        self.send(answers)
    }

    /// Connected: the shell there is told the size of this window.
    pub fn connected(&mut self) -> Option<Msg> {
        self.live = true;
        self.sent = None;
        self.ended = None;
        self.fit()
    }

    pub fn disconnected(&mut self) {
        self.live = false;
    }

    /// Another shell is coming: the old screen goes, the measures stay.
    pub fn reset(&mut self) {
        *self = Terminal { area: self.area, cell: self.cell, ..Terminal::default() };
    }

    pub fn resized(&mut self, width: f32, height: f32) -> Option<Msg> {
        self.area = (width, height);
        self.fit()
    }

    pub fn measured(&mut self, cell: f32) -> Option<Msg> {
        self.cell = cell;
        self.fit()
    }

    /// Matches the grid to the area; what to tell the other side if it changed.
    fn fit(&mut self) -> Option<Msg> {
        let (w, h) = (self.area.0 - 2.0 * PAD, self.area.1 - 2.0 * PAD);
        if !self.live || self.ended.is_some() || self.cell <= 0.0 || w <= 0.0 || h <= 0.0 {
            return None;
        }
        let cols = ((w / self.cell).floor() as u16).clamp(2, 1000);
        let rows = ((h / LINE).floor() as u16).clamp(2, 500);
        if self.sent == Some((cols, rows)) {
            return None;
        }
        self.sent = Some((cols, rows));
        self.parser.screen_mut().set_size(rows, cols);
        Some(Msg::TermSize { cols, rows })
    }

    /// One character's width, in points; zero until measured.
    pub fn cell(&self) -> f32 {
        self.cell
    }

    pub fn scroll_by(&mut self, lines: i32) {
        let wanted = (self.scroll as i32 + lines).max(0) as usize;
        self.parser.screen_mut().set_scrollback(wanted);
        // vt100 stops at the oldest line it keeps.
        self.scroll = self.parser.screen().scrollback();
    }

    fn scroll_to_bottom(&mut self) {
        if self.scroll != 0 {
            self.scroll = 0;
            self.parser.screen_mut().set_scrollback(0);
        }
    }

    fn send(&mut self, bytes: Vec<u8>) -> Option<Msg> {
        if !self.live || self.ended.is_some() || bytes.is_empty() {
            return None;
        }
        self.scroll_to_bottom();
        Some(Msg::TermData(bytes))
    }

    /// A key that doesn't come as text: `name` as the DOM spells it.
    pub fn key(&mut self, name: &str, ctrl: bool, alt: bool, shift: bool) -> Option<Msg> {
        let bytes = key_bytes(name, ctrl, alt, shift, self.parser.screen().application_cursor())?;
        self.send(bytes)
    }

    /// Typed or composed text.
    pub fn text(&mut self, text: &str) -> Option<Msg> {
        if text.chars().any(char::is_control) {
            return None;
        }
        self.send(text.as_bytes().to_vec())
    }

    /// What a clipboard holds, put to the shell as typed: a line ends with
    /// Enter, no other control character gets through, and a program that asks
    /// for it is told where the paste starts and stops.
    pub fn paste(&mut self, words: &str) -> Option<Msg> {
        // More than is ever shared as a clipboard is left alone.
        if words.len() > crate::clipboard::MAX_TEXT {
            return None;
        }
        let typed: String = words
            .replace("\r\n", "\n")
            .chars()
            .map(|c| if c == '\n' { '\r' } else { c })
            .filter(|&c| c == '\r' || c == '\t' || !c.is_control())
            .collect();
        if typed.is_empty() {
            return None;
        }
        let mut bytes = typed.into_bytes();
        if self.parser.screen().bracketed_paste() {
            bytes = [b"\x1b[200~".as_slice(), &bytes, b"\x1b[201~"].concat();
        }
        self.send(bytes)
    }

    /// The screen's lines, the cursor drawn in.
    pub fn lines(&self) -> Vec<Vec<Run>> {
        let screen = self.parser.screen();
        let (rows, cols) = screen.size();
        let cursor = (self.live && !screen.hide_cursor() && self.scroll == 0 && self.ended.is_none())
            .then(|| screen.cursor_position());
        let mut lines: Vec<Vec<Run>> = (0..rows)
            .map(|row| {
                let mut line: Vec<Run> = Vec::new();
                for col in 0..cols {
                    let Some(cell) = screen.cell(row, col) else { break };
                    if cell.is_wide_continuation() {
                        continue;
                    }
                    let contents = cell.contents();
                    let run = Run {
                        text: if contents.is_empty() { " ".into() } else { contents.to_string() },
                        cells: if cell.is_wide() { 2 } else { 1 },
                        fg: cell.fgcolor(),
                        bg: cell.bgcolor(),
                        bold: cell.bold(),
                        italic: cell.italic(),
                        underline: cell.underline(),
                        inverse: cell.inverse() != (cursor == Some((row, col))),
                    };
                    // A wide character gets a box of its own, so what follows
                    // stays in its column whatever font drew it.
                    match line.last_mut() {
                        Some(last) if run.cells == 1 && last.cells as usize == last.text.chars().count() && same_look(last, &run) => {
                            last.text.push_str(&run.text);
                            last.cells += 1;
                        }
                        _ => line.push(run),
                    }
                }
                line
            })
            .collect();
        // Once the shell ends, a notice takes the bottom of the box: the last
        // lines written are the ones kept in sight.
        if self.ended.is_some() {
            let empty = |line: &Vec<Run>| {
                line.iter().all(|r| r.text.trim().is_empty() && r.bg == vt100::Color::Default && !r.inverse)
            };
            while lines.last().is_some_and(empty) {
                lines.pop();
            }
            let fitting = (((self.area.1 - 2.0 * PAD) / LINE).floor() as usize).max(1);
            lines.drain(..lines.len().saturating_sub(fitting));
        }
        lines
    }
}

fn same_look(a: &Run, b: &Run) -> bool {
    (a.fg, a.bg, a.bold, a.italic, a.underline, a.inverse) == (b.fg, b.bg, b.bold, b.italic, b.underline, b.inverse)
}

/// What a key press sends, for keys and chords that don't type text.
fn key_bytes(name: &str, ctrl: bool, alt: bool, shift: bool, app_cursor: bool) -> Option<Vec<u8>> {
    let character = name.chars().count() == 1;
    // A character on its own arrives as text.
    if character && !ctrl && !alt {
        return None;
    }
    let lower = name.to_ascii_lowercase();
    let named = match name {
        " " => "space",
        "ArrowUp" => "up",
        "ArrowDown" => "down",
        "ArrowLeft" => "left",
        "ArrowRight" => "right",
        _ => &lower,
    };
    if let Some(bytes) = crate::term::key_bytes(named, ctrl, alt, shift, app_cursor) {
        return Some(bytes);
    }
    // Alt and a character: Escape, then the character.
    (alt && !ctrl && character).then(|| {
        let mut bytes = vec![0x1b];
        bytes.extend_from_slice(name.as_bytes());
        bytes
    })
}

/// Whether a key asks for the clipboard, by the chords terminals paste with.
/// Ctrl+V is the shell's own, except on Windows, where terminals paste with it.
fn pastes(os: Os, key: &str, ctrl: bool, shift: bool, alt: bool, cmd: bool) -> bool {
    if alt {
        return false;
    }
    if key.eq_ignore_ascii_case("v") {
        return match os {
            Os::MacOs => cmd && !ctrl,
            Os::Windows => ctrl && !cmd,
            _ => ctrl && shift && !cmd,
        };
    }
    key == "Insert" && shift && !ctrl && !cmd
}

// --- the view ----------------------------------------------------------------

/// The keys and chords the terminal keeps from the window: the rest type text.
fn terminal_keys() -> KeyCapture {
    let named = ["tab", "enter", "escape", "backspace", "delete", "insert", "home", "end", "pageup", "pagedown", "up", "down", "left", "right"];
    let functions: Vec<String> = (1..=12).map(|n| format!("f{n}")).collect();
    let characters: Vec<String> = ('a'..='z').chain(['[', '\\', ']', '-', '2', '6']).map(String::from).collect();
    let os = nsh_core::element::os();
    let parse = move |chord: String| Keystroke::parse(&chord, os).ok();
    let keys = named
        .iter()
        .copied()
        .chain(functions.iter().map(String::as_str))
        .flat_map(|key| ["", "shift+", "ctrl+", "ctrl+shift+", "alt+"].iter().filter_map(move |m| parse(format!("{m}{key}"))))
        .chain(characters.iter().flat_map(|c| ["ctrl+", "alt+"].iter().filter_map(move |m| parse(format!("{m}{c}")))))
        .chain(parse("ctrl+space".into()))
        .chain(parse("ctrl+shift+v".into()))
        .chain((os == Os::MacOs).then(|| parse("cmd+v".into())).flatten())
        .collect::<Vec<_>>();
    KeyCapture::keys(keys)
}

pub fn terminal_view(session: Session) -> View {
    let store = crate::screens::store::store();
    let state = session.state;
    let version = session.term_version;
    let lines = computed(move || {
        version.get();
        session.lines()
    });
    let count = computed(move || lines.with(Vec::len));
    let cell = computed(move || {
        version.get();
        session.cell_width()
    });
    let ended = computed(move || {
        version.get();
        session.ended()
    });
    let focus = element_ref();
    // The keyboard is the terminal's while nothing is asked over it.
    let wanted = computed(move || state.with(|s| s.connected && s.dialog.is_none() && !s.chat_open));
    effect(move || {
        if wanted.get() {
            focus.focus();
        }
    });
    session.on_keys_back(move || {
        if state.with_untracked(|s| s.connected && s.dialog.is_none() && !(s.chat_open && session.chatting.get())) {
            focus.focus();
        }
    });
    let grid = view().test_id("terminal-lines").child(each(
        move || (0..count.get()).collect::<Vec<_>>(),
        |row: &usize| *row,
        move |row: ReadSignal<usize>, _| {
            let row = row.get_untracked();
            let line = computed(move || lines.with(|l| l.get(row).cloned().unwrap_or_default()));
            view().h(px(LINE)).child(dynamic(move || line_view(&line.get(), cell.get())))
        },
    ));
    // The menu gives the keyboard back to the lines, which take none.
    let paste = move || {
        session.paste_terminal(store);
        session.keys_back();
    };
    let grid = ui::context(grid, move || vec![Entry::plain(t!("session.paste"), paste)]);
    let os = nsh_core::element::os();
    // Unseen: its box says how wide one character is.
    let measure = view()
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .opacity(0.0)
        .on_layout(move |b: &Bounds<Points>| {
            let cell = b.size.width.0 / MEASURED as f32;
            session.terminal(|t| t.measured(cell));
        })
        .child(text("M".repeat(MEASURED)).font_family("monospace").text_size(px(SIZE)).whitespace_nowrap());
    let screen = view()
        .flex_1()
        .min_h(px(0.0))
        .p(px(PAD))
        .overflow_hidden()
        .focusable(true)
        .element_ref(&focus)
        .test_id("terminal")
        .label(move || t!("peer.terminal"))
        .capture_keys(terminal_keys())
        .on_layout(move |b: &Bounds<Points>| {
            session.terminal(|t| t.resized(b.size.width.0, b.size.height.0));
            if wanted.get_untracked() {
                focus.focus();
            }
        })
        .on_press_down(move |_: &()| focus.focus())
        .on_focus(move || { session.chatting.replace(false); })
        .on_key_down(move |e: &KeyEvent| {
            if e.is_composing || e.modifiers.alt_graph {
                return;
            }
            let (ctrl, alt, shift, cmd) = (e.modifiers.ctrl, e.modifiers.alt, e.modifiers.shift, e.modifiers.cmd);
            if pastes(os, &e.key, ctrl, shift, alt, cmd) {
                session.paste_terminal(store);
                return;
            }
            // The Command or Windows key stays with this computer.
            if !cmd {
                session.terminal(|t| t.key(&e.key, ctrl, alt, shift));
            }
        })
        .on_text_input(move |text: &str| session.terminal(|t| t.text(text)))
        .on_wheel(move |e: &WheelEvent| {
            let lines = match e.delta {
                WheelDelta::Lines(l) => l.y * 3.0,
                WheelDelta::Points(p) => p.y.0 / LINE,
            };
            // Turning the wheel away from you shows older lines.
            let lines = -lines.round() as i32;
            if lines != 0 {
                session.terminal(|t| {
                    t.scroll_by(lines);
                    None
                });
            }
        })
        .child(measure)
        .child(grid);
    view()
        .flex_1()
        .min_h(px(0.0))
        .mx(px(12.0))
        .mb(px(12.0))
        .rounded(px(radius::PANEL))
        .overflow_hidden()
        .bg(tokens::terminal_background)
        .shadow(ui::drop_shadow())
        .child(screen)
        .child(when(
            move || ended.with(Option::is_some),
            move || {
                text(move || ended.get().unwrap_or_default())
                    .px(px(14.0))
                    .py(px(10.0))
                    .text_size(px(13.0))
                    .bg(move || nsh_base::theme().card)
                    .text_color(move || nsh_base::theme().card_foreground)
                    .test_id("terminal-ended")
            },
        ))
}

fn line_view(line: &[Run], cell: f32) -> View {
    let mut whole = view().flex_row().h(px(LINE));
    for run in line {
        let fg = tokens::terminal_color(run.fg);
        let bg = tokens::terminal_color(run.bg);
        let (fg, bg) = if run.inverse {
            (Some(bg.unwrap_or_else(tokens::terminal_background)), Some(fg.unwrap_or_else(tokens::terminal_foreground)))
        } else {
            (fg, bg)
        };
        let mut words = text(run.text.clone())
            .font_family("monospace")
            .text_size(px(SIZE))
            .line_height(px(LINE))
            .whitespace_nowrap()
            .text_color(fg.unwrap_or_else(tokens::terminal_foreground));
        if run.bold {
            words = words.font_weight(FontWeight::BOLD);
        }
        if run.italic {
            words = words.italic();
        }
        if run.underline {
            words = words.underline();
        }
        let mut boxed = view().flex_none().w(px(run.cells as f32 * cell)).h(px(LINE));
        if let Some(bg) = bg {
            boxed = boxed.bg(bg);
        }
        whole = whole.child(boxed.child(words));
    }
    whole
}

#[cfg(test)]
mod tests {
    use super::*;

    fn connected() -> Terminal {
        let mut term = Terminal::default();
        assert_eq!(term.connected(), None);
        term
    }

    #[test]
    fn the_shell_is_told_the_size_once_it_changes() {
        let mut term = connected();
        assert_eq!(term.resized(2.0 * PAD + 400.0, 2.0 * PAD + 10.0 * LINE), None);
        assert_eq!(term.measured(8.0), Some(Msg::TermSize { cols: 50, rows: 10 }));
        assert_eq!(term.resized(2.0 * PAD + 401.0, 2.0 * PAD + 10.0 * LINE), None);
        assert_eq!(term.lines().len(), 10);
        // A new connection is told again.
        assert_eq!(term.connected(), Some(Msg::TermSize { cols: 50, rows: 10 }));
    }

    #[test]
    fn characters_come_as_text_and_chords_as_keys() {
        let mut term = connected();
        assert_eq!(term.key("a", false, false, false), None);
        assert_eq!(term.key(" ", false, false, false), None);
        assert_eq!(term.key("c", true, false, false), Some(Msg::TermData(vec![3])));
        assert_eq!(term.key("x", false, true, false), Some(Msg::TermData(vec![0x1b, b'x'])));
        assert_eq!(term.key("ArrowUp", false, false, false), Some(Msg::TermData(b"\x1b[A".to_vec())));
        assert_eq!(term.key("F5", false, false, false), Some(Msg::TermData(b"\x1b[15~".to_vec())));
        assert_eq!(term.key("Shift", false, false, true), None);
        assert_eq!(term.text("ệ"), Some(Msg::TermData("ệ".as_bytes().to_vec())));
        assert_eq!(term.text("\u{3}"), None);
        term.ended = Some("gone".into());
        assert_eq!(term.text("x"), None);
    }

    #[test]
    fn an_ended_shell_keeps_its_last_lines_in_sight() {
        let mut term = connected();
        term.resized(2.0 * PAD + 400.0, 2.0 * PAD + 10.0 * LINE);
        term.measured(8.0);
        assert_eq!(term.feed(b"1\r\n2\r\n3\r\n4"), None);
        term.ended = Some("done".into());
        // The notice leaves room for two lines.
        term.resized(2.0 * PAD + 400.0, 2.0 * PAD + 2.0 * LINE);
        let shown: Vec<String> = term.lines().iter().map(|l| l[0].text.trim_end().to_string()).collect();
        assert_eq!(shown, ["3", "4"]);
    }

    #[test]
    fn a_paste_is_typed_line_by_line_and_marked_when_asked() {
        let mut term = connected();
        let typed = |bytes: &[u8]| Some(Msg::TermData(bytes.to_vec()));
        // An escape in the clipboard can't end the paste or start a command.
        assert_eq!(term.paste("cd ..\r\ndir\n\u{1b}[201~x\t"), typed(b"cd ..\rdir\r[201~x\t"));
        assert_eq!(term.paste("\u{3}"), None);
        term.feed(b"\x1b[?2004h");
        assert_eq!(term.paste("ls"), typed(b"\x1b[200~ls\x1b[201~"));
    }

    #[test]
    fn each_system_pastes_with_its_own_chords() {
        assert!(pastes(Os::Windows, "v", true, false, false, false));
        assert!(pastes(Os::Linux, "V", true, true, false, false));
        // Ctrl+V alone is the shell's there.
        assert!(!pastes(Os::Linux, "v", true, false, false, false));
        assert!(pastes(Os::MacOs, "v", false, false, false, true));
        assert!(pastes(Os::Linux, "Insert", false, true, false, false));
        assert!(!pastes(Os::Windows, "v", true, false, true, false));
    }

    #[test]
    fn the_console_is_told_where_the_cursor_is() {
        let mut term = connected();
        assert_eq!(term.feed(b"ab"), None);
        assert_eq!(term.feed(b"\x1b[6n"), Some(Msg::TermData(b"\x1b[1;3R".to_vec())));
        assert_eq!(term.feed(b"\x1b[5n"), Some(Msg::TermData(b"\x1b[0n".to_vec())));
    }

    #[test]
    fn colors_and_the_cursor_make_runs() {
        let mut term = connected();
        assert_eq!(term.feed(b"ab\x1b[31mcd\x1b[0m"), None);
        let lines = term.lines();
        let line = &lines[0];
        assert_eq!(line[0].text, "ab");
        assert_eq!(line[1].text, "cd");
        assert_eq!(line[1].fg, vt100::Color::Idx(1));
        // The cursor stands on the next cell, inverted.
        assert_eq!((line[2].text.as_str(), line[2].cells), (" ", 1));
        assert!(line[2].inverse);
        // A wide character takes two columns, in a box of its own.
        term.feed("\r\n\u{4f60}x".as_bytes());
        let lines = term.lines();
        assert_eq!((lines[1][0].text.as_str(), lines[1][0].cells), ("\u{4f60}", 2));
        assert_eq!(lines[1][1].text.chars().next(), Some('x'));
    }
}

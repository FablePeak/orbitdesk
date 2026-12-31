//! Terminal sessions: a shell on this computer behind a pseudo-terminal
//! (host side), and the screen it draws (controller side).

use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{bail, Context as _, Result};
use portable_pty::{native_pty_system, ChildKiller, CommandBuilder, MasterPty, PtySize};
use tokio::sync::mpsc;

/// What the shell did.
pub enum Ev {
    /// It printed these bytes.
    Data(Vec<u8>),
    /// It ended, with its exit code if it has one.
    Exit(Option<i32>),
}

/// A Windows pseudo-console as portable-pty opens it first asks where the
/// cursor is, and starts nothing until told.
const WHERE_IS_CURSOR: &[u8] = b"\x1b[6n";
/// The answer for a new screen: the top left.
const CURSOR_HOME: &[u8] = b"\x1b[1;1R";

/// This many terminals still closing and no more are opened: each holds a
/// thread, and ones that never finish would pile up without end.
const CLOSING_MOST: usize = 16;

/// Closing a pseudo-console waits for Windows' console host, which may never
/// finish: each is closed on a thread of its own, never on the caller's.
struct Closing(AtomicUsize);

static CLOSING: Closing = Closing(AtomicUsize::new(0));

impl Closing {
    fn close(&'static self, ends: impl Send + 'static) {
        self.0.fetch_add(1, Ordering::SeqCst);
        std::thread::spawn(move || {
            drop(ends);
            self.0.fetch_sub(1, Ordering::SeqCst);
        });
    }

    fn full(&self) -> bool {
        self.0.load(Ordering::SeqCst) >= CLOSING_MOST
    }
}

/// Past this much typed and not yet taken by the shell, more is refused.
const KEYS_WAITING_MOST: usize = 1 << 20;

/// Keys on their way to a shell, written on a thread of their own: a shell that
/// isn't reading holds up whoever writes to it.
struct Keys {
    /// There until the drop takes it.
    queue: Option<std::sync::mpsc::Sender<Vec<u8>>>,
    waiting: Arc<AtomicUsize>,
    /// Hears once the writer is closed.
    closed: std::sync::mpsc::Receiver<()>,
}

impl Keys {
    fn new(mut writer: Box<dyn Write + Send>) -> Keys {
        let (queue, typed) = std::sync::mpsc::channel::<Vec<u8>>();
        let (done, closed) = std::sync::mpsc::channel();
        let waiting = Arc::new(AtomicUsize::new(0));
        let taken = waiting.clone();
        std::thread::spawn(move || {
            for bytes in typed {
                if writer.write_all(&bytes).and_then(|()| writer.flush()).is_err() {
                    break;
                }
                taken.fetch_sub(bytes.len(), Ordering::SeqCst);
            }
            drop(writer);
            let _ = done.send(());
        });
        Keys { queue: Some(queue), waiting, closed }
    }

    fn send(&self, bytes: &[u8]) -> Result<()> {
        let Some(queue) = &self.queue else { return Ok(()) };
        if self.waiting.load(Ordering::SeqCst) >= KEYS_WAITING_MOST {
            bail!("the shell isn't reading what is typed");
        }
        self.waiting.fetch_add(bytes.len(), Ordering::SeqCst);
        if queue.send(bytes.to_vec()).is_err() {
            bail!("can't write to the terminal");
        }
        Ok(())
    }
}

/// Waits for the writer to close, but not for a write that may never return.
impl Drop for Keys {
    fn drop(&mut self) {
        self.queue = None;
        let _ = self.closed.recv_timeout(Duration::from_secs(2));
    }
}

/// This side's ends of a pseudo-terminal, closed in this order: the keys first.
struct Ends {
    keys: Keys,
    master: Box<dyn MasterPty + Send>,
}

/// A shell running in a pseudo-terminal. Dropping it ends the shell.
pub struct Shell {
    /// There until the drop takes them.
    ends: Option<Ends>,
    killer: Box<dyn ChildKiller + Send + Sync>,
}

fn size(cols: u16, rows: u16) -> PtySize {
    PtySize { rows: rows.clamp(2, 500), cols: cols.clamp(2, 1000), pixel_width: 0, pixel_height: 0 }
}

impl Shell {
    /// Start the person's usual shell ($SHELL, or cmd on Windows) in their
    /// home folder, `cols` wide and `rows` high.
    pub fn spawn(cols: u16, rows: u16, tx: mpsc::Sender<Ev>) -> Result<Shell> {
        if CLOSING.full() {
            bail!("too many terminals here are still closing");
        }
        let pty = native_pty_system().openpty(size(cols, rows)).context("can't open a terminal")?;
        let mut reader = pty.master.try_clone_reader().context("can't read the terminal")?;
        let mut writer = pty.master.take_writer().context("can't write to the terminal")?;
        // Whoever is at the other end may never say where the cursor is, so it
        // is said here, ahead of anything they type.
        if cfg!(windows) {
            writer.write_all(CURSOR_HOME).and_then(|()| writer.flush()).context("can't write to the terminal")?;
        }
        let mut cmd = CommandBuilder::new_default_prog();
        cmd.env("TERM", "xterm-256color");
        if let Some(home) = dirs::home_dir() {
            cmd.cwd(home);
        }
        let mut child = pty.slave.spawn_command(cmd).context("can't start the shell")?;
        drop(pty.slave);
        let killer = child.clone_killer();
        let done = Arc::new(AtomicBool::new(false));
        {
            let (tx, done) = (tx.clone(), done.clone());
            std::thread::spawn(move || {
                let mut buf = vec![0u8; 16 * 1024];
                // Windows' question is kept from the other end: an answer from
                // there would reach the shell as a key press.
                let mut asked = !cfg!(windows);
                let mut unheard = false;
                loop {
                    match reader.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            let mut data = buf[..n].to_vec();
                            if !asked {
                                if let Some(at) = data.windows(WHERE_IS_CURSOR.len()).position(|w| w == WHERE_IS_CURSOR) {
                                    data.drain(at..at + WHERE_IS_CURSOR.len());
                                    asked = true;
                                }
                            }
                            if !unheard && !data.is_empty() && tx.blocking_send(Ev::Data(data)).is_err() {
                                // Closing a Windows pseudo-console waits until
                                // the rest of what it has to say is read.
                                if !cfg!(windows) {
                                    break;
                                }
                                unheard = true;
                            }
                        }
                    }
                }
                done.store(true, Ordering::Release);
            });
        }
        std::thread::spawn(move || {
            let code = child.wait().ok().map(|s| s.exit_code() as i32);
            // Let the last of its output through first.
            for _ in 0..50 {
                if done.load(Ordering::Acquire) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            let _ = tx.blocking_send(Ev::Exit(code));
        });
        Ok(Shell { ends: Some(Ends { keys: Keys::new(writer), master: pty.master }), killer })
    }

    /// Keys typed over there; never waits for the shell to take them.
    pub fn write(&mut self, bytes: &[u8]) -> Result<()> {
        match &self.ends {
            Some(ends) => ends.keys.send(bytes),
            None => Ok(()),
        }
    }

    pub fn resize(&self, cols: u16, rows: u16) {
        if let Some(ends) = &self.ends {
            let _ = ends.master.resize(size(cols, rows));
        }
    }
}

impl Drop for Shell {
    fn drop(&mut self) {
        let _ = self.killer.kill();
        // Dropped on a worker of the engine as often as not, which has others
        // to serve.
        if let Some(ends) = self.ends.take() {
            CLOSING.close(ends);
        }
    }
}

/// The bytes a key sends to a terminal, for the key named `key` with
/// these modifiers, or None for keys the terminal doesn't take.
/// `app_cursor` is the terminal's "application cursor keys" mode.
pub fn key_bytes(key: &str, ctrl: bool, alt: bool, shift: bool, app_cursor: bool) -> Option<Vec<u8>> {
    let arrow = |c: u8| if app_cursor { vec![0x1b, b'O', c] } else { vec![0x1b, b'[', c] };
    let tilde = |n: &str| format!("\x1b[{n}~").into_bytes();
    let mut out = match key {
        "enter" => vec![b'\r'],
        "tab" if shift => b"\x1b[Z".to_vec(),
        "tab" => vec![b'\t'],
        "backspace" => vec![0x7f],
        "escape" => vec![0x1b],
        "up" => arrow(b'A'),
        "down" => arrow(b'B'),
        "right" => arrow(b'C'),
        "left" => arrow(b'D'),
        "home" => arrow(b'H'),
        "end" => arrow(b'F'),
        "insert" => tilde("2"),
        "delete" => tilde("3"),
        "pageup" => tilde("5"),
        "pagedown" => tilde("6"),
        "f1" => b"\x1bOP".to_vec(),
        "f2" => b"\x1bOQ".to_vec(),
        "f3" => b"\x1bOR".to_vec(),
        "f4" => b"\x1bOS".to_vec(),
        "f5" => tilde("15"),
        "f6" => tilde("17"),
        "f7" => tilde("18"),
        "f8" => tilde("19"),
        "f9" => tilde("20"),
        "f10" => tilde("21"),
        "f11" => tilde("23"),
        "f12" => tilde("24"),
        "space" if ctrl => vec![0],
        "space" => vec![b' '],
        k if ctrl && k.len() == 1 => {
            let c = k.as_bytes()[0].to_ascii_lowercase();
            match c {
                b'a'..=b'z' => vec![c - b'a' + 1],
                b'[' => vec![0x1b],
                b'\\' => vec![0x1c],
                b']' => vec![0x1d],
                b'^' | b'6' => vec![0x1e],
                b'_' | b'-' => vec![0x1f],
                b'@' | b'2' => vec![0],
                _ => return None,
            }
        }
        _ => return None,
    };
    if alt {
        out.insert(0, 0x1b);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    /// A shell's end that takes nothing until let go.
    struct Unread(std::sync::mpsc::Receiver<()>);

    impl Write for Unread {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            let _ = self.0.recv();
            Ok(bytes.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_shell_that_is_not_reading_holds_up_nobody() {
        let (let_go, stuck) = std::sync::mpsc::channel();
        let keys = Keys::new(Box::new(Unread(stuck)));
        let started = Instant::now();
        keys.send(&vec![b'x'; KEYS_WAITING_MOST]).unwrap();
        assert!(keys.send(b"more").is_err(), "no end to what waits");
        assert!(started.elapsed() < Duration::from_secs(1), "waited for the shell");
        drop(let_go);
    }

    #[test]
    fn keys_become_terminal_bytes() {
        assert_eq!(key_bytes("c", true, false, false, false), Some(vec![3]));
        assert_eq!(key_bytes("up", false, false, false, false), Some(b"\x1b[A".to_vec()));
        assert_eq!(key_bytes("up", false, false, false, true), Some(b"\x1bOA".to_vec()));
        assert_eq!(key_bytes("b", false, true, false, false), None);
        assert_eq!(key_bytes("enter", false, true, false, false), Some(vec![0x1b, b'\r']));
        assert_eq!(key_bytes("delete", false, false, false, false), Some(b"\x1b[3~".to_vec()));
    }

    /// Stands for a pseudo-console that doesn't finish closing until let go,
    /// or for ten seconds.
    struct Stuck(std::sync::mpsc::Receiver<()>);

    impl Write for Stuck {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl Drop for Stuck {
        fn drop(&mut self) {
            let _ = self.0.recv_timeout(Duration::from_secs(10));
        }
    }

    #[test]
    fn dropping_a_shell_does_not_wait_for_it_to_close() {
        let (tx, _rx) = mpsc::channel(64);
        let mut shell = Shell::spawn(80, 24, tx).unwrap();
        let (release, held) = std::sync::mpsc::channel();
        let keys = std::mem::replace(&mut shell.ends.as_mut().unwrap().keys, Keys::new(Box::new(Stuck(held))));
        let at = Instant::now();
        drop(shell);
        assert!(at.elapsed() < Duration::from_secs(5), "waited for it to close");
        drop(release);
        drop(keys);
    }

    #[test]
    fn terminals_that_never_close_stop_more_being_opened() {
        let closing: &'static Closing = Box::leak(Box::new(Closing(AtomicUsize::new(0))));
        let held: Vec<_> = (0..CLOSING_MOST)
            .map(|_| {
                assert!(!closing.full());
                let (release, held) = std::sync::mpsc::channel();
                closing.close(Stuck(held));
                release
            })
            .collect();
        assert!(closing.full());
        drop(held);
        let end = Instant::now() + Duration::from_secs(5);
        while closing.full() {
            assert!(Instant::now() < end, "never finished");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// A visitor who leaves while the shell is printing: closing waits for the
    /// rest to be read, and it still is.
    #[cfg(windows)]
    #[test]
    fn a_shell_left_while_printing_still_closes() {
        let (tx, rx) = mpsc::channel(1);
        let mut shell = Shell::spawn(80, 24, tx).unwrap();
        shell.write(b"for /l %i in (1,1,100000) do @echo %i\r").unwrap();
        std::thread::sleep(Duration::from_secs(1));
        drop(rx);
        drop(shell);
        let end = Instant::now() + Duration::from_secs(20);
        while CLOSING.0.load(Ordering::SeqCst) > 0 {
            assert!(Instant::now() < end, "never closed");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    #[cfg(unix)]
    #[test]
    fn runs_a_shell() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async {
            let (tx, mut rx) = mpsc::channel(64);
            std::env::set_var("SHELL", "/bin/sh");
            let mut sh = Shell::spawn(80, 24, tx).unwrap();
            sh.write(b"echo orbitdesk-$((6*7)); exit 3\r").unwrap();
            let mut seen = Vec::new();
            let code = loop {
                match tokio::time::timeout(Duration::from_secs(10), rx.recv()).await.unwrap() {
                    Some(Ev::Data(d)) => seen.extend(d),
                    Some(Ev::Exit(c)) => break c,
                    None => panic!("no exit"),
                }
            };
            assert!(String::from_utf8_lossy(&seen).contains("orbitdesk-42"));
            assert_eq!(code, Some(3));
        });
    }
}

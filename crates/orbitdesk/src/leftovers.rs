//! What a session changes on this computer that would stay changed if this
//! program were killed: the size of a display (Linux and Windows), and on X11
//! the keyboards and mice switched off and the keys and buttons held down. Each is written down before it is done
//! and crossed out once undone. What is still written down when its writer is
//! gone is undone by a small process of this program that waits for just that,
//! and failing that (it was stopped too) by the next one to share this
//! computer. Only what is still as the session left it is undone.
//!
//! The rest goes with the program by itself: privacy mode's window, the hooks
//! that drop input on Windows and macOS, and the sizes macOS changed.

use std::{
    fs::{File, OpenOptions},
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
};

use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use tracing::{info, warn};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "what", rename_all = "snake_case")]
enum Change {
    /// A display was `was` and a session made it `now`; `from` is what it was
    /// just before, and still is if this program ends as it makes the change.
    Size { display: String, was: (u32, u32), from: (u32, u32), now: (u32, u32) },
    /// Keyboards and pointers switched off, by number and name.
    Input { devices: Vec<(u16, String)> },
    /// Keys or buttons were pressed for the other side (X11), which the X
    /// server goes on holding for a program that is gone.
    Keys,
}

impl Change {
    /// About the same thing: one display, or the input.
    fn same(&self, other: &Change) -> bool {
        match (self, other) {
            (Change::Size { display: a, .. }, Change::Size { display: b, .. }) => a == b,
            (Change::Input { .. }, Change::Input { .. }) | (Change::Keys, Change::Keys) => true,
            _ => false,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Note {
    /// The process that did it.
    by: u32,
    /// Which start of the system it was (Linux): a restart undoes all of it.
    boot: Option<String>,
    /// The X server it was done on (Linux).
    server: Option<String>,
    change: Change,
}

/// The computer, as far as undoing goes.
pub trait Computer {
    /// The size of the display called `name`; `None` when there is none.
    fn size(&self, name: &str) -> Result<Option<(u32, u32)>>;
    fn set_size(&self, name: &str, size: (u32, u32)) -> Result<()>;
    /// Switches on those of `devices` that are still off.
    fn switch_on(&self, server: Option<&str>, devices: &[(u16, String)]) -> Result<()>;
    /// Lets go of the keys and buttons still held on that X server.
    fn let_go(&self, server: Option<&str>) -> Result<()>;
}

pub struct Here;

impl Computer for Here {
    fn size(&self, name: &str) -> Result<Option<(u32, u32)>> {
        crate::resolution::size_of(name)
    }

    fn set_size(&self, name: &str, size: (u32, u32)) -> Result<()> {
        crate::resolution::set_named(name, size.0, size.1)
    }

    fn switch_on(&self, server: Option<&str>, devices: &[(u16, String)]) -> Result<()> {
        crate::blockinput::switch_on(server, devices)
    }

    fn let_go(&self, server: Option<&str>) -> Result<()> {
        crate::blockinput::let_go(server)
    }
}

/// The notes in the settings folder, as one process writes them.
pub struct Notes {
    dir: PathBuf,
    me: u32,
    boot: Option<String>,
    /// The X server, where not the one `DISPLAY` names at the time.
    server: Option<String>,
    /// Held from the first note until this process ends, however it ends:
    /// who can lock it knows that the writer is gone.
    alive: Mutex<Option<File>>,
    /// Whether to start the process that undoes this one's changes.
    #[cfg_attr(any(test, not(any(target_os = "linux", windows))), allow(dead_code))]
    watched: bool,
}

/// This process's.
pub fn here() -> &'static Notes {
    static HERE: OnceLock<Notes> = OnceLock::new();
    HERE.get_or_init(|| Notes {
        dir: crate::config::dir(),
        me: std::process::id(),
        boot: boot(),
        server: None,
        alive: Mutex::new(None),
        watched: true,
    })
}

/// Undoes what earlier processes left behind. For the one that shares this
/// computer, before it takes a session.
pub fn undo_left() {
    crate::privacy::clear_left();
    if let Err(e) = here().undo(&Here, None) {
        warn!("undoing what an earlier session left: {e:#}");
    }
}

/// `orbitdesk undo-watch <pid>`: waits for that process to end, however it
/// does, and undoes what it left.
pub fn watch(pid: u32) -> Result<()> {
    // Stopping a service asks all of its processes to end: this one stays
    // until its work is done.
    #[cfg(target_os = "linux")]
    for signal in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP, libc::SIGQUIT] {
        // SAFETY: ignoring a signal installs no handler.
        unsafe { libc::signal(signal, libc::SIG_IGN) };
    }
    here().wait_for(pid)?;
    here().undo(&Here, Some(pid))
}

fn boot() -> Option<String> {
    #[cfg(target_os = "linux")]
    return std::fs::read_to_string("/proc/sys/kernel/random/boot_id").ok().map(|s| s.trim().to_string());
    #[cfg(not(target_os = "linux"))]
    None
}

fn open(path: &Path) -> std::io::Result<File> {
    OpenOptions::new().create(true).truncate(false).read(true).write(true).open(path)
}

impl Notes {
    /// Makes the display called `name` the size `to`, written down first.
    /// Returns the size it had.
    pub fn resize(&self, computer: &impl Computer, name: &str, to: (u32, u32)) -> Result<(u32, u32)> {
        // First what a program that is gone left: its size isn't the one to
        // go back to.
        self.undo(computer, None)?;
        let from = computer.size(name)?.ok_or_else(|| anyhow!("no display {name}"))?;
        if from == to {
            return Ok(from);
        }
        let change = Change::Size { display: name.to_string(), was: from, from, now: to };
        let before = self.write(change.clone())?;
        if let Err(e) = computer.set_size(name, to) {
            self.take_back(&change, before);
            return Err(e);
        }
        self.resized(name, to);
        Ok(from)
    }

    /// The display called `name` is `size` now, by this process's doing.
    pub fn resized(&self, name: &str, size: (u32, u32)) {
        self.edit(|notes| {
            notes.retain_mut(|n| match &mut n.change {
                Change::Size { display, was, from, now } if n.by == self.me && display == name => {
                    (*from, *now) = (size, size);
                    *was != size
                }
                _ => true,
            })
        });
    }

    /// Before these are switched off.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub fn switching_off(&self, devices: &[(u16, String)]) -> Result<()> {
        self.write(Change::Input { devices: devices.to_vec() }).map(|_| ())
    }

    /// They are all on again.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub fn switched_on(&self) {
        self.edit(|notes| notes.retain(|n| n.by != self.me || !matches!(n.change, Change::Input { .. })));
    }

    /// Before the first key or button is pressed for the other side. It stays
    /// noted: what is held then is let go of once this process is gone.
    #[cfg_attr(not(any(test, target_os = "linux")), allow(dead_code))]
    pub fn typing(&self) {
        if let Err(e) = self.write(Change::Keys) {
            warn!("noting that keys are pressed: {e:#}");
        }
    }

    /// Writes `change` down, before it is done. Returns what was written for
    /// the same thing until now, to keep if it isn't done after all.
    fn write(&self, change: Change) -> Result<Option<Note>> {
        self.stay()?;
        let server = self.server();
        let before = self.try_edit(|notes| {
            let mine = |n: &Note| n.change.same(&change) && n.server == server && n.boot == self.boot;
            let before = notes.iter().position(mine).map(|i| notes.remove(i));
            let change = match (before.as_ref().map(|n| &n.change), change.clone()) {
                // Changed again while as noted: what it was first stays.
                (Some(Change::Size { was: first, from: earlier, now: last, .. }), Change::Size { display, from, now, .. })
                    if from == *last || from == *earlier =>
                {
                    Change::Size { display, was: *first, from, now }
                }
                (_, change) => change,
            };
            notes.push(Note { by: self.me, boot: self.boot.clone(), server: server.clone(), change });
            before
        })?;
        #[cfg(all(any(target_os = "linux", windows), not(test)))]
        if self.watched {
            watcher();
        }
        Ok(before)
    }

    /// `change` wasn't done after all.
    fn take_back(&self, change: &Change, before: Option<Note>) {
        self.edit(|notes| {
            notes.retain(|n| n.by != self.me || !n.change.same(change));
            notes.extend(before);
        });
    }

    /// Undoes what writers that are gone have left (`only`: that one's), where
    /// it is still as they left it.
    pub fn undo(&self, computer: &impl Computer, only: Option<u32>) -> Result<()> {
        self.try_edit(|notes| {
            notes.retain(|note| {
                if only.is_some_and(|pid| pid != note.by) || !self.gone(note.by) {
                    return true;
                }
                // The system started since: nothing of it is left.
                if note.boot != self.boot {
                    return false;
                }
                match self.undo_one(computer, note) {
                    Ok(done) => !done,
                    Err(e) => {
                        warn!("can't undo {:?} yet: {e:#}", note.change);
                        true
                    }
                }
            });
            // The files of writers with nothing left.
            for entry in std::fs::read_dir(&self.dir).into_iter().flatten().flatten() {
                let name = entry.file_name();
                let pid = name.to_str().and_then(|n| n.strip_prefix("undo-")?.strip_suffix(".lock")?.parse::<u32>().ok());
                if pid.is_some_and(|pid| self.gone(pid) && !notes.iter().any(|n| n.by == pid)) {
                    let _ = std::fs::remove_file(entry.path());
                }
            }
        })
    }

    /// `false` when it is left for a process that can see to it.
    fn undo_one(&self, computer: &impl Computer, note: &Note) -> Result<bool> {
        match &note.change {
            Change::Size { display: name, was, from, now } => {
                // macOS puts sizes back itself when the program ends.
                if cfg!(target_os = "macos") {
                    return Ok(true);
                }
                // Another X server's displays aren't seen from here.
                if note.server.is_some() && note.server != self.server() {
                    return Ok(false);
                }
                // Gone, or another size by now: that is theirs.
                if computer.size(name)?.is_some_and(|is| is != *was && (is == *now || is == *from)) {
                    computer.set_size(name, *was)?;
                    info!("display {name} back to {}x{}, which a session ended without doing", was.0, was.1);
                }
            }
            Change::Input { devices } => {
                computer.switch_on(note.server.as_deref(), devices)?;
                info!("the mouse and keyboard a session had blocked are on");
            }
            Change::Keys => computer.let_go(note.server.as_deref())?,
        }
        Ok(true)
    }

    fn server(&self) -> Option<String> {
        self.server.clone().or_else(|| if cfg!(target_os = "linux") { std::env::var("DISPLAY").ok() } else { None })
    }

    fn alive_path(&self, pid: u32) -> PathBuf {
        self.dir.join(format!("undo-{pid}.lock"))
    }

    fn stay(&self) -> Result<()> {
        // In turn, so that nobody takes the file for a dead writer's between
        // its being made and locked.
        let _turn = self.turn()?;
        let mut alive = self.alive.lock().unwrap();
        if alive.is_none() {
            let file = open(&self.alive_path(self.me))?;
            file.lock()?;
            *alive = Some(file);
        }
        Ok(())
    }

    /// Whether the process that wrote as `pid` has ended.
    fn gone(&self, pid: u32) -> bool {
        if pid == self.me && self.alive.lock().unwrap().is_some() {
            return false;
        }
        match OpenOptions::new().read(true).write(true).open(self.alive_path(pid)) {
            Ok(file) => file.try_lock().is_ok(),
            Err(e) => e.kind() == std::io::ErrorKind::NotFound,
        }
    }

    /// Waits until the process that writes as `pid` ends.
    fn wait_for(&self, pid: u32) -> Result<()> {
        std::fs::create_dir_all(&self.dir)?;
        open(&self.alive_path(pid))?.lock()?;
        Ok(())
    }

    /// One at the notes at a time, in any process, while the file is held.
    fn turn(&self) -> Result<File> {
        std::fs::create_dir_all(&self.dir)?;
        let turn = open(&self.dir.join("undo.turn"))?;
        turn.lock()?;
        Ok(turn)
    }

    /// Reads the notes, lets `f` change them and writes them back, with nobody
    /// else at them meanwhile.
    fn try_edit<T>(&self, f: impl FnOnce(&mut Vec<Note>) -> T) -> Result<T> {
        let _turn = self.turn()?;
        let path = self.dir.join("undo.json");
        let mut notes: Vec<Note> = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let before = notes.clone();
        let out = f(&mut notes);
        if notes != before {
            if notes.is_empty() {
                std::fs::remove_file(&path)?;
            } else {
                // Whole or not at all, whenever this program is killed.
                let next = self.dir.join("undo.json.new");
                std::fs::write(&next, serde_json::to_vec(&notes)?)?;
                std::fs::rename(&next, &path)?;
            }
        }
        Ok(out)
    }

    fn edit(&self, f: impl FnOnce(&mut Vec<Note>)) {
        if let Err(e) = self.try_edit(f) {
            warn!("noting what a session changed: {e:#}");
        }
    }
}

/// Starts the process that undoes this one's changes should it be killed.
#[cfg(all(any(target_os = "linux", windows), not(test)))]
fn watcher() {
    use std::process::{Child, Command, Stdio};
    static WATCHER: Mutex<Option<Child>> = Mutex::new(None);
    let mut watcher = WATCHER.lock().unwrap();
    if watcher.as_mut().is_some_and(|c| matches!(c.try_wait(), Ok(None))) {
        return;
    }
    let spawn = || -> std::io::Result<Child> {
        #[cfg(target_os = "linux")]
        let mut c = {
            use std::os::unix::process::CommandExt;
            // The program that runs now, also when the file was replaced; and
            // out of reach of Ctrl+C at this one's terminal.
            let mut c = Command::new("/proc/self/exe");
            c.arg0("orbitdesk").process_group(0);
            c
        };
        #[cfg(windows)]
        let mut c = {
            use std::os::windows::process::CommandExt;
            let mut c = Command::new(std::env::current_exe()?);
            c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
            c
        };
        // Its output goes where this one's does, to say what it put back.
        c.arg("undo-watch").arg(std::process::id().to_string()).stdin(Stdio::null()).spawn()
    };
    match spawn() {
        Ok(c) => *watcher = Some(c),
        Err(e) => warn!("if this program is killed, what the session changed stays until it starts again: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A computer with one display and some input devices switched off.
    #[derive(Default)]
    struct Fake {
        size: Mutex<Option<(u32, u32)>>,
        switched_on: Mutex<Vec<(u16, String)>>,
        /// The X servers whose held keys were let go.
        let_go: Mutex<Vec<Option<String>>>,
        /// Where its notes are, to look at them as a change is made.
        dir: Option<PathBuf>,
        refuses: bool,
    }

    impl Fake {
        fn at(size: (u32, u32)) -> Fake {
            Fake { size: Mutex::new(Some(size)), ..Default::default() }
        }

        fn now(&self) -> (u32, u32) {
            self.size.lock().unwrap().unwrap()
        }
    }

    impl Computer for Fake {
        fn size(&self, name: &str) -> Result<Option<(u32, u32)>> {
            Ok(if name == "one" { *self.size.lock().unwrap() } else { None })
        }

        fn set_size(&self, _: &str, size: (u32, u32)) -> Result<()> {
            if let Some(dir) = &self.dir {
                let noted = std::fs::read_to_string(dir.join("undo.json")).expect("changed before it was written down");
                assert!(noted.contains(&format!("\"now\":[{},{}]", size.0, size.1)), "{noted}");
            }
            if self.refuses {
                return Err(anyhow!("refused"));
            }
            *self.size.lock().unwrap() = Some(size);
            Ok(())
        }

        fn switch_on(&self, _: Option<&str>, devices: &[(u16, String)]) -> Result<()> {
            self.switched_on.lock().unwrap().extend_from_slice(devices);
            Ok(())
        }

        fn let_go(&self, server: Option<&str>) -> Result<()> {
            self.let_go.lock().unwrap().push(server.map(str::to_string));
            Ok(())
        }
    }

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("orbitdesk-leftovers-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    /// The notes as a process of number `me` has them; dropping it is its death.
    fn writer(dir: &Path, me: u32) -> Notes {
        Notes { dir: dir.to_path_buf(), me, boot: Some("this".into()), server: Some(":0".into()), alive: Mutex::new(None), watched: false }
    }

    const BIG: (u32, u32) = (1920, 1080);
    const SMALL: (u32, u32) = (1280, 720);
    const LESS: (u32, u32) = (1024, 768);

    /// The size there is once a writer that is gone has been seen to: what it
    /// was, or on macOS, which puts sizes back itself as a program ends (the
    /// stand-in doesn't), what was left.
    fn after_undo(was: (u32, u32), left: (u32, u32)) -> (u32, u32) {
        if cfg!(target_os = "macos") {
            left
        } else {
            was
        }
    }

    #[test]
    fn keys_are_let_go_once_their_writer_is_gone() {
        let dir = folder("keys");
        let pc = Fake::default();
        let first = writer(&dir, 1);
        first.typing();
        first.typing();
        let next = writer(&dir, 2);
        next.undo(&pc, None).unwrap();
        assert!(pc.let_go.lock().unwrap().is_empty(), "its writer lives");
        drop(first);
        next.undo(&pc, None).unwrap();
        next.undo(&pc, None).unwrap();
        assert_eq!(*pc.let_go.lock().unwrap(), [Some(":0".to_string())]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_size_is_written_down_first_and_put_back_when_its_writer_is_gone() {
        let dir = folder("size");
        let mut pc = Fake::at(BIG);
        pc.dir = Some(dir.clone());
        let first = writer(&dir, 1);
        assert_eq!(first.resize(&pc, "one", SMALL).unwrap(), BIG);
        pc.dir = None;
        // Its writer lives: a session of its own, left alone.
        let next = writer(&dir, 2);
        next.undo(&pc, None).unwrap();
        assert_eq!(pc.now(), SMALL);
        drop(first);
        next.undo(&pc, None).unwrap();
        assert_eq!(pc.now(), after_undo(BIG, SMALL));
        assert!(!dir.join("undo.json").exists() && !dir.join("undo-1.lock").exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_size_changed_since_is_left_alone() {
        let dir = folder("since");
        let pc = Fake::at(BIG);
        let first = writer(&dir, 1);
        first.resize(&pc, "one", SMALL).unwrap();
        drop(first);
        // The person there picked another.
        *pc.size.lock().unwrap() = Some(LESS);
        writer(&dir, 2).undo(&pc, None).unwrap();
        assert_eq!(pc.now(), LESS);
        assert!(!dir.join("undo.json").exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_first_size_is_kept_and_a_refused_change_adds_nothing() {
        let dir = folder("twice");
        let mut pc = Fake::at(BIG);
        let first = writer(&dir, 1);
        first.resize(&pc, "one", SMALL).unwrap();
        assert_eq!(first.resize(&pc, "one", LESS).unwrap(), SMALL);
        pc.refuses = true;
        assert!(first.resize(&pc, "one", (800, 600)).is_err());
        pc.refuses = false;
        drop(first);
        writer(&dir, 2).undo(&pc, None).unwrap();
        assert_eq!(pc.now(), after_undo(BIG, LESS));

        // And one the session put back itself is crossed out.
        *pc.size.lock().unwrap() = Some(BIG);
        let again = writer(&dir, 3);
        again.resize(&pc, "one", SMALL).unwrap();
        again.resized("one", BIG);
        assert!(!dir.join("undo.json").exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Killed with the change written down and not yet made, or made and not
    /// yet noted as done: either way it comes back.
    #[test]
    fn a_change_cut_off_half_way_is_undone() {
        let dir = folder("half");
        for there in [SMALL, LESS] {
            let pc = Fake::at(BIG);
            let first = writer(&dir, 1);
            first.resize(&pc, "one", SMALL).unwrap();
            // On the way from SMALL to LESS.
            first.write(Change::Size { display: "one".into(), was: SMALL, from: SMALL, now: LESS }).unwrap();
            *pc.size.lock().unwrap() = Some(there);
            drop(first);
            writer(&dir, 2).undo(&pc, None).unwrap();
            assert_eq!(pc.now(), after_undo(BIG, there), "killed at {there:?}");
        }
        // And on the way back to how it was.
        let pc = Fake::at(BIG);
        let first = writer(&dir, 3);
        first.resize(&pc, "one", SMALL).unwrap();
        first.write(Change::Size { display: "one".into(), was: SMALL, from: SMALL, now: BIG }).unwrap();
        drop(first);
        writer(&dir, 4).undo(&pc, None).unwrap();
        assert_eq!(pc.now(), after_undo(BIG, SMALL));
        assert!(!dir.join("undo.json").exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn input_left_off_is_switched_on_but_not_after_a_restart() {
        let dir = folder("input");
        let devices = vec![(7, "a keyboard".to_string())];
        let pc = Fake::default();
        let first = writer(&dir, 1);
        first.switching_off(&devices).unwrap();
        first.switched_on();
        assert!(!dir.join("undo.json").exists());
        first.switching_off(&devices).unwrap();
        drop(first);
        writer(&dir, 2).undo(&pc, None).unwrap();
        assert_eq!(*pc.switched_on.lock().unwrap(), devices);

        let before = writer(&dir, 3);
        before.switching_off(&devices).unwrap();
        drop(before);
        let mut after = writer(&dir, 4);
        after.boot = Some("the next".into());
        pc.switched_on.lock().unwrap().clear();
        after.undo(&pc, None).unwrap();
        assert!(pc.switched_on.lock().unwrap().is_empty() && !dir.join("undo.json").exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The process that watches: it does nothing while the one it watches
    /// lives, and undoes its changes, and only its, once it is gone.
    #[test]
    fn the_watcher_waits_for_its_program_to_end() {
        let dir = folder("watch");
        let pc = Fake::at(BIG);
        let watched = writer(&dir, 1);
        watched.resize(&pc, "one", SMALL).unwrap();
        let watcher = writer(&dir, 2);
        let (done, ended) = std::sync::mpsc::channel();
        std::thread::scope(|s| {
            s.spawn(|| {
                watcher.wait_for(1).unwrap();
                watcher.undo(&pc, Some(1)).unwrap();
                done.send(()).unwrap();
            });
            assert!(ended.recv_timeout(std::time::Duration::from_millis(300)).is_err(), "it didn't wait");
            assert_eq!(pc.now(), SMALL);
            drop(watched);
            ended.recv_timeout(std::time::Duration::from_secs(5)).expect("it waits still");
        });
        assert_eq!(pc.now(), after_undo(BIG, SMALL));
        let _ = std::fs::remove_dir_all(dir);
    }
}

//! File transfer: directory listing, file operations and streaming whole files
//! or folders in either direction. Both sides use the same sender and receiver.

use std::{
    collections::HashMap,
    fs,
    io::{Read, Write},
    path::{Component, Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};
use orbitdesk_proto::msg::{FileEntry, Msg, FILE_CHUNK};
use tokio::sync::mpsc;

/// Places to start browsing: home first, then drives or the file system root.
pub fn roots() -> Vec<String> {
    let mut v = Vec::new();
    if let Some(h) = dirs::home_dir() {
        v.push(h.to_string_lossy().into_owned());
    }
    #[cfg(windows)]
    for c in b'A'..=b'Z' {
        let d = format!("{}:\\", c as char);
        if Path::new(&d).exists() {
            v.push(d);
        }
    }
    #[cfg(not(windows))]
    v.push("/".into());
    if let Some(d) = dirs::download_dir() {
        let d = d.to_string_lossy().into_owned();
        if !v.contains(&d) {
            v.push(d);
        }
    }
    v
}

/// List a folder: folders first, then files, each sorted by name.
pub fn list(path: &str) -> std::io::Result<(String, Vec<FileEntry>)> {
    let p = fs::canonicalize(path)?;
    let mut out = Vec::new();
    for e in fs::read_dir(&p)? {
        let Ok(e) = e else { continue };
        let Ok(md) = e.metadata() else { continue };
        let modified = md
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        out.push(FileEntry { name: e.file_name().to_string_lossy().into_owned(), is_dir: md.is_dir(), size: md.len(), modified });
    }
    out.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    Ok((display(&p), out))
}

/// Path as shown to people (no `\\?\` prefix on Windows).
fn display(p: &Path) -> String {
    let s = p.to_string_lossy().into_owned();
    s.strip_prefix(r"\\?\").map(str::to_string).unwrap_or(s)
}

pub fn remove(path: &str) -> std::io::Result<()> {
    let p = Path::new(path);
    if fs::symlink_metadata(p)?.is_dir() { fs::remove_dir_all(p) } else { fs::remove_file(p) }
}

/// Answer a file-manager request from the other side. Returns None for
/// messages that are not file-manager requests.
pub fn handle_request(m: &Msg) -> Option<Msg> {
    let err = |req: u32, e: std::io::Error| Msg::FsError { req, msg: e.to_string() };
    Some(match m {
        Msg::Roots { req } => Msg::RootsList { req: *req, roots: roots() },
        Msg::ListDir { req, path } => match list(path) {
            Ok((path, entries)) => Msg::DirEntries { req: *req, path, entries },
            Err(e) => err(*req, e),
        },
        Msg::Mkdir { req, path } => match fs::create_dir_all(path) {
            Ok(()) => Msg::FsOk { req: *req },
            Err(e) => err(*req, e),
        },
        Msg::Remove { req, path } => match remove(path) {
            Ok(()) => Msg::FsOk { req: *req },
            Err(e) => err(*req, e),
        },
        Msg::Rename { req, from, to } => match fs::rename(from, to) {
            Ok(()) => Msg::FsOk { req: *req },
            Err(e) => err(*req, e),
        },
        _ => return None,
    })
}

/// Progress of one transfer, shared with whoever shows it.
#[derive(Default)]
pub struct Progress {
    pub file: std::sync::Mutex<String>,
    pub bytes: std::sync::atomic::AtomicU64,
    pub cancel: AtomicBool,
}

/// Stream a file or a whole folder as FileStart/FileChunk/FileEnd messages
/// (paths relative to `path`'s parent, with `/` separators), then
/// TransferDone. Blocking: run it on a blocking thread.
pub fn send_tree(xfer: u32, path: &Path, tx: &mpsc::Sender<Msg>, progress: &Progress) {
    send_many(xfer, &[path.to_path_buf()], tx, progress)
}

/// Like `send_tree`, for several files and folders in one transfer (copied
/// files on the clipboard), each relative to its own parent folder.
pub fn send_many(xfer: u32, paths: &[PathBuf], tx: &mpsc::Sender<Msg>, progress: &Progress) {
    let result = paths.iter().try_for_each(|p| send_one(xfer, p, tx, progress));
    let _ = tx.blocking_send(Msg::TransferDone { xfer, error: result.err() });
}

fn send_one(xfer: u32, path: &Path, tx: &mpsc::Sender<Msg>, progress: &Progress) -> Result<(), String> {
    {
        let md = fs::metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let base = path.parent().unwrap_or(Path::new(""));
        let mut files = Vec::new();
        if md.is_dir() {
            walk(path, &mut files);
            if files.is_empty() {
                // Still create the empty folder on the other side.
                let rel = rel_path(base, path).ok_or("bad path")?;
                send(tx, Msg::FileStart { xfer, path: format!("{rel}/"), size: 0 })?;
            }
        } else {
            files.push(path.to_path_buf());
        }
        for f in files {
            if progress.cancel.load(Ordering::Relaxed) {
                return Err("cancelled".into());
            }
            let rel = rel_path(base, &f).ok_or("bad path")?;
            let mut file = match fs::File::open(&f) {
                Ok(h) => h,
                Err(e) => return Err(format!("{rel}: {e}")),
            };
            let size = file.metadata().map(|m| m.len()).unwrap_or(0);
            *progress.file.lock().unwrap() = rel.clone();
            send(tx, Msg::FileStart { xfer, path: rel.clone(), size })?;
            let mut buf = vec![0u8; FILE_CHUNK];
            loop {
                if progress.cancel.load(Ordering::Relaxed) {
                    return Err("cancelled".into());
                }
                let n = file.read(&mut buf).map_err(|e| format!("{rel}: {e}"))?;
                if n == 0 {
                    break;
                }
                send(tx, Msg::FileChunk { xfer, data: buf[..n].to_vec() })?;
                progress.bytes.fetch_add(n as u64, Ordering::Relaxed);
            }
            send(tx, Msg::FileEnd { xfer })?;
        }
        Ok(())
    }
}

fn send(tx: &mpsc::Sender<Msg>, m: Msg) -> Result<(), String> {
    tx.blocking_send(m).map_err(|_| "session closed".to_string())
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = rd.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_symlink() {
            continue;
        }
        if ft.is_dir() {
            walk(&e.path(), out);
        } else if ft.is_file() {
            out.push(e.path());
        }
    }
}

fn rel_path(base: &Path, p: &Path) -> Option<String> {
    let r = p.strip_prefix(base).ok()?;
    let parts: Vec<String> = r.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
    (!parts.is_empty()).then(|| parts.join("/"))
}

/// Turn a relative path from the other side into a safe path under `dir`.
/// Anything that tries to leave `dir` is refused.
pub fn safe_join(dir: &Path, rel: &str) -> Option<PathBuf> {
    let mut out = dir.to_path_buf();
    let mut any = false;
    for part in rel.split(['/', '\\']) {
        if part.is_empty() || part == "." {
            continue;
        }
        let comp = Path::new(part).components().next()?;
        if !matches!(comp, Component::Normal(_)) || part.contains(':') {
            return None;
        }
        out.push(part);
        any = true;
    }
    any.then_some(out)
}

/// A path that does not exist yet: "name.ext", then "name (1).ext", …
fn unique(p: PathBuf) -> PathBuf {
    // A link that leads nowhere is there too.
    let taken = |p: &Path| p.symlink_metadata().is_ok();
    if !taken(&p) {
        return p;
    }
    let stem = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let ext = p.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    for n in 1.. {
        let c = p.with_file_name(format!("{stem} ({n}){ext}"));
        if !taken(&c) {
            return c;
        }
    }
    unreachable!()
}

/// A new file beside `path` to write it into. The name says that it isn't
/// whole, should the program be killed or the power go while it is written.
fn part_beside(path: &Path) -> std::io::Result<(fs::File, PathBuf)> {
    // Cut short, to stay within what a file's name may be.
    let name: String = path.file_name().map(|n| n.to_string_lossy().chars().take(50).collect()).unwrap_or_default();
    let mut n = 0u32;
    loop {
        let part = path.with_file_name(if n == 0 { format!("{name}.orbitdesk-part") } else { format!("{name}.{n}.orbitdesk-part") });
        match fs::OpenOptions::new().write(true).create_new(true).open(&part) {
            Ok(file) => return Ok((file, part)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => n += 1,
            Err(e) => return Err(e),
        }
    }
}

/// Gives the whole file at `part` the name `wanted`, or the next free one,
/// never over a file that is there.
fn give_name(part: &Path, wanted: &Path) -> std::io::Result<()> {
    loop {
        let to = unique(wanted.to_path_buf());
        match fs::hard_link(part, &to) {
            Ok(()) => {
                let _ = fs::remove_file(part);
                return Ok(());
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            // A file system without links (FAT, many shares): the name is
            // taken with an empty file of ours, and the whole one moved on it.
            Err(_) => match fs::OpenOptions::new().write(true).create_new(true).open(&to) {
                Ok(_) => return fs::rename(part, &to).inspect_err(|_| _ = fs::remove_file(&to)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e),
            },
        }
    }
}

/// Writes incoming transfers into their destination folders.
#[derive(Default)]
pub struct Receiver {
    xfers: HashMap<u32, Incoming>,
}

struct Incoming {
    dir: PathBuf,
    /// Top-level names already mapped to a free name ("a.txt" -> "a (1).txt").
    renamed: HashMap<String, String>,
    file: Option<Part>,
    bytes: u64,
    files: u32,
    error: Option<String>,
    progress: Option<Arc<Progress>>,
}

/// The file being written, under a name of its own until it is whole.
struct Part {
    file: fs::File,
    path: PathBuf,
    /// The name it gets then.
    wanted: PathBuf,
}

impl Incoming {
    /// Deletes the file being written: it isn't whole. It is one this transfer
    /// made, under a name that was free.
    fn discard(&mut self) {
        if let Some(Part { file, path, .. }) = self.file.take() {
            drop(file);
            let _ = fs::remove_file(path);
        }
    }

    /// The file being written is whole: on disk, then under its own name.
    fn finish(&mut self) -> std::io::Result<()> {
        let Some(part) = &self.file else { return Ok(()) };
        let done = part.file.sync_data().and_then(|_| give_name(&part.path, &part.wanted));
        match done {
            Ok(()) => {
                self.file = None;
                self.files += 1;
                Ok(())
            }
            Err(e) => {
                self.discard();
                Err(e)
            }
        }
    }
}

/// A transfer that stops here (cancelled, failed, the session gone) leaves no
/// part of a file behind.
impl Drop for Incoming {
    fn drop(&mut self) {
        self.discard();
    }
}

pub enum Received {
    /// Still going.
    Progress,
    /// The other side finished (or failed): files written and any error.
    Done { files: u32, bytes: u64, error: Option<String> },
}

impl Receiver {
    /// Expect transfer `xfer` and write it under `dir`.
    pub fn expect(&mut self, xfer: u32, dir: PathBuf, progress: Option<Arc<Progress>>) {
        self.xfers.insert(
            xfer,
            Incoming { dir, renamed: HashMap::new(), file: None, bytes: 0, files: 0, error: None, progress },
        );
    }

    pub fn is_expected(&self, xfer: u32) -> bool {
        self.xfers.contains_key(&xfer)
    }

    pub fn cancel(&mut self, xfer: u32) {
        self.xfers.remove(&xfer);
    }

    /// The transfers being written.
    pub fn expected(&self) -> Vec<u32> {
        self.xfers.keys().copied().collect()
    }

    /// Feed a FileStart, FileChunk, FileEnd or TransferDone message.
    pub fn handle(&mut self, m: Msg) -> Option<(u32, Received)> {
        let xfer = match &m {
            Msg::FileStart { xfer, .. } | Msg::FileChunk { xfer, .. } | Msg::FileEnd { xfer } | Msg::TransferDone { xfer, .. } => *xfer,
            _ => return None,
        };
        let x = self.xfers.get_mut(&xfer)?;
        match m {
            Msg::FileStart { path, .. } if x.error.is_none() => {
                if let Err(e) = x.start(&path) {
                    x.error = Some(format!("{path}: {e}"));
                }
            }
            Msg::FileChunk { data, .. } => {
                if let Some(part) = x.file.as_mut() {
                    if let Err(e) = part.file.write_all(&data) {
                        x.error = Some(format!("{}: {e}", part.wanted.display()));
                        x.discard();
                    } else {
                        x.bytes += data.len() as u64;
                        if let Some(pr) = &x.progress {
                            pr.bytes.fetch_add(data.len() as u64, Ordering::Relaxed);
                        }
                    }
                }
            }
            Msg::FileEnd { .. } => {
                let name = x.file.as_ref().map(|part| part.wanted.display().to_string());
                if let Err(e) = x.finish() {
                    x.error = Some(format!("{}: {e}", name.unwrap_or_default()));
                }
            }
            Msg::TransferDone { error, .. } => {
                let mut x = self.xfers.remove(&xfer)?;
                return Some((xfer, Received::Done { files: x.files, bytes: x.bytes, error: x.error.take().or(error) }));
            }
            _ => {}
        }
        Some((xfer, Received::Progress))
    }

    /// Error for transfers we are writing, so the sender can stop.
    pub fn error(&self, xfer: u32) -> Option<&str> {
        self.xfers.get(&xfer).and_then(|x| x.error.as_deref())
    }
}

impl Incoming {
    fn start(&mut self, rel: &str) -> std::io::Result<()> {
        let bad = || std::io::Error::new(std::io::ErrorKind::InvalidInput, "unsafe path");
        // One never ended isn't whole.
        self.discard();
        // Keep existing files: the top-level item gets a free name once.
        let mut parts: Vec<&str> = rel.split(['/', '\\']).filter(|s| !s.is_empty()).collect();
        let top = parts.first().copied().ok_or_else(bad)?.to_string();
        let new_top = match self.renamed.get(&top) {
            Some(n) => n.clone(),
            None => {
                let first = safe_join(&self.dir, &top).ok_or_else(bad)?;
                let free = unique(first).file_name().map(|n| n.to_string_lossy().into_owned()).ok_or_else(bad)?;
                self.renamed.insert(top.clone(), free.clone());
                free
            }
        };
        parts[0] = &new_top;
        let joined = parts.join("/");
        let path = safe_join(&self.dir, &joined).ok_or_else(bad)?;
        if rel.ends_with('/') {
            return fs::create_dir_all(&path);
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        if let Some(pr) = &self.progress {
            *pr.file.lock().unwrap() = joined;
        }
        let (file, part) = part_beside(&path)?;
        self.file = Some(Part { file, path: part, wanted: path });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_join_refuses_escapes() {
        let d = Path::new("/tmp/x");
        assert_eq!(safe_join(d, "a/b.txt"), Some(PathBuf::from("/tmp/x/a/b.txt")));
        assert_eq!(safe_join(d, "../etc/passwd"), None);
        assert_eq!(safe_join(d, "a/../../b"), None);
        assert_eq!(safe_join(d, "/etc/passwd"), Some(PathBuf::from("/tmp/x/etc/passwd")));
        assert_eq!(safe_join(d, "C:\\Windows"), None);
        assert_eq!(safe_join(d, ""), None);
    }

    /// What was not finished goes; what was, stays.
    #[test]
    fn a_transfer_cut_short_leaves_no_part_of_a_file() {
        let dst = std::env::temp_dir().join(format!("orbitdesk-cut-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dst);
        fs::create_dir_all(&dst).unwrap();
        fs::write(dst.join("half"), b"mine").unwrap();
        for ends in ["cancelled upload", "cancel", "session gone"] {
            let mut r = Receiver::default();
            r.expect(1, dst.clone(), None);
            r.handle(Msg::FileStart { xfer: 1, path: "whole".into(), size: 1 });
            r.handle(Msg::FileChunk { xfer: 1, data: vec![1] });
            r.handle(Msg::FileEnd { xfer: 1 });
            r.handle(Msg::FileStart { xfer: 1, path: "half".into(), size: 2 });
            r.handle(Msg::FileChunk { xfer: 1, data: vec![1] });
            // Not under the name a whole file would have.
            let part = dst.join("half (1).orbitdesk-part");
            assert!(part.exists() && !dst.join("half (1)").exists(), "{ends}: never written");
            match ends {
                "cancelled upload" => {
                    r.handle(Msg::TransferDone { xfer: 1, error: Some("cancelled".into()) });
                }
                "cancel" => r.cancel(1),
                _ => drop(r),
            }
            assert!(!part.exists() && !dst.join("half (1)").exists(), "{ends}: the part was left");
            assert_eq!(fs::read(dst.join("half")).unwrap(), b"mine", "{ends}: an older file was touched");
        }
        assert!(dst.join("whole").exists() && dst.join("whole (2)").exists(), "finished files went too");
        let _ = fs::remove_dir_all(&dst);
    }

    /// A file has its name only when whole, and gets it over no other, also
    /// none that appeared while it was on the way.
    #[test]
    fn a_whole_file_takes_its_name_over_nothing() {
        let dst = std::env::temp_dir().join(format!("orbitdesk-name-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dst);
        fs::create_dir_all(&dst).unwrap();
        // What a program killed here before left.
        fs::write(dst.join("a.txt.orbitdesk-part"), b"cut").unwrap();
        let mut r = Receiver::default();
        r.expect(1, dst.clone(), None);
        r.handle(Msg::FileStart { xfer: 1, path: "a.txt".into(), size: 5 });
        r.handle(Msg::FileChunk { xfer: 1, data: b"whole".to_vec() });
        assert!(!dst.join("a.txt").exists());
        assert!(dst.join("a.txt.1.orbitdesk-part").exists());
        fs::write(dst.join("a.txt"), b"theirs").unwrap();
        r.handle(Msg::FileEnd { xfer: 1 });
        let Some((_, Received::Done { files: 1, error: None, .. })) = r.handle(Msg::TransferDone { xfer: 1, error: None }) else { panic!("not done") };
        assert_eq!(fs::read(dst.join("a.txt")).unwrap(), b"theirs");
        assert_eq!(fs::read(dst.join("a (1).txt")).unwrap(), b"whole");
        assert_eq!(fs::read(dst.join("a.txt.orbitdesk-part")).unwrap(), b"cut");
        assert!(!dst.join("a.txt.1.orbitdesk-part").exists());
        let _ = fs::remove_dir_all(&dst);
    }

    #[test]
    fn folder_round_trip() {
        let src = std::env::temp_dir().join(format!("orbitdesk-src-{}", std::process::id()));
        let dst = std::env::temp_dir().join(format!("orbitdesk-dst-{}", std::process::id()));
        let _ = fs::remove_dir_all(&src);
        let _ = fs::remove_dir_all(&dst);
        fs::create_dir_all(src.join("sub")).unwrap();
        fs::write(src.join("a.txt"), b"hello").unwrap();
        fs::write(src.join("sub/b.bin"), vec![7u8; FILE_CHUNK * 3 + 5]).unwrap();
        fs::create_dir_all(&dst).unwrap();

        let (tx, mut rx) = mpsc::channel(4);
        let s = src.clone();
        let t = std::thread::spawn(move || send_tree(1, &s, &tx, &Progress::default()));
        let mut r = Receiver::default();
        r.expect(1, dst.clone(), None);
        let mut done = None;
        while let Some(m) = rx.blocking_recv() {
            if let Some((_, Received::Done { files, error, .. })) = r.handle(m) {
                done = Some((files, error));
            }
        }
        t.join().unwrap();
        assert_eq!(done, Some((2, None)));
        let name = src.file_name().unwrap();
        assert_eq!(fs::read(dst.join(name).join("a.txt")).unwrap(), b"hello");
        assert_eq!(fs::read(dst.join(name).join("sub/b.bin")).unwrap().len(), FILE_CHUNK * 3 + 5);
        let _ = fs::remove_dir_all(&src);
        let _ = fs::remove_dir_all(&dst);
    }
}

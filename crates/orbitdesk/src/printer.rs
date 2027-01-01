//! Remote printer, as in RustDesk: a document printed on the computer being
//! controlled comes out of the controller's own printer.
//!
//! The host side is Windows only, like RustDesk's. A printer named
//! "Orbitdesk Printer" uses Windows' own "Microsoft Print To PDF" driver with a
//! port that is a file, so every job lands in that file as a PDF. Sessions
//! that may use the remote printer take each finished job and send it to the
//! controller, which prints it on its default printer.
//!
//! The controller side works everywhere: `lp` on Linux and macOS, the PDF
//! app's Print verb on Windows.

use anyhow::{anyhow, bail, Result};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};

/// The name of the printer on the computer being controlled.
pub const NAME: &str = "Orbitdesk Printer";

/// Largest print job sent to the controller.
pub const MAX_JOB: usize = 32 << 20;

/// Where Windows writes the jobs.
#[cfg_attr(not(windows), allow(dead_code))]
fn spool_file() -> PathBuf {
    let base = std::env::var_os("ProgramData").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join("Orbitdesk").join("print").join("job.pdf")
}

/// Add the printer if it isn't there yet. Needs administrator rights (the
/// installer and the system service have them). Blocking.
#[cfg(windows)]
pub fn install() -> Result<()> {
    use std::os::windows::process::CommandExt;
    let file = spool_file();
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let port = file.display().to_string().replace('\'', "''");
    let script = format!(
        "$ErrorActionPreference='Stop'; \
         if (-not (Get-PrinterPort -Name '{port}' -ErrorAction SilentlyContinue)) {{ Add-PrinterPort -Name '{port}' }}; \
         if (-not (Get-Printer -Name '{NAME}' -ErrorAction SilentlyContinue)) {{ Add-Printer -Name '{NAME}' -DriverName 'Microsoft Print To PDF' -PortName '{port}' }}"
    );
    let out = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .output()
        .map_err(|e| anyhow!("powershell: {e}"))?;
    if !out.status.success() {
        bail!("can't add {NAME}: {}", String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(())
}

/// Remove the printer and its port. Blocking.
#[cfg(windows)]
pub fn uninstall() -> Result<()> {
    use std::os::windows::process::CommandExt;
    let port = spool_file().display().to_string().replace('\'', "''");
    let script = format!(
        "Remove-Printer -Name '{NAME}' -ErrorAction SilentlyContinue; \
         Remove-PrinterPort -Name '{port}' -ErrorAction SilentlyContinue"
    );
    std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .creation_flags(0x0800_0000)
        .output()
        .map_err(|e| anyhow!("powershell: {e}"))?;
    // And the folder the jobs were written to, with the program's own above it
    // when that holds nothing else.
    if let Some(dir) = spool_file().parent() {
        let _ = std::fs::remove_dir_all(dir);
        if let Some(top) = dir.parent() {
            let _ = std::fs::remove_dir(top);
        }
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn install() -> Result<()> {
    bail!("the remote printer needs a Windows computer to print from")
}

#[cfg(not(windows))]
pub fn uninstall() -> Result<()> {
    bail!("the remote printer needs a Windows computer to print from")
}

/// Take the next finished job, if there is one: the file has stopped
/// growing since `last` saw it. Only one session gets each job, because it
/// renames the file away first. Blocking.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn take_job(last: &mut Option<(u64, std::time::SystemTime)>) -> Option<Result<Vec<u8>>> {
    take_from(&DESK.file, last)
}

fn take_from(file: &Path, last: &mut Option<(u64, std::time::SystemTime)>) -> Option<Result<Vec<u8>>> {
    let meta = std::fs::metadata(file).ok()?;
    let now = (meta.len(), meta.modified().ok()?);
    if now.0 == 0 || *last != Some(now) {
        *last = Some(now);
        return None;
    }
    *last = None;
    let taken = file.with_extension(format!("{}.pdf", std::process::id() as u64 ^ rand::random::<u32>() as u64));
    std::fs::rename(file, &taken).ok()?;
    let r = (|| {
        if now.0 as usize > MAX_JOB {
            bail!("the print job is too big to send ({} MB)", now.0 >> 20);
        }
        Ok(std::fs::read(&taken)?)
    })();
    let _ = std::fs::remove_file(&taken);
    Some(r)
}

/// A job is for the sessions that were there when it was printed: what is
/// printed with none there is nobody's, and goes.
struct Desk {
    file: PathBuf,
    /// How many sessions would get what is printed now.
    there: Mutex<usize>,
}

/// One session that gets what is printed, for as long as it is held.
pub struct Attendance(Arc<Desk>);

impl Desk {
    fn new(file: PathBuf) -> Arc<Self> {
        Arc::new(Desk { file, there: Mutex::new(0) })
    }

    fn attend(self: &Arc<Self>) -> Attendance {
        let mut there = self.there.lock().unwrap();
        // Printed before anybody who is here now.
        if *there == 0 {
            clear(&self.file);
        }
        *there += 1;
        Attendance(self.clone())
    }
}

impl Drop for Attendance {
    fn drop(&mut self) {
        let mut there = self.0.there.lock().unwrap();
        *there -= 1;
        if *there == 0 {
            clear(&self.0.file);
        }
    }
}

/// Deletes the job waiting at `file`, and any that was taken and not sent.
fn clear(file: &Path) {
    let _ = std::fs::remove_file(file);
    let (Some(dir), Some(stem)) = (file.parent(), file.file_stem().and_then(|s| s.to_str())) else { return };
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name();
        if name.to_str().is_some_and(|n| n.starts_with(stem) && n.ends_with(".pdf")) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

static DESK: LazyLock<Arc<Desk>> = LazyLock::new(|| {
    // A test's sessions must not touch what really waits on this computer.
    let file = if cfg!(test) { std::env::temp_dir().join(format!("orbitdesk-test-print-{}", std::process::id())).join("job.pdf") } else { spool_file() };
    Desk::new(file)
});

/// This session gets what is printed here from now on.
pub fn attend() -> Attendance {
    DESK.attend()
}

/// When the program starts: nothing printed before it is anybody's.
pub fn clear_left() {
    clear(&DESK.file);
}

/// Print a job from the other computer on this computer's default printer.
/// Keeps a copy in the downloads folder too: returns where, and why it wasn't
/// printed when it wasn't. Blocking.
pub fn print(name: &str, data: &[u8]) -> Result<(PathBuf, Option<String>)> {
    if data.len() > MAX_JOB {
        bail!("the print job is too big");
    }
    let dir = dirs::download_dir().or_else(dirs::home_dir).unwrap_or_else(std::env::temp_dir).join("Orbitdesk prints");
    std::fs::create_dir_all(&dir)?;
    let safe: String = name.chars().map(|c| if c.is_alphanumeric() || " -_.".contains(c) { c } else { '_' }).take(80).collect();
    let file = dir.join(format!("{}-{}.pdf", safe.trim_end_matches(".pdf"), chrono_stamp()));
    std::fs::write(&file, data)?;
    // A PDF program that can't print (Edge) refuses here.
    #[cfg(windows)]
    let ran = {
        use std::os::windows::process::CommandExt;
        let p = file.display().to_string().replace('\'', "''");
        std::process::Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", &format!("Start-Process -FilePath '{p}' -Verb Print")])
            .creation_flags(0x0800_0000)
            .output()
    };
    #[cfg(not(windows))]
    let ran = std::process::Command::new("lp").arg(&file).output();
    let why = match ran {
        Ok(out) if out.status.success() => None,
        Ok(out) => Some(String::from_utf8_lossy(&out.stderr).trim().to_string()),
        Err(e) => Some(e.to_string()),
    };
    Ok((file, why))
}

/// Seconds since 1970, for unique file names.
fn chrono_stamp() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_job_is_taken_once_it_stops_growing() {
        let dir = std::env::temp_dir().join(format!("orbitdesk-print-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("job.pdf");
        let mut last = None;
        assert!(take_from(&f, &mut last).is_none(), "no file yet");
        std::fs::write(&f, b"%PDF-1.7 hello").unwrap();
        assert!(take_from(&f, &mut last).is_none(), "first look only notes the size");
        let job = take_from(&f, &mut last).unwrap().unwrap();
        assert_eq!(job, b"%PDF-1.7 hello");
        assert!(!f.exists(), "taken away");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_job_is_only_for_who_was_there_when_it_was_printed() {
        let dir = std::env::temp_dir().join(format!("orbitdesk-print-desk-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (f, taken) = (dir.join("job.pdf"), dir.join("job.4711.pdf"));
        let print = |at: &Path| std::fs::write(at, b"%PDF").unwrap();
        let desk = Desk::new(f.clone());
        print(&f);
        print(&taken);
        print(&dir.join("other.txt"));
        let first = desk.attend();
        assert!(!f.exists() && !taken.exists(), "printed before anybody came");
        assert!(dir.join("other.txt").exists());
        // Printed while the first is there: a second that comes keeps it.
        print(&f);
        let second = desk.attend();
        assert!(f.exists(), "taken from the one who was there");
        drop(first);
        assert!(f.exists());
        drop(second);
        assert!(!f.exists(), "left for whoever comes next");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

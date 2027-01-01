//! Share this computer without the window, from the moment you log in (or
//! the computer starts): `orbitdesk service install|uninstall|start|stop|status`.
//!
//! - Linux: a systemd user unit (`~/.config/systemd/user/orbitdesk.service`)
//!   that runs `orbitdesk host --service` in your login session, where the X11
//!   display is. `--system` writes a system unit instead, for a computer that
//!   logs in to X11 by itself (see `systemd_unit`).
//! - macOS: a LaunchAgent (`~/Library/LaunchAgents/app.orbitdesk.host.plist`).
//!   Screen capture needs the logged-in session, so it is an agent, not a
//!   daemon.
//! - Windows: a Windows service ("Orbitdesk", LocalSystem) that starts
//!   `orbitdesk host --service` in the session at the console and starts it
//!   again when that changes (see `win`).
//!
//! The service and the app share the same settings, so the computer keeps
//! its ID. When the app opens, the service's host steps aside (see
//! `hostlock`) and takes over again once the app is closed. A Windows service
//! set up with no person behind it keeps its own (see `home`).

use anyhow::{bail, Context, Result};
#[cfg(not(windows))]
use std::path::Path;
use std::path::PathBuf;
#[cfg(not(windows))]
use std::process::Command;
use std::time::{Duration, Instant};

#[cfg(windows)]
mod home;

/// How `service install` and `repair` end when the service is set up but this
/// computer's settings stayed where other accounts can read them. The installer
/// knows it too.
#[cfg(windows)]
const LEFT_READABLE: i32 = 3;

/// What `service uninstall` ends with when the service is stopped and marked,
/// and Windows has not forgotten it yet. The installer knows it too.
#[cfg(windows)]
const STILL_THERE: i32 = 4;

pub const USAGE: &str = "usage: orbitdesk service install [--system [--user <name>]] [--print] | uninstall | start | stop | status";

/// What the system knows about the service.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Status {
    pub installed: bool,
    pub running: bool,
    /// Where it is installed (unit or plist file, or the service name).
    pub location: String,
    /// Windows: others than an administrator can change the program it runs.
    pub exposed: bool,
}

/// How the service can be turned on from this copy of the program.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
// Elsewhere than Windows it is always as it is.
#[cfg_attr(not(windows), allow(dead_code))]
pub enum Way {
    /// As it is.
    #[default]
    Here,
    /// A copy installed for one person, where their programs can change it:
    /// it has to move to where only an administrator can.
    ForEveryone,
    /// A copy installed for everyone already, which others can still change:
    /// its installer sets that right where it is.
    Again,
    /// Such a place, and no installer beside the program to move it.
    Installer,
}

/// Which of these this copy is.
pub fn way() -> Way {
    #[cfg(windows)]
    if let Ok(exe) = exe() {
        if crate::rights::others_can_change(&exe) {
            return match exe.with_file_name("uninstall.exe").exists() {
                false => Way::Installer,
                true if crate::update::installed_for_everyone() => Way::Again,
                true => Way::ForEveryone,
            };
        }
    }
    Way::Here
}

/// What the service is and how it can be turned on: what Settings shows.
pub fn look(_core: &crate::core::Core) -> (Status, Way) {
    #[cfg(test)]
    if let Some(found) = _core.state.lock().unwrap().service.clone() {
        return found;
    }
    (status(), way())
}

impl std::fmt::Display for Status {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if !self.installed {
            return write!(f, "not installed");
        }
        write!(f, "installed ({}), {}", self.location, if self.running { "running" } else { "not running" })?;
        if self.exposed {
            write!(f, ", from a folder that others can change: set it up again")?;
        }
        Ok(())
    }
}

/// Whether the Windows service that started this process asks it to quit.
pub fn quit_asked() -> bool {
    #[cfg(windows)]
    return win::quit_asked();
    #[cfg(not(windows))]
    false
}

/// `orbitdesk service ...`
pub fn cli(args: &[String]) -> Result<()> {
    let has = |f: &str| args.iter().any(|a| a == f);
    match args.first().map(String::as_str) {
        Some("install") => {
            #[cfg(target_os = "linux")]
            let system = if has("--system") {
                let user = args.iter().position(|a| a == "--user").and_then(|i| args.get(i + 1)).cloned();
                Some(linux::system_user(user)?)
            } else {
                None
            };
            if has("--print") {
                #[cfg(target_os = "linux")]
                print!("{}", systemd_unit(&exe()?, config_dir_env().as_deref(), system.as_ref()));
                #[cfg(target_os = "macos")]
                print!("{}", launchd_plist(&exe()?, config_dir_env().as_deref(), &mac::log_dir()));
                #[cfg(windows)]
                println!("{}", win::command_line(&exe()?, &crate::config::dir()));
                return Ok(());
            }
            #[cfg(target_os = "linux")]
            let msg = linux::install(system.as_ref())?;
            #[cfg(windows)]
            {
                // From the installer, for a copy that moved: the settings it
                // had.
                let given = args.iter().position(|a| a == "--config-dir").and_then(|i| args.get(i + 1)).map(PathBuf::from);
                report(win::install(given.as_deref(), true)?);
            }
            #[cfg(not(any(target_os = "linux", windows)))]
            let msg = install()?;
            #[cfg(not(windows))]
            println!("{msg}");
        }
        #[cfg(windows)]
        Some("repair") => report(win::repair()?),
        Some("uninstall") => match uninstall() {
            Ok(said) => println!("{said}"),
            #[cfg(windows)]
            Err(e) if e.is::<win::StillThere>() => {
                eprintln!("{e}");
                std::process::exit(STILL_THERE);
            }
            Err(e) => return Err(e),
        },
        Some("start") => println!("{}", start()?),
        Some("stop") => println!("{}", stop()?),
        Some("status") => {
            println!("{}", status());
            #[cfg(windows)]
            if let Some(folder) = win::readable_settings() {
                println!("its settings are in {}, where other accounts can read them: set it up again", folder.display());
            }
        }
        #[cfg(windows)]
        Some("run") => win::run()?,
        _ => bail!(USAGE),
    }
    Ok(())
}

/// Says what was done, and ends with [`LEFT_READABLE`] when there is more to it.
#[cfg(windows)]
fn report(done: win::Installed) {
    println!("{}", done.said);
    if let Some(left) = done.left {
        tracing::warn!("{left}");
        std::process::exit(LEFT_READABLE);
    }
}

fn exe() -> Result<PathBuf> {
    let p = std::env::current_exe().context("can't find this program's path")?;
    Ok(std::fs::canonicalize(&p).unwrap_or(p))
}

/// A settings folder chosen with ORBITDESK_CONFIG_DIR goes into the service too.
#[cfg(not(windows))]
fn config_dir_env() -> Option<PathBuf> {
    std::env::var_os("ORBITDESK_CONFIG_DIR").map(PathBuf::from)
}

/// Install for the current user and start it. (Windows: `win::install`.)
#[cfg(not(windows))]
pub fn install() -> Result<String> {
    #[cfg(target_os = "linux")]
    return linux::install(None);
    #[cfg(target_os = "macos")]
    return mac::install();
    #[allow(unreachable_code)]
    {
        bail!("installing a service isn't supported on this system")
    }
}

pub fn uninstall() -> Result<String> {
    #[cfg(target_os = "linux")]
    return linux::uninstall();
    #[cfg(target_os = "macos")]
    return mac::uninstall();
    #[cfg(windows)]
    return win::uninstall();
    #[allow(unreachable_code)]
    {
        bail!("not supported on this system")
    }
}

pub fn start() -> Result<String> {
    #[cfg(target_os = "linux")]
    return linux::start(true);
    #[cfg(target_os = "macos")]
    return mac::start();
    #[cfg(windows)]
    return win::start();
    #[allow(unreachable_code)]
    {
        bail!("not supported on this system")
    }
}

pub fn stop() -> Result<String> {
    #[cfg(target_os = "linux")]
    return linux::start(false);
    #[cfg(target_os = "macos")]
    return mac::stop();
    #[cfg(windows)]
    return win::stop();
    #[allow(unreachable_code)]
    {
        bail!("not supported on this system")
    }
}

pub fn status() -> Status {
    #[cfg(target_os = "linux")]
    return linux::status();
    #[cfg(target_os = "macos")]
    return mac::status();
    #[cfg(windows)]
    return win::status();
    #[allow(unreachable_code)]
    Status::default()
}

/// Run `orbitdesk service <what>` as administrator (Windows: the UAC prompt)
/// and wait for it.
#[cfg(windows)]
pub fn run_elevated(what: &str) -> Result<()> {
    if cfg!(test) {
        bail!("not in a test");
    }
    let ps = elevation(&exe()?, what, &crate::config::dir());
    let st = crate::actions::powershell()
        .args(["-NoProfile", "-NonInteractive", "-Command", &ps])
        .creation_flags_hidden()
        .status()
        .context("can't start PowerShell")?;
    elevated_outcome(st.code())
}

/// What the elevated half's ending says.
#[cfg(windows)]
fn elevated_outcome(code: Option<i32>) -> Result<()> {
    match code {
        Some(0) => Ok(()),
        Some(STILL_THERE) => Err(win::StillThere.into()),
        Some(LEFT_READABLE) => bail!("the service is on, but this computer's settings are still where other accounts can read them"),
        _ => bail!("the change was cancelled or failed"),
    }
}

/// The PowerShell line that runs `orbitdesk service <what>` as administrator.
/// That half may run as another account, which has a settings folder of its
/// own and none of this one's environment (`ORBITDESK_CONFIG_DIR`): so an
/// install is told whose settings it is for.
#[cfg(windows)]
fn elevation(exe: &std::path::Path, what: &str, settings: &std::path::Path) -> String {
    let mut line = format!("service {what}");
    if what == "install" {
        // One argument each, as Start-Process only puts spaces between them.
        // A backslash before the closing quote would take the quote with it.
        let folder = in_full(settings).display().to_string();
        let doubled = "\\".repeat(folder.len() - folder.trim_end_matches('\\').len());
        line = format!("{line} --config-dir \"{folder}{doubled}\"");
    }
    format!(
        "$p = Start-Process -FilePath {} -ArgumentList {} -Verb RunAs -WindowStyle Hidden -Wait -PassThru; exit $p.ExitCode",
        powershell_string(&exe.display().to_string()),
        powershell_string(&line),
    )
}

/// `text` as PowerShell reads it back: between single quotes, where only a
/// quote means anything, the typographic ones included.
#[cfg(windows)]
fn powershell_string(text: &str) -> String {
    let mut out = String::from("'");
    for c in text.chars() {
        if matches!(c, '\'' | '\u{2018}' | '\u{2019}' | '\u{201a}' | '\u{201b}') {
            out.push(c);
        }
        out.push(c);
    }
    out.push('\'');
    out
}

/// A folder as another program is told it: from its drive down, without a
/// separator at the end.
#[cfg(windows)]
fn in_full(folder: &std::path::Path) -> PathBuf {
    std::path::absolute(folder).unwrap_or_else(|_| folder.to_path_buf()).components().collect()
}

/// Moves this copy, installed for one person, to where only an administrator
/// changes it, and turns the service on there with these settings. That is the
/// installer's work, which asks Windows for an administrator itself. When it
/// works it ends this program and opens the other one, so what comes back from
/// here is why nothing changed. A copy that is for everyone already stays open:
/// its installer only sets the service up.
#[cfg(windows)]
pub fn move_to_everyone() -> Result<()> {
    if cfg!(test) {
        bail!("not in a test");
    }
    // Not `exe()`: the installer compares folders as Windows lists them.
    let app = std::env::current_exe().context("can't find this program's path")?;
    let result = std::env::temp_dir().join(format!("orbitdesk-move-{}.txt", std::process::id()));
    let _ = std::fs::remove_file(&result);
    let done = std::process::Command::new(app.with_file_name("uninstall.exe"))
        .arg("/TOEVERYONE")
        .arg(format!("/CONFIG={}", in_full(&crate::config::dir()).display()))
        .arg(format!("/RESULT={}", result.display()))
        .status()
        .context("can't start the installer")?;
    if !done.success() {
        let why = std::fs::read_to_string(&result).unwrap_or_else(|_| "the installer stopped with an error".into());
        let _ = std::fs::remove_file(&result);
        bail!(why);
    }
    Ok(())
}

#[cfg(windows)]
trait HiddenWindow {
    fn creation_flags_hidden(&mut self) -> &mut Self;
}

#[cfg(windows)]
impl HiddenWindow for std::process::Command {
    fn creation_flags_hidden(&mut self) -> &mut Self {
        use std::os::windows::process::CommandExt;
        self.creation_flags(0x0800_0000) // CREATE_NO_WINDOW
    }
}

// --- file contents (generated on every system so they can be tested) ------

/// A systemd value in double quotes.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn systemd_quote(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"").replace('%', "%%"))
}

/// For a system unit: the account whose X11 session is shared.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub struct SystemUser {
    pub name: String,
    pub home: PathBuf,
    pub display: String,
}

/// The systemd unit. Without `system` it is a user unit: it runs in your
/// login session, which is where the X11 display and its cookie are, so it
/// shares the screen you see once you've logged in. With `system` it is a
/// system unit that runs as that user on display `:0` with their
/// `~/.Xauthority`: that works for a computer that logs in to an X11 session
/// by itself (auto-login), not for the login screen or for Wayland.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn systemd_unit(exe: &std::path::Path, config_dir: Option<&std::path::Path>, system: Option<&SystemUser>) -> String {
    let mut s = String::from("[Unit]\nDescription=Orbitdesk remote desktop host (shares this screen for unattended access)\n");
    s.push_str("Documentation=https://github.com/FablePeak/orbitdesk\n");
    if system.is_some() {
        s.push_str("Wants=network-online.target\nAfter=network-online.target display-manager.service\n");
    } else {
        s.push_str("After=graphical-session.target\n");
    }
    s.push_str("\n[Service]\nType=simple\n");
    if let Some(u) = system {
        s.push_str(&format!("User={}\n", u.name));
        s.push_str(&format!("Environment={}\n", systemd_quote(&format!("HOME={}", u.home.display()))));
        s.push_str(&format!("Environment={}\n", systemd_quote(&format!("DISPLAY={}", u.display))));
        s.push_str(&format!("Environment={}\n", systemd_quote(&format!("XAUTHORITY={}/.Xauthority", u.home.display().to_string().trim_end_matches('/')))));
        // The user's sound server (for sending sound); %U is that user's id.
        s.push_str("Environment=XDG_RUNTIME_DIR=/run/user/%U\n");
    }
    if let Some(d) = config_dir {
        s.push_str(&format!("Environment={}\n", systemd_quote(&format!("ORBITDESK_CONFIG_DIR={}", d.display()))));
    }
    s.push_str(&format!("ExecStart={} host --service\n", systemd_quote(&exe.display().to_string())));
    s.push_str("Restart=always\nRestartSec=3\n");
    s.push_str(&format!("\n[Install]\nWantedBy={}\n", if system.is_some() { "graphical.target" } else { "default.target" }));
    s
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// The macOS LaunchAgent. It runs in the logged-in (Aqua) session, which is
/// what screen capture needs, and starts again if it stops.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn launchd_plist(exe: &std::path::Path, config_dir: Option<&std::path::Path>, log_dir: &std::path::Path) -> String {
    let mut env = String::new();
    if let Some(d) = config_dir {
        env = format!(
            "    <key>EnvironmentVariables</key>\n    <dict>\n        <key>ORBITDESK_CONFIG_DIR</key>\n        <string>{}</string>\n    </dict>\n",
            xml_escape(&d.display().to_string())
        );
    }
    let log = xml_escape(&log_dir.join("host.log").display().to_string());
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>{label}</string>
    <key>ProgramArguments</key>
    <array>
        <string>{exe}</string>
        <string>host</string>
        <string>--service</string>
    </array>
{env}    <key>RunAtLoad</key>
    <true/>
    <key>KeepAlive</key>
    <true/>
    <key>ThrottleInterval</key>
    <integer>5</integer>
    <key>ProcessType</key>
    <string>Interactive</string>
    <key>LimitLoadToSessionType</key>
    <string>Aqua</string>
    <key>StandardOutPath</key>
    <string>{log}</string>
    <key>StandardErrorPath</key>
    <string>{log}</string>
</dict>
</plist>
"#,
        label = MAC_LABEL,
        exe = xml_escape(&exe.display().to_string()),
    )
}

/// What has become of the file a running program was started from.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
#[derive(Debug, PartialEq)]
pub enum Own {
    Same,
    /// Gone from there for half a minute: the app was removed.
    Removed,
    /// Another file has been there for ten seconds: the app was upgraded.
    Replaced,
}

/// macOS has no uninstaller: dragging the app to the Trash leaves its
/// LaunchAgent starting a program that is gone, and leaves the one that runs
/// running, as replacing the app leaves the old one. The service's host
/// watches for both. `T` tells one file from another.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub struct OwnFile<T> {
    started: T,
    missing_since: Option<Instant>,
    new: Option<(T, Instant)>,
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
impl<T: PartialEq> OwnFile<T> {
    pub fn new(started: T) -> OwnFile<T> {
        OwnFile { started, missing_since: None, new: None }
    }

    /// `there` is what is at the program's path now.
    pub fn look(&mut self, there: Option<T>, now: Instant) -> Own {
        let Some(file) = there else {
            self.new = None;
            let since = *self.missing_since.get_or_insert(now);
            return if now.duration_since(since) >= Duration::from_secs(30) { Own::Removed } else { Own::Same };
        };
        self.missing_since = None;
        if file == self.started {
            self.new = None;
            return Own::Same;
        }
        match &self.new {
            // Still being copied, it keeps changing.
            Some((seen, since)) if *seen == file => {
                if now.duration_since(*since) >= Duration::from_secs(10) {
                    Own::Replaced
                } else {
                    Own::Same
                }
            }
            _ => {
                self.new = Some((file, now));
                Own::Same
            }
        }
    }
}

/// The running program's own file, watched (macOS).
#[cfg(target_os = "macos")]
pub struct Itself {
    path: PathBuf,
    file: OwnFile<(u64, u64, i64)>,
}

#[cfg(target_os = "macos")]
impl Itself {
    fn at(path: &Path) -> Option<(u64, u64, i64)> {
        use std::os::unix::fs::MetadataExt;
        std::fs::metadata(path).ok().map(|m| (m.ino(), m.len(), m.mtime()))
    }

    pub fn new() -> Option<Itself> {
        let path = exe().ok()?;
        let file = OwnFile::new(Itself::at(&path)?);
        Some(Itself { path, file })
    }

    pub fn look(&mut self) -> Own {
        // A disk that isn't there now says nothing about the app on it.
        let mut parts = self.path.strip_prefix("/Volumes").ok().map(|p| p.components());
        if let Some(disk) = parts.as_mut().and_then(Iterator::next) {
            if !Path::new("/Volumes").join(disk).exists() {
                return Own::Same;
            }
        }
        self.file.look(Itself::at(&self.path), Instant::now())
    }

    /// Takes away the LaunchAgent that starts this copy, if one does, and
    /// unloads it, which ends this process.
    pub fn forget(&self) {
        mac::forget(&self.path);
    }
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub const LINUX_UNIT: &str = "orbitdesk.service";
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub const MAC_LABEL: &str = "app.orbitdesk.host";

#[cfg(not(windows))]
fn run(cmd: &str, args: &[&str]) -> Result<String> {
    let out = Command::new(cmd).args(args).output().with_context(|| format!("can't run {cmd}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        bail!("{cmd} {}: {}", args.join(" "), if err.is_empty() { format!("{}", out.status) } else { err });
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

#[cfg(not(windows))]
fn write_file(path: &Path, body: &str) -> Result<()> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).with_context(|| format!("can't make {}", d.display()))?;
    }
    std::fs::write(path, body).with_context(|| format!("can't write {}", path.display()))
}

#[cfg(target_os = "linux")]
mod linux {
    use super::*;

    fn user_unit_path() -> PathBuf {
        let base = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|| dirs::home_dir().unwrap_or_default().join(".config"));
        base.join("systemd/user").join(LINUX_UNIT)
    }

    fn system_unit_path() -> PathBuf {
        PathBuf::from("/etc/systemd/system").join(LINUX_UNIT)
    }

    /// The account for a system unit: the one named, else the one that ran
    /// sudo, else this one. Its home folder comes from /etc/passwd.
    pub fn system_user(name: Option<String>) -> Result<SystemUser> {
        let name = name.or_else(|| std::env::var("SUDO_USER").ok()).unwrap_or_else(whoami::username);
        let passwd = std::fs::read_to_string("/etc/passwd").unwrap_or_default();
        let home = passwd
            .lines()
            .map(|l| l.split(':').collect::<Vec<_>>())
            .find(|f| f.len() >= 6 && f[0] == name)
            .map(|f| PathBuf::from(f[5]))
            .with_context(|| format!("no account named {name}"))?;
        Ok(SystemUser { name, home, display: std::env::var("DISPLAY").ok().filter(|d| !d.is_empty()).unwrap_or_else(|| ":0".into()) })
    }

    pub fn install(system: Option<&SystemUser>) -> Result<String> {
        let exe = exe()?;
        // A system unit runs as that account, which reads its own settings.
        let unit = systemd_unit(&exe, config_dir_env().as_deref(), system);
        if system.is_some() {
            let path = system_unit_path();
            write_file(&path, &unit).context("a system unit needs root (sudo)")?;
            run("systemctl", &["daemon-reload"])?;
            run("systemctl", &["enable", "--now", LINUX_UNIT])?;
            return Ok(format!("installed {} and started it", path.display()));
        }
        let path = user_unit_path();
        write_file(&path, &unit)?;
        run("systemctl", &["--user", "daemon-reload"]).context("wrote the unit, but systemd's user manager isn't reachable")?;
        run("systemctl", &["--user", "enable", "--now", LINUX_UNIT])?;
        Ok(format!("installed {} and started it; it starts whenever you log in", path.display()))
    }

    pub fn uninstall() -> Result<String> {
        let mut done = Vec::new();
        let user = user_unit_path();
        if user.exists() {
            let _ = run("systemctl", &["--user", "disable", "--now", LINUX_UNIT]);
            std::fs::remove_file(&user)?;
            let _ = run("systemctl", &["--user", "daemon-reload"]);
            done.push(user.display().to_string());
        }
        let sys = system_unit_path();
        if sys.exists() {
            run("systemctl", &["disable", "--now", LINUX_UNIT])?;
            std::fs::remove_file(&sys).context("removing the system unit needs root (sudo)")?;
            let _ = run("systemctl", &["daemon-reload"]);
            done.push(sys.display().to_string());
        }
        Ok(if done.is_empty() { "the service wasn't installed".into() } else { format!("removed {}", done.join(" and ")) })
    }

    fn scope() -> Option<bool> {
        if user_unit_path().exists() {
            Some(true)
        } else if system_unit_path().exists() {
            Some(false)
        } else {
            None
        }
    }

    pub fn start(on: bool) -> Result<String> {
        let verb = if on { "start" } else { "stop" };
        match scope() {
            Some(true) => run("systemctl", &["--user", verb, LINUX_UNIT])?,
            Some(false) => run("systemctl", &[verb, LINUX_UNIT])?,
            None => bail!("the service isn't installed (orbitdesk service install)"),
        };
        Ok(format!("{}", status()))
    }

    pub fn status() -> Status {
        let Some(user) = scope() else { return Status::default() };
        let mut args = vec!["is-active", "--quiet", LINUX_UNIT];
        if user {
            args.insert(0, "--user");
        }
        let running = Command::new("systemctl").args(&args).status().is_ok_and(|s| s.success());
        let location = if user { user_unit_path() } else { system_unit_path() }.display().to_string();
        Status { installed: true, running, location, exposed: false }
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use super::*;

    fn plist_path() -> PathBuf {
        dirs::home_dir().unwrap_or_default().join("Library/LaunchAgents").join(format!("{MAC_LABEL}.plist"))
    }

    pub fn log_dir() -> PathBuf {
        dirs::home_dir().unwrap_or_default().join("Library/Logs/Orbitdesk")
    }

    fn domain() -> Result<String> {
        Ok(format!("gui/{}", run("id", &["-u"])?.trim()))
    }

    pub fn install() -> Result<String> {
        let path = plist_path();
        let _ = std::fs::create_dir_all(log_dir());
        write_file(&path, &launchd_plist(&exe()?, config_dir_env().as_deref(), &log_dir()))?;
        let d = domain()?;
        let _ = run("launchctl", &["bootout", &format!("{d}/{MAC_LABEL}")]);
        run("launchctl", &["bootstrap", &d, &path.display().to_string()])?;
        Ok(format!("installed {} and started it; it starts whenever you log in", path.display()))
    }

    /// The app at `exe` was removed: so is the LaunchAgent, if it is the one
    /// that starts it. The file first: unloading ends this process.
    pub fn forget(exe: &Path) {
        let path = plist_path();
        let started = format!("<string>{}</string>", xml_escape(&exe.display().to_string()));
        if !std::fs::read_to_string(&path).is_ok_and(|plist| plist.contains(&started)) {
            return;
        }
        let _ = std::fs::remove_file(&path);
        if let Ok(domain) = domain() {
            let _ = run("launchctl", &["bootout", &format!("{domain}/{MAC_LABEL}")]);
        }
    }

    pub fn uninstall() -> Result<String> {
        let path = plist_path();
        if !path.exists() {
            return Ok("the service wasn't installed".into());
        }
        let _ = run("launchctl", &["bootout", &format!("{}/{MAC_LABEL}", domain()?)]);
        std::fs::remove_file(&path)?;
        Ok(format!("removed {}", path.display()))
    }

    pub fn start() -> Result<String> {
        let path = plist_path();
        if !path.exists() {
            bail!("the service isn't installed (orbitdesk service install)");
        }
        let d = domain()?;
        let _ = run("launchctl", &["bootstrap", &d, &path.display().to_string()]);
        run("launchctl", &["kickstart", &format!("{d}/{MAC_LABEL}")])?;
        Ok(format!("{}", status()))
    }

    pub fn stop() -> Result<String> {
        // KeepAlive would start it again, so unload it until the next login.
        run("launchctl", &["bootout", &format!("{}/{MAC_LABEL}", domain()?)])?;
        Ok(format!("{}", status()))
    }

    pub fn status() -> Status {
        let path = plist_path();
        if !path.exists() {
            return Status::default();
        }
        let running = domain()
            .and_then(|d| run("launchctl", &["print", &format!("{d}/{MAC_LABEL}")]))
            .is_ok_and(|o| o.contains("state = running"));
        Status { installed: true, running, location: path.display().to_string(), exposed: false }
    }
}

/// The Windows service. A service runs in session 0, which can't see the
/// desktop, so it starts `orbitdesk host --service` in the session at the
/// console, as LocalSystem with that session's ID, on the `winsta0\default`
/// desktop, and starts it again whenever it exits or the console session
/// changes. It presses Ctrl+Alt+Del when that host asks (see `sas`).
#[cfg(windows)]
pub mod win {
    use super::*;
    use std::{
        ffi::{OsStr, OsString},
        os::windows::ffi::{OsStrExt, OsStringExt},
        path::Path,
        sync::mpsc,
        time::Duration,
    };
    use windows::{
        core::{HSTRING, PCWSTR, PWSTR},
        Win32::{
            Foundation::{CloseHandle, LocalFree, HANDLE, HLOCAL, WAIT_OBJECT_0, WAIT_TIMEOUT},
            UI::Shell::CommandLineToArgvW,
            Security::{DuplicateTokenEx, SecurityImpersonation, SetTokenInformation, TokenPrimary, TokenSessionId, TOKEN_ALL_ACCESS},
            System::{
                RemoteDesktop::WTSGetActiveConsoleSessionId,
                Threading::{
                    CreateEventW, CreateProcessAsUserW, GetCurrentProcess, OpenEventW, OpenProcessToken, SetEvent, TerminateProcess, WaitForSingleObject,
                    CREATE_NO_WINDOW, CREATE_UNICODE_ENVIRONMENT, PROCESS_INFORMATION, STARTUPINFOW, SYNCHRONIZATION_SYNCHRONIZE,
                },
            },
        },
    };
    use windows_service::{
        define_windows_service,
        service::{
            ServiceAccess, ServiceControl, ServiceControlAccept, ServiceErrorControl, ServiceExitCode, ServiceInfo, ServiceStartType,
            ServiceState, ServiceStatus, ServiceType,
        },
        service_control_handler::{self, ServiceControlHandlerResult},
        service_dispatcher,
        service_manager::{ServiceManager, ServiceManagerAccess},
    };

    pub const NAME: &str = "Orbitdesk";

    pub fn command_line(exe: &Path, config_dir: &Path) -> String {
        format!("\"{}\" service run --config-dir \"{}\"", exe.display(), config_dir.display())
    }

    fn manager(create: bool) -> Result<ServiceManager> {
        let access = if create { ServiceManagerAccess::CONNECT | ServiceManagerAccess::CREATE_SERVICE } else { ServiceManagerAccess::CONNECT };
        ServiceManager::local_computer(None::<&str>, access).context("can't open the service manager (run as administrator)")
    }

    /// Where the install keeps what the Ctrl+Alt+Del setting was.
    const KEPT: (&str, &str) = (r"SOFTWARE\Orbitdesk", "SasBefore");
    /// What is kept where there was no setting.
    const UNSET: u32 = u32::MAX;

    /// What to keep of the setting as an install finds it. Versions that kept
    /// nothing set 3: found with their service there, it counts as unset.
    pub fn sas_to_keep(service_there: bool, now: Option<u32>) -> u32 {
        match now {
            Some(3) if service_there => UNSET,
            Some(value) => value,
            None => UNSET,
        }
    }

    /// What the setting becomes as the service goes: `None` leaves it alone,
    /// `Some(None)` takes it away.
    pub fn sas_after(kept: Option<u32>, now: Option<u32>) -> Option<Option<u32>> {
        match kept {
            Some(UNSET) => Some(None),
            Some(value) => Some(Some(value)),
            None => (now == Some(3)).then_some(None),
        }
    }

    /// Writes a number under HKEY_LOCAL_MACHINE, or takes the value away.
    fn set_machine_dword((key, name): (&str, &str), value: Option<u32>) {
        let key = format!(r"HKLM\{key}");
        let value = value.map(|v| v.to_string());
        let args: &[&str] = match &value {
            Some(v) => &["add", &key, "/v", name, "/t", "REG_DWORD", "/d", v, "/f"],
            None => &["delete", &key, "/v", name, "/f"],
        };
        let _ = std::process::Command::new(crate::actions::system_program("reg.exe")).args(args).creation_flags_hidden().status();
    }

    /// A service's command line, taken apart as Windows does it: the program,
    /// and the settings folder after `--config-dir`.
    pub fn of_command(command: &OsStr) -> (PathBuf, Option<PathBuf>) {
        let wide: Vec<u16> = command.encode_wide().chain(Some(0)).collect();
        let mut count = 0;
        let list = unsafe { CommandLineToArgvW(PCWSTR(wide.as_ptr()), &mut count) };
        if list.is_null() {
            return Default::default();
        }
        let args: Vec<OsString> =
            unsafe { std::slice::from_raw_parts(list, count.max(0) as usize) }.iter().map(|a| OsString::from_wide(unsafe { a.as_wide() })).collect();
        unsafe { LocalFree(Some(HLOCAL(list.cast()))) };
        let program = args.first().map(PathBuf::from).unwrap_or_default();
        let settings = args.iter().position(|a| a == "--config-dir").and_then(|i| args.get(i + 1)).map(PathBuf::from);
        (program, settings)
    }

    /// The settings somebody named for the service: what `ORBITDESK_CONFIG_DIR`
    /// says; else those it already has, so that the computer keeps its ID and
    /// password; else those given. Which folder that comes to, also where
    /// nobody named one, is `home::choose`'s to say.
    pub fn named_settings(said: Option<OsString>, there: Option<PathBuf>, given: Option<&Path>) -> Option<PathBuf> {
        said.map(PathBuf::from).or(there).or_else(|| given.map(Path::to_path_buf))
    }

    /// The service's settings folder when other accounts can read it.
    pub fn readable_settings() -> Option<PathBuf> {
        let folder = of_command(&command(&manager(false).ok()?)?).1?;
        home::Profiles::read().ok()?.readable(&folder).then_some(folder)
    }

    /// What an install or a repair did.
    pub struct Installed {
        pub said: String,
        /// What is left to do where this computer's settings couldn't be moved.
        pub left: Option<String>,
    }

    /// How long the service is given to stop (its host has 10 seconds to quit),
    /// and Windows to forget a removed one.
    const STOPPING: Duration = Duration::from_secs(30);
    const GOING: Duration = Duration::from_secs(20);
    const LOOK: Duration = Duration::from_millis(200);

    const DOES_NOT_EXIST: i32 = 1060;
    const MARKED_FOR_DELETE: i32 = 1072;

    /// Stopped and marked, and still there: somebody holds it open.
    #[derive(Debug)]
    pub struct StillThere;

    impl std::fmt::Display for StillThere {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "Windows has not removed the {NAME} service yet: close the Services window if it is open, or restart the computer")
        }
    }

    impl std::error::Error for StillThere {}

    /// Looks until `done` says yes, for `limit` at most.
    fn wait_for(limit: Duration, step: Duration, mut done: impl FnMut() -> bool) -> bool {
        let since = std::time::Instant::now();
        loop {
            if done() {
                return true;
            }
            if since.elapsed() >= limit {
                return false;
            }
            std::thread::sleep(step);
        }
    }

    fn says(e: &windows_service::Error, code: i32) -> bool {
        matches!(e, windows_service::Error::Winapi(e) if e.raw_os_error() == Some(code))
    }

    /// Whether Windows knows no service `name`. A removed one it keeps until it
    /// has stopped and nothing holds it open.
    fn gone(m: &ServiceManager, name: &str) -> bool {
        m.open_service(name, ServiceAccess::QUERY_STATUS).is_err_and(|e| says(&e, DOES_NOT_EXIST))
    }

    /// Whether the service `name` is removed and only waits to go.
    fn going(name: &str) -> bool {
        crate::sas::win::machine_dword(&format!(r"SYSTEM\CurrentControlSet\Services\{name}"), "DeleteFlag") == Some(1)
    }

    fn stopped(svc: &windows_service::service::Service) -> bool {
        wait_for(STOPPING, LOOK, || svc.query_status().is_ok_and(|s| s.current_state == ServiceState::Stopped))
    }

    fn stop_and_wait(svc: &windows_service::service::Service) {
        let _ = svc.stop();
        stopped(svc);
    }

    /// The command line of the service that is there.
    fn command(m: &ServiceManager) -> Option<OsString> {
        let svc = m.open_service(NAME, ServiceAccess::QUERY_CONFIG).ok()?;
        svc.query_config().ok().map(|c| c.executable_path.into_os_string())
    }

    /// Registers the service to run this program, or changes the one that is
    /// there to; `given` are the settings for a new one. With `start` it is
    /// started from here, and one that was running is stopped first. Settings
    /// that others can read are moved (see `home`).
    pub fn install(given: Option<&Path>, start: bool) -> Result<Installed> {
        let exe = exe()?;
        // It runs as SYSTEM: what others can put in its place would too. What
        // is there already is left as it is.
        if crate::rights::others_can_change(&exe) {
            bail!(
                "{} is where programs without an administrator's rights can change it, so a service can't run from here. Install it for everyone, in Program Files, and turn the service on there.",
                exe.display()
            );
        }
        let m = manager(true)?;
        // One removed a moment ago is there until it has gone, and can be
        // neither changed nor made anew until then.
        if going(NAME) && !wait_for(STOPPING + GOING, LOOK, || gone(&m, NAME)) {
            return Err(StillThere.into());
        }
        let there = command(&m).and_then(|c| of_command(&c).1);
        let named = named_settings(std::env::var_os("ORBITDESK_CONFIG_DIR"), there, given);
        let chosen = home::choose(named, &crate::config::dir(), home::as_system(), &home::Profiles::read()?);
        let access = ServiceAccess::QUERY_STATUS | ServiceAccess::START | ServiceAccess::STOP | ServiceAccess::CHANGE_CONFIG;
        let was_running = status().running;
        let service_there = m.open_service(NAME, ServiceAccess::QUERY_STATUS).is_ok();
        let mut svc = m.open_service(NAME, access).ok();
        // One that runs still runs what it did: end it first, also so that its
        // settings hold still while they are moved.
        let stopped = was_running && (start || chosen.from.is_some());
        if let (true, Some(svc)) = (stopped, &svc) {
            stop_and_wait(svc);
        }
        let left = home::settle(chosen, |settings| {
            let info = ServiceInfo {
                name: OsString::from(NAME),
                display_name: OsString::from("Orbitdesk remote desktop"),
                service_type: ServiceType::OWN_PROCESS,
                start_type: ServiceStartType::AutoStart,
                error_control: ServiceErrorControl::Normal,
                executable_path: exe.clone(),
                // The app's settings folder, so the computer keeps its ID.
                launch_arguments: vec!["service".into(), "run".into(), "--config-dir".into(), settings.into()],
                dependencies: vec![],
                account_name: None,
                account_password: None,
            };
            match &svc {
                Some(s) => s.change_config(&info).context("can't update the service")?,
                None => svc = Some(m.create_service(&info, access).context("can't create the service (run as administrator)")?),
            }
            Ok(())
        });
        // Also when it failed: what ran before runs again.
        if let (true, Err(_), Some(svc)) = (stopped, &left, &svc) {
            let _ = svc.start::<&str>(&[]);
        }
        let (left, svc) = (left?, svc.context("can't create the service")?);
        let _ = svc.set_description("Shares this computer for unattended access with Orbitdesk.");
        // Let services press Ctrl+Alt+Del, keeping what the setting was.
        use crate::sas::win::{machine_dword, SETTING};
        if machine_dword(KEPT.0, KEPT.1).is_none() {
            set_machine_dword(KEPT, Some(sas_to_keep(service_there, machine_dword(SETTING.0, SETTING.1))));
        }
        set_machine_dword(SETTING, Some(3));
        if !start && !stopped {
            return Ok(Installed { said: format!("installed the {NAME} service"), left });
        }
        let _ = svc.start::<&str>(&[]);
        Ok(Installed { said: format!("installed the {NAME} service and started it"), left })
    }

    /// Registers the service anew from this program when the one it runs can be
    /// changed by others than an administrator, or its settings read by them:
    /// what an installer for everyone does. One that was running is started
    /// again, from here.
    pub fn repair() -> Result<Installed> {
        let now = status();
        if !now.exposed && readable_settings().is_none() {
            return Ok(Installed { said: format!("the {NAME} service can stay as it is"), left: None });
        }
        install(None, now.running)
    }

    pub fn uninstall() -> Result<String> {
        let m = manager(false)?;
        let Ok(svc) = m.open_service(NAME, ServiceAccess::QUERY_STATUS | ServiceAccess::STOP | ServiceAccess::DELETE) else {
            return Ok("the service wasn't installed".into());
        };
        // Its host is given the time to do what its sessions owe the computer.
        stop_and_wait(&svc);
        match svc.delete() {
            Err(e) if says(&e, MARKED_FOR_DELETE) => {}
            done => done.context("can't remove the service (run as administrator)")?,
        }
        // Held open by this, it would never go.
        drop(svc);
        // What came with it goes with it: the setting, and the printer its
        // host added.
        use crate::sas::win::{machine_dword, SETTING};
        let kept = machine_dword(KEPT.0, KEPT.1);
        if let Some(value) = sas_after(kept, machine_dword(SETTING.0, SETTING.1)) {
            set_machine_dword(SETTING, value);
        }
        if kept.is_some() {
            set_machine_dword(KEPT, None);
        }
        if let Err(e) = crate::printer::uninstall() {
            tracing::warn!("removing the remote printer: {e:#}");
        }
        if !wait_for(GOING, LOOK, || gone(&m, NAME)) {
            return Err(StillThere.into());
        }
        Ok(format!("removed the {NAME} service"))
    }

    pub fn start() -> Result<String> {
        let svc = manager(false)?.open_service(NAME, ServiceAccess::START | ServiceAccess::QUERY_STATUS).context("the service isn't installed")?;
        svc.start::<&str>(&[]).context("can't start the service")?;
        Ok(format!("{}", status()))
    }

    pub fn stop() -> Result<String> {
        let svc = manager(false)?.open_service(NAME, ServiceAccess::STOP | ServiceAccess::QUERY_STATUS).context("the service isn't installed")?;
        svc.stop().context("can't stop the service")?;
        if !stopped(&svc) {
            bail!("the {NAME} service didn't stop");
        }
        Ok(format!("{}", status()))
    }

    pub fn status() -> Status {
        // One that only waits to go is not installed any more.
        if going(NAME) {
            return Status::default();
        }
        let Ok(m) = manager(false) else { return Status::default() };
        let Ok(svc) = m.open_service(NAME, ServiceAccess::QUERY_STATUS) else { return Status::default() };
        let running = svc.query_status().is_ok_and(|s| s.current_state == ServiceState::Running);
        let exposed = command(&m).is_some_and(|c| crate::rights::others_can_change(&of_command(&c).0));
        Status { installed: true, running, location: format!("Windows service \"{NAME}\""), exposed }
    }

    define_windows_service!(ffi_service_main, service_main);

    /// `orbitdesk service run`: called by the service manager.
    pub fn run() -> Result<()> {
        service_dispatcher::start(NAME, ffi_service_main).context("not started by the service manager")?;
        Ok(())
    }

    fn service_main(_args: Vec<OsString>) {
        if let Err(e) = run_service() {
            tracing::warn!("service: {e:#}");
        }
    }

    fn config_dir() -> PathBuf {
        let a: Vec<String> = std::env::args().collect();
        a.iter().position(|x| x == "--config-dir").and_then(|i| a.get(i + 1)).map(PathBuf::from).unwrap_or_else(crate::config::dir)
    }

    fn run_service() -> Result<()> {
        let (stop_tx, stop_rx) = mpsc::channel();
        let handler = move |ev| match ev {
            ServiceControl::Stop | ServiceControl::Shutdown => {
                let _ = stop_tx.send(());
                ServiceControlHandlerResult::NoError
            }
            ServiceControl::Interrogate => ServiceControlHandlerResult::NoError,
            _ => ServiceControlHandlerResult::NotImplemented,
        };
        let h = service_control_handler::register(NAME, handler)?;
        let status = |state, accept| ServiceStatus {
            service_type: ServiceType::OWN_PROCESS,
            current_state: state,
            controls_accepted: accept,
            exit_code: ServiceExitCode::Win32(0),
            checkpoint: 0,
            wait_hint: Duration::default(),
            process_id: None,
        };
        h.set_service_status(status(ServiceState::Running, ServiceControlAccept::STOP | ServiceControlAccept::SHUTDOWN))?;
        let dir = config_dir();
        // The host, its session, what serves it Ctrl+Alt+Del, and how it is
        // asked to quit.
        let mut child: Option<(HANDLE, u32, Option<crate::sas::win::Served>, Option<Quit>)> = None;
        let mut last_spawn: Option<std::time::Instant> = None;
        loop {
            if stop_rx.recv_timeout(Duration::from_secs(2)).is_ok() {
                break;
            }
            let session = unsafe { WTSGetActiveConsoleSessionId() };
            let alive = child.as_ref().is_some_and(|&(p, s, ..)| s == session && unsafe { WaitForSingleObject(p, 0) } == WAIT_TIMEOUT);
            if alive {
                continue;
            }
            if let Some((p, _, _, quit)) = child.take() {
                end(p, quit);
            }
            if session == u32::MAX || last_spawn.is_some_and(|t| t.elapsed() < Duration::from_secs(3)) {
                continue;
            }
            last_spawn = Some(std::time::Instant::now());
            let pipe = crate::sas::win::Pipe::new(crate::sas::win::SYSTEM_ONLY).inspect_err(|e| tracing::warn!("service: {e:#}")).ok();
            let quit = Quit::new().inspect_err(|e| tracing::warn!("service: {e:#}")).ok();
            match spawn_in_session(session, &dir, pipe.as_ref().map(|p| p.name.as_str()), quit.as_ref().map(|q| q.name.as_str())) {
                Ok((p, id)) => child = Some((p, session, pipe.map(|pipe| pipe.serve(id, crate::sas::win::press)), quit)),
                Err(e) => tracing::warn!("service: can't start the host in session {session}: {e:#}"),
            }
        }
        if let Some((p, _, _, quit)) = child.take() {
            let stopping = status(ServiceState::StopPending, ServiceControlAccept::empty());
            let _ = h.set_service_status(ServiceStatus { wait_hint: Duration::from_secs(15), ..stopping });
            end(p, quit);
        }
        h.set_service_status(status(ServiceState::Stopped, ServiceControlAccept::empty()))?;
        Ok(())
    }

    /// Ends the host it started. Asked first, so that what its sessions owe the
    /// computer is done ("Lock the computer when the session ends"), and made to
    /// if it doesn't.
    fn end(p: HANDLE, quit: Option<Quit>) {
        let asked = quit.as_ref().is_some_and(Quit::ask);
        unsafe {
            if !asked || WaitForSingleObject(p, 10_000) == WAIT_TIMEOUT {
                let _ = TerminateProcess(p, 0);
            }
            let _ = CloseHandle(p);
        }
    }

    /// Where the host is told by what name to hear that it is to quit.
    const QUIT_VAR: &str = "ORBITDESK_QUIT_EVENT";

    /// How the service asks the host it started in another session to quit: an
    /// event that only it and administrators can set, by a name told to that
    /// host alone. Not a file, as the host's settings folder is the account's.
    struct Quit {
        event: HANDLE,
        name: String,
    }

    impl Quit {
        fn new() -> Result<Quit> {
            let name = format!(r"Global\orbitdesk-quit-{:032x}", rand::random::<u128>());
            let event = unsafe { CreateEventW(None, true, false, &HSTRING::from(name.as_str())) }?;
            Ok(Quit { event, name })
        }

        /// False when it couldn't be said.
        fn ask(&self) -> bool {
            unsafe { SetEvent(self.event) }.is_ok()
        }
    }

    impl Drop for Quit {
        fn drop(&mut self) {
            unsafe {
                let _ = CloseHandle(self.event);
            }
        }
    }

    /// Whether the service that started this process asks it to quit.
    pub fn quit_asked() -> bool {
        std::env::var(QUIT_VAR).is_ok_and(|name| is_set(&name))
    }

    fn is_set(name: &str) -> bool {
        unsafe {
            let Ok(event) = OpenEventW(SYNCHRONIZATION_SYNCHRONIZE, false, &HSTRING::from(name)) else { return false };
            let set = WaitForSingleObject(event, 0) == WAIT_OBJECT_0;
            let _ = CloseHandle(event);
            set
        }
    }

    #[cfg(test)]
    mod quit_tests {
        use super::*;

        #[test]
        fn waiting_ends_when_it_is_so_or_at_the_limit() {
            let mut looked = 0;
            assert!(wait_for(Duration::from_secs(5), Duration::from_millis(1), || {
                looked += 1;
                looked == 3
            }));
            assert_eq!(looked, 3);
            let since = std::time::Instant::now();
            assert!(!wait_for(Duration::from_millis(50), Duration::from_millis(5), || false));
            assert!(since.elapsed() >= Duration::from_millis(50));
        }

        /// Only asks about services, as anybody may.
        #[test]
        fn a_service_that_is_not_there_is_gone() {
            let m = manager(false).unwrap();
            let none = format!("orbitdesk-none-{}", std::process::id());
            assert!(gone(&m, &none) && !going(&none));
            assert!(!gone(&m, "EventLog") && !going("EventLog"));
            let e = |code| windows_service::Error::Winapi(std::io::Error::from_raw_os_error(code));
            assert!(says(&e(MARKED_FOR_DELETE), MARKED_FOR_DELETE) && !says(&e(5), MARKED_FOR_DELETE));
        }

        #[test]
        fn the_ending_of_the_elevated_half_says_what_happened() {
            let said = |code| super::super::elevated_outcome(code).err().map(|e| e.to_string()).unwrap_or_default();
            assert_eq!(said(Some(0)), "");
            assert!(said(Some(super::super::STILL_THERE)).contains("has not removed"));
            assert!(said(Some(super::super::LEFT_READABLE)).contains("other accounts can read"));
            for code in [Some(1), None] {
                assert!(said(code).contains("cancelled or failed"));
            }
        }

        #[test]
        fn the_host_hears_when_it_is_asked_to_quit() {
            let quit = Quit::new().unwrap();
            assert!(!is_set(&quit.name), "nobody asked yet");
            assert!(quit.ask());
            assert!(is_set(&quit.name));
            let name = quit.name.clone();
            drop(quit);
            assert!(!is_set(&name), "gone with the service's handle");
        }
    }

    fn wide(s: &std::ffi::OsStr) -> Vec<u16> {
        s.encode_wide().chain(std::iter::once(0)).collect()
    }

    /// Starts the host in `session`: its process and that one's ID. `sas` is
    /// the pipe it may ask for Ctrl+Alt+Del on.
    fn spawn_in_session(session: u32, dir: &Path, sas: Option<&str>, quit: Option<&str>) -> Result<(HANDLE, u32)> {
        let exe = exe()?;
        let exe_w = wide(exe.as_os_str());
        let mut cmd = wide(OsString::from(format!("\"{}\" host --service", exe.display())).as_os_str());
        let mut desktop = wide(OsString::from("winsta0\\default").as_os_str());
        // This process's environment, plus the settings folder and the pipe.
        let mut env: Vec<u16> = Vec::new();
        for (k, v) in std::env::vars_os() {
            if k.eq_ignore_ascii_case("ORBITDESK_CONFIG_DIR") || k.eq_ignore_ascii_case(crate::sas::VAR) || k.eq_ignore_ascii_case(QUIT_VAR) {
                continue;
            }
            let mut kv = k.clone();
            kv.push("=");
            kv.push(&v);
            env.extend(kv.encode_wide());
            env.push(0);
        }
        let mut kv = OsString::from("ORBITDESK_CONFIG_DIR=");
        kv.push(dir.as_os_str());
        env.extend(kv.encode_wide());
        env.push(0);
        if let Some(pipe) = sas {
            env.extend(OsString::from(format!("{}={pipe}", crate::sas::VAR)).encode_wide());
            env.push(0);
        }
        if let Some(name) = quit {
            env.extend(OsString::from(format!("{QUIT_VAR}={name}")).encode_wide());
            env.push(0);
        }
        env.push(0);
        unsafe {
            let mut tok = HANDLE::default();
            OpenProcessToken(GetCurrentProcess(), TOKEN_ALL_ACCESS, &mut tok)?;
            let mut dup = HANDLE::default();
            let r = DuplicateTokenEx(tok, TOKEN_ALL_ACCESS, None, SecurityImpersonation, TokenPrimary, &mut dup);
            let _ = CloseHandle(tok);
            r?;
            let r = (|| -> Result<(HANDLE, u32)> {
                SetTokenInformation(dup, TokenSessionId, &session as *const u32 as *const _, 4)?;
                let si = STARTUPINFOW { cb: std::mem::size_of::<STARTUPINFOW>() as u32, lpDesktop: PWSTR(desktop.as_mut_ptr()), ..Default::default() };
                let mut pi = PROCESS_INFORMATION::default();
                CreateProcessAsUserW(
                    Some(dup),
                    PCWSTR(exe_w.as_ptr()),
                    Some(PWSTR(cmd.as_mut_ptr())),
                    None,
                    None,
                    false,
                    CREATE_UNICODE_ENVIRONMENT | CREATE_NO_WINDOW,
                    Some(env.as_ptr() as *const _),
                    PCWSTR::null(),
                    &si,
                    &mut pi,
                )?;
                let _ = CloseHandle(pi.hThread);
                Ok((pi.hProcess, pi.dwProcessId))
            })();
            let _ = CloseHandle(dup);
            r
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notices_that_the_app_was_removed_or_replaced() {
        let t = Instant::now();
        let at = |s: u64| t + Duration::from_secs(s);
        let mut own = OwnFile::new(1);
        assert_eq!(own.look(Some(1), at(0)), Own::Same);
        // Gone and back again: a copy in progress, say.
        assert_eq!(own.look(None, at(1)), Own::Same);
        assert_eq!(own.look(None, at(20)), Own::Same);
        assert_eq!(own.look(Some(1), at(21)), Own::Same);
        assert_eq!(own.look(None, at(40)), Own::Same);
        assert_eq!(own.look(None, at(70)), Own::Removed);
        // Another file that still changes, then stays.
        assert_eq!(own.look(Some(2), at(80)), Own::Same);
        assert_eq!(own.look(Some(3), at(85)), Own::Same);
        assert_eq!(own.look(Some(3), at(94)), Own::Same);
        assert_eq!(own.look(Some(3), at(95)), Own::Replaced);
    }

    #[cfg(windows)]
    #[test]
    fn the_ctrl_alt_del_setting_goes_back_as_it_was() {
        use super::win::{sas_after, sas_to_keep};
        // Set up on a computer without the setting, then removed.
        assert_eq!(sas_after(Some(sas_to_keep(false, None)), Some(3)), Some(None));
        // Somebody's own setting comes back.
        assert_eq!(sas_after(Some(sas_to_keep(false, Some(1))), Some(3)), Some(Some(1)));
        assert_eq!(sas_after(Some(sas_to_keep(false, Some(3))), Some(3)), Some(Some(3)));
        // Left by a version that kept nothing.
        assert_eq!(sas_after(Some(sas_to_keep(true, Some(3))), Some(3)), Some(None));
        assert_eq!(sas_after(None, Some(3)), Some(None));
        assert_eq!(sas_after(None, Some(1)), None);
    }

    #[cfg(windows)]
    #[test]
    fn a_service_keeps_the_settings_it_has() {
        use super::win::{command_line, named_settings, of_command};
        use std::{ffi::OsStr, path::Path};
        let (exe, dir) = (Path::new(r"\\?\C:\Users\A B\AppData\Local\Programs\Orbitdesk\orbitdesk.exe"), Path::new(r"C:\Users\A B\AppData\Roaming\orbitdesk"));
        let as_printed = command_line(exe, dir);
        assert_eq!(of_command(OsStr::new(&as_printed)), (exe.to_path_buf(), Some(dir.to_path_buf())));
        // What the MSI runs after an upgrade: the old command line as its
        // registry search reads it, after `service install`.
        let old = format!(r"orbitdesk.exe service install #%{as_printed}");
        assert_eq!(of_command(OsStr::new(&old)).1, Some(dir.to_path_buf()));
        // As the system writes one whose paths have no spaces.
        let bare = r"C:\Apps\orbitdesk.exe service run --config-dir C:\Settings";
        assert_eq!(of_command(OsStr::new(bare)), (PathBuf::from(r"C:\Apps\orbitdesk.exe"), Some(PathBuf::from(r"C:\Settings"))));

        let there = Some(PathBuf::from(r"C:\Its own"));
        let given = Path::new(r"C:\Given");
        assert_eq!(named_settings(Some(r"C:\Said".into()), there.clone(), Some(given)), Some(r"C:\Said".into()));
        assert_eq!(named_settings(None, there, Some(given)), Some(r"C:\Its own".into()));
        assert_eq!(named_settings(None, None, Some(given)), Some(given.into()));
        assert_eq!(named_settings(None, None, None), None);
    }

    /// The line is read by PowerShell itself, with its Start-Process stood in
    /// for (and no `-Verb RunAs` left, should that ever fail), and what it
    /// would hand on is taken apart as the program started would.
    #[cfg(windows)]
    #[test]
    fn the_administrators_half_is_told_whose_settings() {
        use std::{ffi::OsStr, path::Path};
        let read = |exe: &str, folder: &str| {
            let line = super::elevation(Path::new(exe), "install", Path::new(folder));
            let quiet = line.replace(" -Verb RunAs", "");
            assert_ne!(line, quiet);
            let stand_in = "function Start-Process($FilePath, $ArgumentList, $WindowStyle, [switch]$Wait, [switch]$PassThru) { \
                [Console]::Out.Write((([int[]][char[]]\"$FilePath|$ArgumentList\") -join ',')); [pscustomobject]@{ ExitCode = 0 } }; ";
            let said = crate::actions::powershell().args(["-NoProfile", "-NonInteractive", "-Command", &format!("{stand_in}{quiet}")]).output().unwrap();
            assert!(said.status.success(), "{}", String::from_utf8_lossy(&said.stderr));
            let units: Vec<u16> = String::from_utf8_lossy(&said.stdout).trim().split(',').map(|n| n.parse().unwrap()).collect();
            let said = String::from_utf16(&units).unwrap();
            let (program, arguments) = said.split_once('|').unwrap();
            assert_eq!(program, exe);
            super::win::of_command(OsStr::new(&format!("orbitdesk.exe {arguments}"))).1
        };
        let exe = r"C:\Users\O'Neil\Not There\orbitdesk.exe";
        for folder in [r"C:\Users\A B\AppData\Roaming\orbitdesk", r"C:\Users\O'Neil\AppData\Roaming\orbitdesk", "C:\\Users\\O\u{2019}Neil; $x\\orbitdesk", r"D:\"] {
            assert_eq!(read(exe, folder), Some(PathBuf::from(folder)), "{folder}");
        }
        assert!(!super::elevation(Path::new(exe), "uninstall", Path::new(r"C:\Settings")).contains("--config-dir"));
    }

    #[test]
    fn unit_and_plist() {
        let exe = std::path::Path::new("/opt/Orbitdesk app/orbitdesk");
        let u = systemd_unit(exe, None, None);
        assert!(u.contains("ExecStart=\"/opt/Orbitdesk app/orbitdesk\" host --service\n"));
        assert!(u.contains("WantedBy=default.target") && !u.contains("User="));
        let su = SystemUser { name: "ann".into(), home: "/home/ann".into(), display: ":0".into() };
        let s = systemd_unit(exe, Some(std::path::Path::new("/srv/te%ther")), Some(&su));
        assert!(s.contains("User=ann\n") && s.contains("Environment=\"XAUTHORITY=/home/ann/.Xauthority\"") && s.contains("XDG_RUNTIME_DIR=/run/user/%U") && s.contains("WantedBy=graphical.target"));
        assert!(s.contains("Environment=\"ORBITDESK_CONFIG_DIR=/srv/te%%ther\""), "% is escaped for systemd");
        let p = launchd_plist(std::path::Path::new("/Applications/A&B.app/Contents/MacOS/orbitdesk"), None, std::path::Path::new("/tmp/logs"));
        assert!(p.contains("<string>/Applications/A&amp;B.app/Contents/MacOS/orbitdesk</string>"));
        assert!(p.contains("<string>app.orbitdesk.host</string>") && p.contains("<key>KeepAlive</key>"));
        // Kept for checking with plutil / plistlib outside the test.
        let _ = std::fs::write(std::env::temp_dir().join("orbitdesk-test.plist"), launchd_plist(std::path::Path::new("/Applications/Orbitdesk.app/Contents/MacOS/orbitdesk"), Some(std::path::Path::new("/tmp/a b")), std::path::Path::new("/Users/x/Library/Logs/Orbitdesk")));
    }
}

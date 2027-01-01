//! Orbitdesk's Windows installer, in Rust.
//!
//! Built with the app inside it (`cargo xtask windows-installer`), it shows a
//! small window: install just for you (no administrator needed, in
//! `%LOCALAPPDATA%\Programs\Orbitdesk`) or for everyone (`Program Files\Orbitdesk`,
//! asks for administrator), an optional desktop shortcut, and, for everyone,
//! the Windows service for unattended access. It adds a Start menu shortcut
//! and an uninstaller listed in Settings › Apps. Upgrading over an earlier
//! version keeps your settings and restarts the service if it was running.
//!
//! Built without the app inside, it's that uninstaller (`uninstall.exe` in
//! the install folder).
//!
//! From the command line (all optional, any order, any case):
//!
//! ```text
//! orbitdesk-<version>-windows-x86_64-setup.exe [/S] [/ALLUSERS] [/DESKTOP] [/SERVICE] [/NORUN] [/TRAY] [/D=folder]
//! uninstall.exe [/S]
//! ```
//!
//! `/S` installs or removes without any window (exit code 0 when it worked),
//! `/ALLUSERS` installs for everyone (run it as administrator), `/SERVICE`
//! also installs the service (implies `/ALLUSERS`), `/DESKTOP` adds the
//! desktop shortcut and `/D=` picks another folder: without it, an upgrade goes
//! where Orbitdesk is installed already. Orbitdesk opens when the
//! install is done, also after `/S` and also when it failed (what was there runs
//! again), unless `/NORUN` says not to; `/TRAY` opens it in the tray, which is
//! what the app asks for when it updates itself from there.
//!
//! The app of a copy installed for one person asks its uninstaller to move it
//! for everyone (`/TOEVERYONE`), where a service may run from. A copy that is
//! for everyone already is asked the same to set its service up again.
//!
//! What an install for everyone puts on the computer is the administrators',
//! also when the program that ran it would have owned it itself (`rights`).

#![cfg_attr(windows, windows_subsystem = "windows")]

use std::path::PathBuf;

#[cfg(windows)]
mod ops;
#[cfg(windows)]
mod rights;
#[cfg(windows)]
mod ui;

/// The app and the uninstaller, compressed by build.rs (empty in the
/// uninstaller itself).
#[cfg_attr(not(windows), allow(dead_code))]
const APP: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/app.z"));
#[cfg_attr(not(windows), allow(dead_code))]
const UNINSTALLER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/uninstall.z"));
/// Whether this build is the installer (it has the app inside).
pub const IS_INSTALLER: bool = cfg!(payload);
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
#[cfg_attr(not(windows), allow(dead_code))]
const LICENSE: &str = include_str!("../../../LICENSE");
/// Of the font inside the app, installed beside it.
const FONT_LICENSE: &str = include_str!("../../orbitdesk/assets/fonts/bevietnampro/OFL.txt");

/// The app's name, and its settings file for a custom client: from a
/// `orbitdesk.cfg` next to this program (the installer's, or the installed
/// uninstaller's).
pub struct Brand {
    pub name: String,
    pub cfg: Option<String>,
}

impl Brand {
    pub fn read(dir: Option<&std::path::Path>) -> Result<Brand, String> {
        let plain = Brand { name: "Orbitdesk".into(), cfg: None };
        let Some(text) = dir.and_then(|d| std::fs::read_to_string(d.join("orbitdesk.cfg")).ok()) else {
            return Ok(plain);
        };
        let (cfg, _) = orbitdesk_proto::config::SignedProvision::open(&text).map_err(|e| format!("The orbitdesk.cfg next to the installer isn't a Orbitdesk settings file from a server ({e})."))?;
        let name = cfg.app_name.as_deref().map(clean_name).filter(|n| !n.is_empty()).unwrap_or(plain.name);
        Ok(Brand { name, cfg: Some(text) })
    }

    /// Its entry in Settings › Apps (a custom client's sits beside Orbitdesk's).
    pub fn key(&self) -> String {
        if self.cfg.is_none() {
            return "Orbitdesk".into();
        }
        let s: String = self.name.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect();
        let s = s.split('-').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("-");
        format!("Orbitdesk-{}", if s.is_empty() { "custom" } else { &s })
    }
}

/// A name usable for a folder and a shortcut.
pub fn clean_name(name: &str) -> String {
    let s: String = name.chars().filter(|c| !c.is_control() && !"\\/:*?\"<>|".contains(*c)).collect();
    s.trim().trim_end_matches('.').trim().chars().take(60).collect()
}

/// This program's brand, read once.
#[cfg(windows)]
pub fn brand() -> &'static Brand {
    static B: std::sync::OnceLock<Brand> = std::sync::OnceLock::new();
    B.get_or_init(|| {
        let dir = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf()));
        Brand::read(dir.as_deref()).unwrap_or_else(|e| {
            ui::message(&e, true);
            std::process::exit(2)
        })
    })
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Install {
    pub all_users: bool,
    pub desktop: bool,
    pub service: bool,
    pub dir: Option<PathBuf>,
    pub silent: bool,
    /// Open Orbitdesk when the install is done.
    pub open: bool,
    /// ... in the tray, without its window.
    pub tray: bool,
    /// Set on the copy started as administrator: write any error to this
    /// file for the window that started it.
    pub result: Option<PathBuf>,
    /// The settings for a service that isn't there yet.
    pub config: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Install(Install),
    Uninstall {
        silent: bool,
        /// As for [`Install::result`].
        result: Option<PathBuf>,
    },
    /// A copy installed for one person moves to an install for everyone, with
    /// the service.
    Move {
        /// The half that runs as administrator.
        promote: bool,
        /// As for [`Install::config`], [`Install::desktop`] and
        /// [`Install::result`].
        config: Option<PathBuf>,
        desktop: bool,
        result: Option<PathBuf>,
    },
}

/// Reads the command line (without the program name).
pub fn parse(args: &[String], installer: bool) -> Result<Action, String> {
    let mut install = Install { open: true, ..Install::default() };
    let mut uninstall = !installer;
    // `Some(true)` for the administrator's half.
    let mut moving = None;
    for arg in args {
        let upper = arg.to_ascii_uppercase();
        let value = |prefix: &str| (upper.starts_with(prefix)).then(|| arg[prefix.len()..].trim_matches('"').to_string());
        match upper.as_str() {
            "/S" | "/SILENT" | "/VERYSILENT" | "/QUIET" => install.silent = true,
            "/ALLUSERS" => install.all_users = true,
            "/CURRENTUSER" => install.all_users = false,
            "/DESKTOP" => install.desktop = true,
            "/SERVICE" => {
                install.service = true;
                install.all_users = true;
            }
            "/NORUN" => install.open = false,
            "/TRAY" => install.tray = true,
            "/UNINSTALL" => uninstall = true,
            "/TOEVERYONE" if !installer => moving = Some(false),
            "/PROMOTE" if !installer => moving = Some(true),
            _ => {
                if let Some(d) = value("/D=") {
                    install.dir = Some(PathBuf::from(d));
                } else if let Some(r) = value("/RESULT=") {
                    install.result = Some(PathBuf::from(r));
                } else if let Some(c) = value("/CONFIG=") {
                    install.config = Some(PathBuf::from(c));
                } else {
                    return Err(format!("Unknown option: {arg}\n\n{USAGE}"));
                }
            }
        }
    }
    if let Some(promote) = moving {
        return Ok(Action::Move { promote, config: install.config, desktop: install.desktop, result: install.result });
    }
    if uninstall {
        return Ok(Action::Uninstall { silent: install.silent, result: install.result });
    }
    if install.dir.as_ref().is_some_and(|d| !d.is_absolute() && !d.to_string_lossy().contains(':')) {
        return Err(format!("The folder after /D= has to be a full path, like /D=C:\\Apps\\Orbitdesk\n\n{USAGE}"));
    }
    Ok(Action::Install(install))
}

pub const USAGE: &str = "setup.exe [/S] [/ALLUSERS] [/DESKTOP] [/SERVICE] [/NORUN] [/TRAY] [/D=folder]\nuninstall.exe [/S]";

/// Whether a silent install opens Orbitdesk itself. The copy started as
/// administrator leaves that to the window that started it.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn opens_after(i: &Install) -> bool {
    i.open && i.result.is_none()
}

/// The command line for the copy started as administrator.
pub fn elevated_args(i: &Install, result: &std::path::Path, installer: bool) -> String {
    let mut a = vec!["/S".to_string()];
    if installer {
        a.push("/ALLUSERS".into());
    }
    if i.desktop {
        a.push("/DESKTOP".into());
    }
    if i.service {
        a.push("/SERVICE".into());
    }
    if let Some(d) = &i.dir {
        a.push(quote(&format!("/D={}", d.display())));
    }
    a.push(quote(&format!("/RESULT={}", result.display())));
    a.join(" ")
}

/// The command line for the administrator's half of a move.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn promote_args(config: Option<&std::path::Path>, desktop: bool, result: &std::path::Path) -> String {
    let mut a = vec!["/PROMOTE".to_string()];
    if desktop {
        a.push("/DESKTOP".into());
    }
    if let Some(c) = config {
        a.push(quote(&format!("/CONFIG={}", c.display())));
    }
    a.push(quote(&format!("/RESULT={}", result.display())));
    a.join(" ")
}

/// Quotes one Windows command-line argument when it has spaces.
pub fn quote(arg: &str) -> String {
    if arg.contains([' ', '\t']) {
        format!("\"{arg}\"")
    } else {
        arg.to_string()
    }
}

#[cfg_attr(not(windows), allow(dead_code))]
fn inflate(data: &[u8]) -> Result<Vec<u8>, String> {
    miniz_oxide::inflate::decompress_to_vec(data).map_err(|e| format!("the installer is damaged ({e:?}); download it again"))
}

#[cfg(windows)]
fn main() {
    // Libraries come from the system folder alone: this may run as
    // administrator from a folder of downloads, where anything can lie.
    unsafe {
        use windows::Win32::System::LibraryLoader::{SetDefaultDllDirectories, LOAD_LIBRARY_SEARCH_SYSTEM32};
        let _ = SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32);
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = match parse(&args, IS_INSTALLER) {
        Ok(Action::Install(i)) if i.silent => {
            let done = ops::install(&i);
            // Also after a failure: the app quit for its update, and the one
            // that was there should be running again rather than none.
            if opens_after(&i) {
                ops::open(&i);
            }
            match done {
                Ok(()) => 0,
                Err(e) => ops::report(i.result.as_deref(), &e),
            }
        }
        Ok(Action::Install(i)) => ui::run(i),
        Ok(Action::Uninstall { silent, result }) => ops::uninstall_main(silent, result),
        Ok(Action::Move { promote: true, config, desktop, result }) => match ops::promote(config, desktop) {
            Ok(()) => 0,
            Err(e) => ops::report(result.as_deref(), &e),
        },
        Ok(Action::Move { config, result, .. }) => ops::move_to_everyone(config, result.as_deref()),
        Err(e) => {
            ui::message(&e, true);
            2
        }
    };
    std::process::exit(code);
}

#[cfg(not(windows))]
fn main() {
    eprintln!("orbitdesk-setup is the Windows installer; build it for Windows with `cargo xtask windows-installer`.");
    std::process::exit(1);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn reads_the_command_line() {
        let Ok(Action::Install(i)) = parse(&args(&["/s", "/Service", "/D=C:\\Apps\\Orbitdesk"]), true) else { panic!() };
        assert!(i.silent && i.service && i.all_users && i.open && !i.desktop);
        assert_eq!(i.dir, Some(PathBuf::from("C:\\Apps\\Orbitdesk")));
        assert!(matches!(parse(&args(&[]), false), Ok(Action::Uninstall { silent: false, .. })));
        assert!(matches!(parse(&args(&["/S"]), false), Ok(Action::Uninstall { silent: true, .. })));
        assert!(parse(&args(&["/what"]), true).is_err());
        assert!(parse(&args(&["/D=relative"]), true).is_err());
    }

    #[test]
    fn passes_choices_to_the_administrator_copy() {
        let i = Install { all_users: true, desktop: true, dir: Some("C:\\My Apps\\Orbitdesk".into()), ..Install::default() };
        let line = elevated_args(&i, std::path::Path::new("C:\\Temp\\r.txt"), true);
        assert_eq!(line, "/S /ALLUSERS /DESKTOP \"/D=C:\\My Apps\\Orbitdesk\" /RESULT=C:\\Temp\\r.txt");
        let parsed: Vec<String> = vec!["/S".into(), "/ALLUSERS".into(), "/DESKTOP".into(), "/D=C:\\My Apps\\Orbitdesk".into()];
        let Ok(Action::Install(back)) = parse(&parsed, true) else { panic!() };
        assert_eq!(back.dir, i.dir);
    }

    #[test]
    fn only_the_uninstaller_moves_a_copy_for_everyone() {
        let asked = args(&["/TOEVERYONE", "/CONFIG=C:\\Users\\A B\\orbitdesk", "/RESULT=C:\\Temp\\r.txt"]);
        let config = Some(PathBuf::from("C:\\Users\\A B\\orbitdesk"));
        let result = Some(PathBuf::from("C:\\Temp\\r.txt"));
        assert_eq!(parse(&asked, false), Ok(Action::Move { promote: false, config: config.clone(), desktop: false, result: result.clone() }));
        assert!(parse(&asked, true).is_err());
        // And what it hands its administrator's half.
        let line = promote_args(config.as_deref(), true, result.as_deref().unwrap());
        assert_eq!(line, "/PROMOTE /DESKTOP \"/CONFIG=C:\\Users\\A B\\orbitdesk\" /RESULT=C:\\Temp\\r.txt");
        let half = args(&["/PROMOTE", "/DESKTOP", "/CONFIG=C:\\Users\\A B\\orbitdesk", "/RESULT=C:\\Temp\\r.txt"]);
        assert_eq!(parse(&half, false), Ok(Action::Move { promote: true, config, desktop: true, result }));
    }

    #[test]
    fn opens_once_after_a_silent_install() {
        // What 0.1.2 and later start a new installer with.
        for line in [&["/S"][..], &["/S", "/ALLUSERS"]] {
            let Ok(Action::Install(i)) = parse(&args(line), true) else { panic!() };
            assert!(i.silent && opens_after(&i) && !i.tray);
        }
        let Ok(Action::Install(i)) = parse(&args(&["/S", "/TRAY"]), true) else { panic!() };
        assert!(opens_after(&i) && i.tray);
        let Ok(Action::Install(i)) = parse(&args(&["/S", "/NORUN"]), true) else { panic!() };
        assert!(!opens_after(&i));
        // The administrator copy an install window starts.
        let line = elevated_args(&Install { open: true, ..Install::default() }, std::path::Path::new("C:\\r.txt"), true);
        let Ok(Action::Install(i)) = parse(&line.split(' ').map(String::from).collect::<Vec<_>>(), true) else { panic!() };
        assert!(!opens_after(&i));
    }

    #[test]
    fn names_custom_clients() {
        assert_eq!(clean_name(" Acme: \"Remote\"/Help. "), "Acme RemoteHelp");
        let plain = Brand { name: "Orbitdesk".into(), cfg: None };
        assert_eq!(plain.key(), "Orbitdesk");
        let custom = Brand { name: "Acme Remote".into(), cfg: Some(String::new()) };
        assert_eq!(custom.key(), "Orbitdesk-acme-remote");
        let dir = std::env::temp_dir().join(format!("orbitdesk-setup-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(Brand::read(Some(&dir)).unwrap().name, "Orbitdesk");
        std::fs::write(dir.join("orbitdesk.cfg"), "not signed").unwrap();
        assert!(Brand::read(Some(&dir)).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn inflates_what_build_rs_deflates() {
        let data = b"orbitdesk orbitdesk orbitdesk".repeat(100);
        let z = miniz_oxide::deflate::compress_to_vec(&data, 9);
        assert_eq!(inflate(&z).unwrap(), data);
        assert!(inflate(b"not deflate data at all").is_err());
    }
}

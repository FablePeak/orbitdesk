//! Lock, restart, log out and Ctrl+Alt+Del, asked for by the controller.
//!
//! `ORBITDESK_TEST_NO_REBOOT=1` makes restart and log out only log what they
//! would do, for tests.

use anyhow::{anyhow, bail, Result};
use std::sync::atomic::{AtomicBool, Ordering};
use orbitdesk_proto::msg::RemoteAction;
use tracing::info;

/// Set when this process was started by the system service (`host --service`).
pub static AS_SERVICE: AtomicBool = AtomicBool::new(false);

/// A test never restarts the computer it runs on, whatever its environment says.
fn stubbed() -> bool {
    cfg!(test) || std::env::var("ORBITDESK_TEST_NO_REBOOT").is_ok_and(|v| v == "1")
}

pub fn name(a: RemoteAction) -> &'static str {
    match a {
        RemoteAction::CtrlAltDel => "ctrl_alt_del",
        RemoteAction::LockScreen => "lock",
        RemoteAction::Restart => "restart",
        RemoteAction::PrivacyOn => "privacy_on",
        RemoteAction::PrivacyOff => "privacy_off",
        RemoteAction::SwitchSides => "switch_sides",
        RemoteAction::BlockInputOn => "block_input_on",
        RemoteAction::BlockInputOff => "block_input_off",
        RemoteAction::Elevate => "elevate",
    }
}

/// What the host should do with Ctrl+Alt+Del: the real secure attention
/// sequence (Windows service), or the key combination typed like any other.
pub fn ctrl_alt_del_is_sas() -> bool {
    cfg!(windows) && AS_SERVICE.load(Ordering::Relaxed)
}

/// Run an action. Blocking; call it off the async loop.
pub fn run(a: RemoteAction) -> Result<()> {
    match a {
        RemoteAction::LockScreen => lock_screen(),
        RemoteAction::Restart => {
            if stubbed() {
                info!("ORBITDESK_TEST_NO_REBOOT: would restart this computer now");
                return Ok(());
            }
            restart()
        }
        RemoteAction::CtrlAltDel => ctrl_alt_del(),
        RemoteAction::Elevate => elevate(),
        RemoteAction::PrivacyOn | RemoteAction::PrivacyOff | RemoteAction::SwitchSides | RemoteAction::BlockInputOn | RemoteAction::BlockInputOff => bail!("not an action"),
    }
}

/// A program that comes with Windows, by its full path: by its bare name it
/// is looked for in this program's own folder first, and what lies there would
/// run with our rights. `name` is taken from the system folder.
#[cfg(windows)]
pub fn system_program(name: &str) -> std::path::PathBuf {
    use std::os::windows::ffi::OsStringExt;
    let mut folder = [0u16; 260];
    let len = unsafe { windows::Win32::System::SystemInformation::GetSystemDirectoryW(Some(&mut folder)) } as usize;
    let folder = match folder.get(..len) {
        Some(found) if !found.is_empty() => std::ffi::OsString::from_wide(found).into(),
        _ => std::path::PathBuf::from(r"C:\Windows\System32"),
    };
    folder.join(name)
}

/// Elsewhere what is installed is found by name.
#[cfg(not(windows))]
pub fn system_program(name: &str) -> std::path::PathBuf {
    name.into()
}

/// Windows PowerShell, from the system folder.
#[cfg(windows)]
pub fn powershell() -> std::process::Command {
    std::process::Command::new(system_program(r"WindowsPowerShell\v1.0\powershell.exe"))
}

#[cfg_attr(windows, allow(dead_code))]
fn cmd(prog: &str, args: &[&str]) -> Result<()> {
    let out = std::process::Command::new(prog).args(args).output().map_err(|e| anyhow!("{prog}: {e}"))?;
    if out.status.success() {
        return Ok(());
    }
    let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
    bail!("{prog} {}: {}", args.join(" "), if err.is_empty() { out.status.to_string() } else { err })
}

#[cfg(target_os = "linux")]
fn lock() -> Result<()> {
    // This process's session, or else the one in front: a system unit has none.
    let session = std::env::var("XDG_SESSION_ID")
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| loginctl(&["show-seat", "seat0", "-p", "ActiveSession", "--value"]));
    let mut own = vec!["lock-session"];
    own.extend(session.as_deref());
    // The session's own lock first, then what desktops offer.
    let ways = [("loginctl", own), ("xdg-screensaver", vec!["lock"]), ("dm-tool", vec!["lock"]), ("loginctl", vec![LOCK_EVERYONE])];
    // What the locker says of itself, if it does.
    let hint = || match loginctl(&["show-session", session.as_deref()?, "-p", "LockedHint", "--value"])?.as_str() {
        "yes" => Some(true),
        "no" => Some(false),
        _ => None,
    };
    lock_by(&ways, cmd, hint, std::time::Duration::from_secs(3))
}

/// What `loginctl` answers, if it does.
#[cfg(target_os = "linux")]
fn loginctl(args: &[&str]) -> Option<String> {
    let out = std::process::Command::new("loginctl").args(args).output().ok()?;
    let said = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (out.status.success() && !said.is_empty()).then_some(said)
}

/// Locks every session of the computer: for one that can't be asked by itself.
#[cfg(any(target_os = "linux", test))]
const LOCK_EVERYONE: &str = "lock-sessions";

/// Each way of locking in turn, until the session says it is locked. A command
/// that ends well only asked: where no locker listens, nothing locks. And not
/// every locker says so, which is why neither is claimed then.
#[cfg(any(target_os = "linux", test))]
fn lock_by(
    ways: &[(&str, Vec<&str>)],
    ask: impl Fn(&str, &[&str]) -> Result<()>,
    locked: impl Fn() -> Option<bool>,
    within: std::time::Duration,
) -> Result<()> {
    let mut asked = false;
    let mut first = None;
    for (program, args) in ways {
        if asked && args.contains(&LOCK_EVERYONE) {
            continue;
        }
        if let Err(e) = ask(program, args) {
            first.get_or_insert(e);
            continue;
        }
        asked = true;
        let until = std::time::Instant::now() + within;
        loop {
            match locked() {
                Some(true) => {
                    info!("locked the screen with {program}");
                    return Ok(());
                }
                Some(false) if std::time::Instant::now() < until => std::thread::sleep(std::time::Duration::from_millis(100)),
                _ => break,
            }
        }
    }
    if asked {
        bail!("the computer was asked to lock but doesn't say whether it did");
    }
    Err(anyhow!("can't lock the screen ({})", first.map(|e| e.to_string()).unwrap_or_default()))
}

#[cfg(target_os = "linux")]
fn restart() -> Result<()> {
    info!("restarting this computer (asked by the controller)");
    cmd("systemctl", &["reboot"])
}

#[cfg(target_os = "linux")]
fn ctrl_alt_del() -> Result<()> {
    Ok(())
}

#[cfg(target_os = "macos")]
fn lock() -> Result<()> {
    if !mac::lock_at_once() {
        // Control+Command+Q, the system's own lock shortcut.
        cmd("osascript", &["-e", "tell application \"System Events\" to keystroke \"q\" using {control down, command down}"])?;
    }
    // Asked isn't locked: on macOS 26 the shortcut does nothing from here.
    until_locked(mac::screen_locked, std::time::Duration::from_secs(3))
}

/// A test never locks the computer it runs on.
fn lock_screen() -> Result<()> {
    if cfg!(test) {
        return Ok(());
    }
    lock()
}

/// Done only once the screen is locked. Where the session can't be read at all, the asking has to do.
#[cfg(any(windows, target_os = "macos", test))]
fn until_locked(locked: impl Fn() -> Option<bool>, within: std::time::Duration) -> Result<()> {
    let until = std::time::Instant::now() + within;
    while locked() == Some(false) {
        if std::time::Instant::now() >= until {
            bail!("the screen didn't lock");
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    Ok(())
}

#[cfg(target_os = "macos")]
mod mac {
    use std::ffi::{c_char, c_void};

    type Ref = *const c_void;
    const UTF8: u32 = 0x0800_0100; // kCFStringEncodingUTF8

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGSessionCopyCurrentDictionary() -> Ref;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        static kCFBooleanFalse: Ref;
        fn CFStringCreateWithCString(allocator: Ref, text: *const c_char, encoding: u32) -> Ref;
        fn CFDictionaryGetValue(dictionary: Ref, key: Ref) -> Ref;
        fn CFRelease(object: Ref);
    }

    /// Locks as the Apple menu's Lock Screen does. Apple doesn't publish that call, so it
    /// is looked up when wanted; false where it isn't there. It asks nobody's permission.
    pub fn lock_at_once() -> bool {
        let login = c"/System/Library/PrivateFrameworks/login.framework/Versions/Current/login";
        let library = unsafe { libc::dlopen(login.as_ptr(), libc::RTLD_NOW) };
        if library.is_null() {
            return false;
        }
        let found = unsafe { libc::dlsym(library, c"SACLockScreenImmediate".as_ptr()) };
        if found.is_null() {
            return false;
        }
        // SAFETY: it takes nothing, and what it may return isn't looked at.
        let lock: unsafe extern "C" fn() = unsafe { std::mem::transmute(found) };
        unsafe { lock() };
        true
    }

    /// Whether the screen of this session is locked; None where the session can't be read.
    pub fn screen_locked() -> Option<bool> {
        // SAFETY: what is created or copied is released here; the value belongs to the dictionary.
        unsafe {
            let session = CGSessionCopyCurrentDictionary();
            if session.is_null() {
                return None;
            }
            let key = CFStringCreateWithCString(std::ptr::null(), c"CGSSessionScreenIsLocked".as_ptr(), UTF8);
            let locked = (!key.is_null()).then(|| {
                let value = CFDictionaryGetValue(session, key);
                CFRelease(key);
                !value.is_null() && value != kCFBooleanFalse
            });
            CFRelease(session);
            locked
        }
    }
}

#[cfg(target_os = "macos")]
fn restart() -> Result<()> {
    info!("restarting this computer (asked by the controller)");
    cmd("osascript", &["-e", "tell application \"System Events\" to restart"])
}

#[cfg(target_os = "macos")]
fn ctrl_alt_del() -> Result<()> {
    Ok(())
}

#[cfg(windows)]
fn lock() -> Result<()> {
    unsafe { windows::Win32::System::Shutdown::LockWorkStation() }.map_err(|e| anyhow!("can't lock: {e}"))?;
    // That only asks, and the screen locks a moment later. Waited for, so that
    // what a session puts back at its end isn't seen on an open desktop. Nothing
    // is claimed from it: a computer may be set never to lock.
    let _ = until_locked(screen_locked, std::time::Duration::from_secs(3));
    Ok(())
}

/// Whether this session's screen is locked; None when it can't be told.
#[cfg(windows)]
fn screen_locked() -> Option<bool> {
    use windows::Win32::System::RemoteDesktop::{
        WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION, WTS_SESSIONSTATE_LOCK, WTS_SESSIONSTATE_UNLOCK, WTSFreeMemory, WTSINFOEXW,
        WTSQuerySessionInformationW, WTSSessionInfoEx,
    };
    let mut data = windows::core::PWSTR::null();
    let mut len = 0u32;
    let flags = unsafe {
        WTSQuerySessionInformationW(Some(WTS_CURRENT_SERVER_HANDLE), WTS_CURRENT_SESSION, WTSSessionInfoEx, &mut data, &mut len).ok()?;
        let info = data.0 as *const WTSINFOEXW;
        let whole = len as usize >= std::mem::size_of::<WTSINFOEXW>() && (*info).Level == 1;
        let flags = whole.then(|| (*info).Data.WTSInfoExLevel1.SessionFlags);
        WTSFreeMemory(data.0 as *mut _);
        flags? as u32
    };
    match flags {
        WTS_SESSIONSTATE_LOCK => Some(true),
        WTS_SESSIONSTATE_UNLOCK => Some(false),
        _ => None,
    }
}

#[cfg(windows)]
fn shutdown_privilege() {
    use windows::Win32::{
        Foundation::{CloseHandle, HANDLE, LUID},
        Security::{AdjustTokenPrivileges, LookupPrivilegeValueW, LUID_AND_ATTRIBUTES, SE_PRIVILEGE_ENABLED, TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_QUERY},
        System::Threading::{GetCurrentProcess, OpenProcessToken},
    };
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut token).is_err() {
            return;
        }
        let mut luid = LUID::default();
        if LookupPrivilegeValueW(None, windows::core::w!("SeShutdownPrivilege"), &mut luid).is_ok() {
            let tp = TOKEN_PRIVILEGES { PrivilegeCount: 1, Privileges: [LUID_AND_ATTRIBUTES { Luid: luid, Attributes: SE_PRIVILEGE_ENABLED }] };
            let _ = AdjustTokenPrivileges(token, false, Some(&tp), 0, None, None);
        }
        let _ = CloseHandle(token);
    }
}

#[cfg(windows)]
fn restart() -> Result<()> {
    use windows::Win32::System::Shutdown::{ExitWindowsEx, EWX_FORCEIFHUNG, EWX_REBOOT, SHTDN_REASON_FLAG_PLANNED, SHTDN_REASON_MAJOR_OTHER};
    info!("restarting this computer (asked by the controller)");
    shutdown_privilege();
    unsafe { ExitWindowsEx(EWX_REBOOT | EWX_FORCEIFHUNG, SHTDN_REASON_MAJOR_OTHER | SHTDN_REASON_FLAG_PLANNED) }
        .map_err(|e| anyhow!("can't restart: {e}"))
}

/// The real Ctrl+Alt+Del. Windows takes it from a service in session 0 alone,
/// so the service that started this host is asked (see `sas`).
#[cfg(windows)]
fn ctrl_alt_del() -> Result<()> {
    if !AS_SERVICE.load(Ordering::Relaxed) {
        bail!("Ctrl+Alt+Del needs Orbitdesk to run as a service on that computer; the keys were sent instead");
    }
    let pipe = std::env::var(crate::sas::VAR)
        .map_err(|_| anyhow!("the Orbitdesk service on that computer can't press Ctrl+Alt+Del for this session: restart the service"))?;
    crate::sas::win::ask_service(&pipe)?;
    info!("the service pressed Ctrl+Alt+Del");
    Ok(())
}

/// Start this app again with administrator rights: Windows asks the person
/// at the computer (UAC). Once they say yes this process ends, and the new
/// one takes over sharing the screen.
#[cfg(windows)]
fn elevate() -> Result<()> {
    use windows::{
        core::{HSTRING, PCWSTR},
        Win32::UI::{
            Shell::{IsUserAnAdmin, ShellExecuteExW, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW},
            WindowsAndMessaging::SW_SHOWNORMAL,
        },
    };
    if AS_SERVICE.load(Ordering::Relaxed) || unsafe { IsUserAnAdmin().as_bool() } {
        bail!("Orbitdesk already runs with administrator rights on that computer");
    }
    let exe = std::env::current_exe()?;
    let mut args: Vec<String> = std::env::args().skip(1).map(|a| if a.contains(' ') { format!("\"{a}\"") } else { a }).collect();
    // A host typed in a terminal: the one with rights doesn't take it over.
    if args.first().is_some_and(|a| a == "host") {
        args.push(crate::console::RELAUNCHED.into());
    }
    let (file, params, verb) = (HSTRING::from(exe.as_os_str()), HSTRING::from(args.join(" ")), HSTRING::from("runas"));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC,
        lpVerb: PCWSTR(verb.as_ptr()),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(params.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    if unsafe { ShellExecuteExW(&mut info) }.is_err() {
        bail!("the person at that computer didn't allow administrator rights");
    }
    info!("started again with administrator rights; this one ends now");
    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_secs(2));
        std::process::exit(0);
    });
    Ok(())
}

#[cfg(not(windows))]
fn elevate() -> Result<()> {
    bail!("asking for administrator rights is only for Windows computers")
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    #[test]
    fn locking_is_done_when_the_session_says_so() {
        let short = Duration::from_millis(250);
        let looks = std::cell::Cell::new(0);
        let a_moment_later = || {
            looks.set(looks.get() + 1);
            Some(looks.get() > 2)
        };
        assert!(super::until_locked(a_moment_later, Duration::from_secs(10)).is_ok());
        assert_eq!(looks.get(), 3);
        assert_eq!(super::until_locked(|| Some(false), short).unwrap_err().to_string(), "the screen didn't lock");
        // A session that can't be read is not a failure.
        assert!(super::until_locked(|| None, short).is_ok());
    }

    /// On Linux a command that ends well says nothing of the screen: the
    /// session's own word does.
    #[test]
    fn linux_says_done_only_when_the_session_says_it_is_locked() {
        use std::cell::{Cell, RefCell};
        let ways = [("loginctl", vec!["lock-session", "2"]), ("xdg-screensaver", vec!["lock"]), ("dm-tool", vec!["lock"]), ("loginctl", vec![super::LOCK_EVERYONE])];
        // `there`: the programs that end well. `by`: after which the session
        // says it is locked. `hint`: whether it says anything at all.
        let run = |there: &[&str], by: &str, hint: bool| {
            let asked = RefCell::new(Vec::new());
            let locked = Cell::new(false);
            let ask = |program: &str, args: &[&str]| {
                let way = if args.contains(&super::LOCK_EVERYONE) { "everyone" } else { program };
                asked.borrow_mut().push(way.to_string());
                if !there.contains(&way) {
                    anyhow::bail!("{way}: not there");
                }
                locked.set(locked.get() || way == by);
                Ok(())
            };
            let began = std::time::Instant::now();
            let said = super::lock_by(&ways, ask, || hint.then(|| locked.get()), Duration::from_millis(200));
            let asked = asked.into_inner().join(" ");
            (asked, said.map_err(|e| e.to_string()), began.elapsed())
        };
        let all = ["loginctl", "xdg-screensaver", "dm-tool", "everyone"];
        let unknown = Err("the computer was asked to lock but doesn't say whether it did".to_string());

        let (asked, said, _) = run(&all, "loginctl", true);
        assert_eq!((asked.as_str(), said), ("loginctl", Ok(())));
        // No locker listens to logind: the next way does it.
        let (asked, said, _) = run(&all, "xdg-screensaver", true);
        assert_eq!((asked.as_str(), said), ("loginctl xdg-screensaver", Ok(())));
        // None says so. The one for everyone isn't tried: this session was asked.
        let (asked, said, took) = run(&all, "none", true);
        assert_eq!((asked.as_str(), said), ("loginctl xdg-screensaver dm-tool", unknown.clone()));
        assert!(took >= Duration::from_millis(600), "{took:?}");
        // Only the one for everyone can ask.
        let (asked, said, _) = run(&["everyone"], "everyone", true);
        assert_eq!((asked.as_str(), said), ("loginctl xdg-screensaver dm-tool everyone", Ok(())));
        // Nothing to read: asked, and no waiting for an answer that can't come.
        let (asked, said, took) = run(&all, "loginctl", false);
        assert_eq!((asked.as_str(), said), ("loginctl xdg-screensaver dm-tool", unknown));
        assert!(took < Duration::from_millis(200), "{took:?}");
        // Nothing could even ask.
        let (_, said, _) = run(&[], "none", true);
        assert_eq!(said, Err("can't lock the screen (loginctl: not there)".to_string()));
    }

    /// The read that says when a lock has taken hold. The value depends on the
    /// computer running the test, so only that there is one.
    #[cfg(windows)]
    #[test]
    fn windows_says_whether_this_session_is_locked() {
        let locked = super::screen_locked();
        println!("locked: {locked:?}");
        assert!(locked.is_some());
    }

    #[cfg(windows)]
    #[test]
    fn windows_own_programs_are_named_in_full() {
        for name in [r"WindowsPowerShell\v1.0\powershell.exe", "reg.exe", "rundll32.exe", r"..\explorer.exe"] {
            let found = super::system_program(name);
            assert!(found.is_absolute() && found.is_file(), "{}", found.display());
        }
    }
}

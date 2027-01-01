//! What the installer and uninstaller change on the computer: files,
//! shortcuts, the Settings › Apps entry and the Windows service.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use windows::core::{Interface, GUID, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, ERROR_CANCELLED, HANDLE};
use windows::Win32::Security::{DuplicateTokenEx, SecurityImpersonation, TokenPrimary, TOKEN_ADJUST_DEFAULT, TOKEN_ADJUST_SESSIONID, TOKEN_ASSIGN_PRIMARY, TOKEN_DUPLICATE, TOKEN_QUERY};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, IPersistFile, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
use windows::Win32::System::Environment::{CreateEnvironmentBlock, DestroyEnvironmentBlock};
use windows::Win32::System::Threading::{
    CreateProcessWithTokenW, GetExitCodeProcess, OpenProcess, OpenProcessToken, WaitForSingleObject, CREATE_PROCESS_LOGON_FLAGS, CREATE_UNICODE_ENVIRONMENT, INFINITE, PROCESS_INFORMATION,
    PROCESS_QUERY_LIMITED_INFORMATION, STARTUPINFOW,
};
use windows::Win32::UI::Shell::{
    FOLDERID_CommonPrograms, FOLDERID_Desktop, FOLDERID_ProgramFiles, FOLDERID_Programs, FOLDERID_PublicDesktop, FOLDERID_UserProgramFiles, IShellLinkW, IsUserAnAdmin,
    SHGetKnownFolderPath, ShellExecuteExW, ShellLink, KF_FLAG_CREATE, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
};
use windows::Win32::UI::WindowsAndMessaging::{GetShellWindow, GetWindowThreadProcessId, SW_SHOWNORMAL};
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
use winreg::RegKey;

use crate::{brand, inflate, rights, Install, APP, FONT_LICENSE, LICENSE, UNINSTALLER, VERSION};

fn uninstall_key() -> String {
    format!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{}", brand().key())
}
const SERVICE: &str = "Orbitdesk";
const NO_WINDOW: u32 = 0x0800_0000;

pub fn is_admin() -> bool {
    unsafe { IsUserAnAdmin().as_bool() }
}

fn known(id: &GUID) -> Result<PathBuf, String> {
    unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_CREATE, None).map_err(|e| format!("can't find a Windows folder: {e}"))?;
        let path = PathBuf::from(p.to_string().unwrap_or_default());
        CoTaskMemFree(Some(p.0 as _));
        Ok(path)
    }
}

/// Where an install for everyone, or for you, goes.
pub struct Places {
    pub dir: PathBuf,
    pub start_menu: PathBuf,
    pub desktop: PathBuf,
}

impl Places {
    pub fn new(all_users: bool, dir: Option<&Path>) -> Result<Places, String> {
        let (programs, start, desktop) = if all_users {
            (&FOLDERID_ProgramFiles, &FOLDERID_CommonPrograms, &FOLDERID_PublicDesktop)
        } else {
            (&FOLDERID_UserProgramFiles, &FOLDERID_Programs, &FOLDERID_Desktop)
        };
        Ok(Places {
            dir: match dir {
                Some(d) => d.to_path_buf(),
                None => folder(installed_dir(all_users), known(programs)?.join(&brand().name)),
            },
            start_menu: known(start)?.join(format!("{}.lnk", brand().name)),
            desktop: known(desktop)?.join(format!("{}.lnk", brand().name)),
        })
    }
}

/// Where to install when no folder is said: over what is installed already, as
/// an update does, and else `default`.
fn folder(there: Option<PathBuf>, default: PathBuf) -> PathBuf {
    there.filter(|dir| dir.is_dir()).unwrap_or(default)
}

fn system32(exe: &str) -> PathBuf {
    // Asked of Windows, not of the environment, which is the person's to set.
    let mut folder = [0u16; 260];
    let len = unsafe { windows::Win32::System::SystemInformation::GetSystemDirectoryW(Some(&mut folder)) } as usize;
    let folder = match folder.get(..len) {
        Some(found) if !found.is_empty() => PathBuf::from(OsString::from_wide(found)),
        _ => PathBuf::from(r"C:\Windows\System32"),
    };
    folder.join(exe)
}

/// Runs a program without a console window; true when it succeeded.
fn quiet(program: &Path, args: &[&OsStr]) -> bool {
    code(program, args) == Some(0)
}

/// What a program ends with, if it runs.
fn code(program: &Path, args: &[&OsStr]) -> Option<i32> {
    Command::new(program).args(args).creation_flags(NO_WINDOW).status().ok()?.code()
}

fn sc(args: &[&str]) -> bool {
    let args: Vec<&OsStr> = args.iter().map(OsStr::new).collect();
    quiet(&system32("sc.exe"), &args)
}

fn service_running() -> bool {
    Command::new(system32("sc.exe"))
        .args(["query", SERVICE])
        .creation_flags(NO_WINDOW)
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).contains("RUNNING"))
        .unwrap_or(false)
}

fn service_exists() -> bool {
    sc(&["query", SERVICE])
}

/// Whether the service runs the program in `dir`: the app's Settings turn it
/// on also for a copy installed for one person.
fn service_from(dir: &Path) -> bool {
    let Ok(key) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(format!(r"SYSTEM\CurrentControlSet\Services\{SERVICE}")) else { return false };
    key.get_value::<String, _>("ImagePath").is_ok_and(|command| runs_from(&command, dir))
}

/// A path as it is compared: Windows gives the same place as "\\?\C:\…" and
/// "C:\…", and the service registers the former.
fn plain(path: &str) -> String {
    match path.strip_prefix(r"\\?\UNC\") {
        Some(share) => format!(r"\\{share}").to_lowercase(),
        None => path.strip_prefix(r"\\?\").unwrap_or(path).to_lowercase(),
    }
}

/// Whether `found` is the folder `dir`, however each is written.
fn same_dir(found: Option<PathBuf>, dir: &Path) -> bool {
    let full = |path: &Path| plain(&fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf()).display().to_string());
    found.is_some_and(|found| full(&found) == full(dir))
}

/// Whether a service's command line starts the orbitdesk.exe in `dir`.
fn runs_from(command: &str, dir: &Path) -> bool {
    let app = plain(&dir.join("orbitdesk.exe").display().to_string());
    plain(command.trim_start().trim_start_matches('"')).starts_with(&app)
}

/// Stops the service and waits (up to 15 seconds) until it has stopped, so
/// its orbitdesk.exe can be replaced or removed.
fn stop_service() {
    if !sc(&["stop", SERVICE]) {
        return;
    }
    for _ in 0..30 {
        if !service_running() {
            break;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// Closes every running Orbitdesk (the app, or `orbitdesk host`).
fn close_orbitdesk() {
    quiet(&system32("taskkill.exe"), &[OsStr::new("/F"), OsStr::new("/IM"), OsStr::new("orbitdesk.exe")]);
}

/// The names a running program is set aside under.
const ASIDE: [&str; 3] = [".old", ".old1", ".old2"];

/// `path` with `end` after its name.
fn beside(path: &Path, end: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(end);
    name.into()
}

/// What follows the uninstaller's name once it has moved aside to be deleted,
/// before a number that no other removal has.
const GONE: &str = ".gone-";

/// Whether `name`, in small letters, is an uninstaller that moved aside.
pub fn moved_aside(name: &str) -> bool {
    let number = name.strip_prefix("uninstall.exe").and_then(|rest| rest.strip_prefix(GONE));
    number.is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// Deletes the uninstallers earlier removals moved aside in `dir` and never
/// got to delete: the computer was switched off first, say.
fn sweep(dir: &Path) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        if moved_aside(&entry.file_name().to_string_lossy().to_lowercase()) && entry.file_type().is_ok_and(|kind| kind.is_file()) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// The last of a removal: the uninstaller in `dir`, and the folder if nothing
/// else is in it. A program can't delete itself while it runs, so a hidden
/// command does both once it has exited. An install may come before that, so
/// the uninstaller first moves out of its name (Windows lets a running program
/// be renamed), and the command takes only what it moved to. Where the move
/// fails, the command takes the name itself.
fn leave(dir: &Path) -> std::io::Result<Child> {
    sweep(dir);
    let me = dir.join("uninstall.exe");
    let number = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let gone = beside(&me, &format!("{GONE}{number}"));
    let line = match fs::rename(&me, &gone) {
        Ok(()) => late_line(&gone, dir, true),
        Err(_) => late_line(&me, dir, false),
    };
    // Run from a folder of Windows' own: one in `dir` would keep it from being
    // removed, and `ping` is looked for there first.
    Command::new(system32("cmd.exe")).raw_arg(line).current_dir(system32("")).creation_flags(NO_WINDOW).spawn()
}

/// How many times, two seconds apart, the late command tries for a file that
/// moved aside: some ten minutes.
const TRIES: u32 = 300;

/// What `cmd` is to do about `file` and then its folder. With `again` it tries
/// until the file is gone, as this program still runs while its last message
/// is read; what is left after `TRIES` the next install or removal sweeps.
/// Without, it tries once: the uninstaller's own name may be a new one's
/// minutes later.
fn late_line(file: &Path, dir: &Path, again: bool) -> String {
    let (file, dir) = (file.display(), dir.display());
    let wait = "ping -n 3 127.0.0.1 >NUL";
    if again {
        // `%#`, as a letter after `%` could be part of a folder's name.
        format!("/C for /L %# in (1,1,{TRIES}) do @({wait} & del /F /Q \"{file}\" 2>NUL & if not exist \"{file}\" (rmdir \"{dir}\" & exit))")
    } else {
        format!("/C {wait} & del /F /Q \"{file}\" & rmdir \"{dir}\"")
    }
}

fn put(path: &Path, data: &[u8]) -> Result<(), String> {
    put_closing(path, data, close_orbitdesk)
}

/// Writes a file whole: beside itself first and only then under its own name,
/// so that an install that fails leaves what was there. When it is in use,
/// `close` ends Orbitdesk; a program that still runs (the service's, which an
/// install for one person may not end) is set aside under another name.
fn put_closing(path: &Path, data: &[u8], close: impl Fn()) -> Result<(), String> {
    let new = beside(path, ".new");
    let fail = |e: std::io::Error| {
        let _ = fs::remove_file(&new);
        format!("can't write {}: {e}", path.display())
    };
    // A removal just before may have its late `rmdir` still to run, which takes
    // the folder while it is empty: made again, it has this file in it.
    fs::write(&new, data)
        .or_else(|_| {
            if let Some(dir) = path.parent() {
                fs::create_dir_all(dir)?;
            }
            fs::write(&new, data)
        })
        .map_err(fail)?;
    for end in ASIDE {
        let _ = fs::remove_file(beside(path, end));
    }
    for attempt in 0..20 {
        match fs::rename(&new, path) {
            Ok(()) => return Ok(()),
            Err(e) if e.raw_os_error() == Some(32) || e.kind() == std::io::ErrorKind::PermissionDenied => {
                if attempt == 0 {
                    close();
                } else if attempt >= 10 {
                    if let Some(aside) = ASIDE.iter().map(|end| beside(path, end)).find(|aside| fs::rename(path, aside).is_ok()) {
                        match fs::rename(&new, path) {
                            Ok(()) => return Ok(()),
                            Err(_) => drop(fs::rename(&aside, path)),
                        }
                    }
                }
                std::thread::sleep(Duration::from_millis(300));
            }
            Err(e) => return Err(fail(e)),
        }
    }
    let _ = fs::remove_file(&new);
    Err(format!("can't replace {} because it's still in use. Close Orbitdesk and try again.", path.display()))
}

fn shortcut(link: &Path, target: &Path, dir: &Path) -> Result<(), String> {
    let fail = |e: windows::core::Error| format!("can't make the shortcut {}: {e}", link.display());
    if let Some(parent) = link.parent() {
        let _ = fs::create_dir_all(parent);
    }
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let sl: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).map_err(fail)?;
        sl.SetPath(&HSTRING::from(target.as_os_str())).map_err(fail)?;
        sl.SetWorkingDirectory(&HSTRING::from(dir.as_os_str())).map_err(fail)?;
        sl.SetDescription(&HSTRING::from(format!("{} remote desktop", brand().name))).map_err(fail)?;
        let file: IPersistFile = sl.cast().map_err(fail)?;
        file.Save(&HSTRING::from(link.as_os_str()), true).map_err(fail)
    }
}

fn hive(all_users: bool) -> RegKey {
    RegKey::predef(if all_users { HKEY_LOCAL_MACHINE } else { HKEY_CURRENT_USER })
}

fn register(all_users: bool, dir: &Path) -> Result<(), String> {
    let fail = |e: std::io::Error| format!("can't add Orbitdesk to Settings › Apps: {e}");
    let (key, _) = hive(all_users).create_subkey(uninstall_key()).map_err(fail)?;
    let un = dir.join("uninstall.exe");
    let size_kb = fs::read_dir(dir).map(|d| d.flatten().filter_map(|e| e.metadata().ok()).map(|m| m.len()).sum::<u64>() / 1024).unwrap_or(0);
    let text = [
        ("DisplayName", brand().name.clone()),
        ("DisplayVersion", VERSION.to_string()),
        ("Publisher", if brand().cfg.is_some() { brand().name.clone() } else { "Orbitdesk contributors".to_string() }),
        ("DisplayIcon", dir.join("orbitdesk.exe").display().to_string()),
        ("InstallLocation", dir.display().to_string()),
        ("UninstallString", format!("\"{}\"", un.display())),
        ("QuietUninstallString", format!("\"{}\" /S", un.display())),
        ("URLInfoAbout", "https://github.com/FablePeak/orbitdesk".to_string()),
        ("HelpLink", "https://github.com/FablePeak/orbitdesk/issues".to_string()),
    ];
    for (name, value) in text {
        key.set_value(name, &value).map_err(fail)?;
    }
    for (name, value) in [("NoModify", 1u32), ("NoRepair", 1), ("EstimatedSize", size_kb as u32)] {
        key.set_value(name, &value).map_err(fail)?;
    }
    Ok(())
}

/// Where Orbitdesk is installed for everyone, or for you, if it is.
pub fn installed_dir(all_users: bool) -> Option<PathBuf> {
    let key = hive(all_users).open_subkey(uninstall_key()).ok()?;
    key.get_value::<String, _>("InstallLocation").ok().map(PathBuf::from)
}

pub fn install(i: &Install) -> Result<(), String> {
    install_of(i, &inflate(APP)?, &inflate(UNINSTALLER)?)
}

/// Installs the program `app` and its uninstaller.
fn install_of(i: &Install, app: &[u8], uninstaller: &[u8]) -> Result<(), String> {
    if i.all_users && !is_admin() {
        return Err("Installing for everyone needs administrator rights. Run the installer as administrator, or install just for you.".into());
    }
    let places = Places::new(i.all_users, i.dir.as_deref())?;
    // An upgrade replaces the orbitdesk.exe the service runs: stop it first.
    let had_service = i.all_users && service_exists();
    let ran = had_service && service_running();
    if had_service {
        stop_service();
    }
    let done = write_all(i, &places, app, uninstaller);
    // A service registered from where others can change its program moves to
    // this copy, with the settings it has; any other stays as it is.
    let mut left = false;
    if done.is_ok() && had_service && !i.service {
        left = code(&places.dir.join("orbitdesk.exe"), &[OsStr::new("service"), OsStr::new("repair")]) == Some(LEFT_READABLE);
    }
    // Also when the install failed: what ran before runs again.
    if ran && (done.is_err() || !i.service) {
        sc(&["start", SERVICE]);
    }
    match left {
        true => Err(left_readable()),
        false => done,
    }
}

/// How the app's `service install` and `repair` end when the service is set up
/// but this computer's settings stayed where other accounts can read them.
const LEFT_READABLE: i32 = 3;

fn left_readable() -> String {
    format!(
        "{0} is installed and its service is set up, but this computer's settings couldn't be moved out of the Default profile, where other accounts can read them. Run the installer again; `orbitdesk service install`, as administrator, says why.",
        brand().name
    )
}

/// The files, the shortcuts, the Settings › Apps entry and what goes with them.
fn write_all(i: &Install, places: &Places, program: &[u8], uninstaller: &[u8]) -> Result<(), String> {
    let dir = &places.dir;
    let fresh = !dir.exists();
    fs::create_dir_all(dir).map_err(|e| format!("can't make the folder {}: {e}", dir.display()))?;
    sweep(dir);
    let app = dir.join("orbitdesk.exe");
    put(&app, program)?;
    put(&dir.join("uninstall.exe"), uninstaller)?;
    put(&dir.join("LICENSE.txt"), LICENSE.replace("\r\n", "\n").replace('\n', "\r\n").as_bytes())?;
    put(&dir.join("BeVietnamPro-OFL.txt"), FONT_LICENSE.replace("\r\n", "\n").replace('\n', "\r\n").as_bytes())?;
    // A custom client's settings, signed by its server, go beside the app,
    // which reads them on start.
    if let Some(cfg) = &brand().cfg {
        put(&dir.join("orbitdesk.cfg"), cfg.as_bytes())?;
    }
    // Before the service, and without one, so that it can be turned on later.
    let own = !i.all_users || make_right(dir, fresh);
    shortcut(&places.start_menu, &app, dir)?;
    if i.desktop {
        shortcut(&places.desktop, &app, dir)?;
    }
    register(i.all_users, dir)?;
    // The remote printer needs administrator rights to add, so it comes
    // with an install for everyone. Not adding it doesn't stop the install.
    if i.all_users {
        quiet(&app, &[OsStr::new("printer"), OsStr::new("install")]);
    }
    if i.service {
        set_up_service(dir, i.config.as_deref(), own)?;
    }
    Ok(())
}

/// Gives an install for everyone to Administrators, also where a program with
/// the whole of an administrator's rights made it. Its folder only when that is
/// the program's own, and says whether it is: made just now, the one in Program
/// Files, or holding nothing else.
fn make_right(dir: &Path, fresh: bool) -> bool {
    let default = known(&FOLDERID_ProgramFiles).ok().map(|programs| programs.join(&brand().name));
    let own = fresh || same_dir(default, dir) || rights::only_ours(dir);
    rights::make_right(dir, own);
    own
}

/// Has the app in `dir` set up the service. `own` is what [`make_right`] said
/// of the folder.
fn set_up_service(dir: &Path, settings: Option<&Path>, own: bool) -> Result<(), String> {
    let mut args = vec![OsStr::new("service"), OsStr::new("install")];
    if let Some(settings) = settings {
        args.extend([OsStr::new("--config-dir"), settings.as_os_str()]);
    }
    match code(&dir.join("orbitdesk.exe"), &args) {
        Some(0) => return Ok(()),
        Some(LEFT_READABLE) => return Err(left_readable()),
        _ => {}
    }
    let name = &brand().name;
    Err(if own {
        format!("{name} is installed, but the service didn't install. Open {name} and turn on the service in Settings. (A service can't run from a folder that others than an administrator can change.)")
    } else {
        format!(
            "{name} is installed, but the service didn't install. A service can't run from a folder that others than an administrator can change, and {} holds other things too, so its rights were left as they are. Install {name} in a folder of its own, such as the one the installer offers in Program Files.",
            dir.display()
        )
    })
}

/// The folder of this program.
fn own_dir() -> Result<PathBuf, String> {
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    me.parent().map(Path::to_path_buf).ok_or_else(|| "can't tell where Orbitdesk is installed".into())
}

/// A version's numbers, for which is newer.
fn version(text: &str) -> Vec<u32> {
    text.split(['.', '-', '+']).map_while(|part| part.parse().ok()).collect()
}

/// The administrator's half of a move: installs for everyone what lies beside
/// this program, with the service. When it fails, what it made is taken back,
/// unless the service runs from it by then.
pub fn promote(config: Option<PathBuf>, desktop: bool) -> Result<(), String> {
    if !is_admin() {
        return Err("Installing for everyone needs administrator rights.".into());
    }
    let dir = own_dir()?;
    // For everyone already: nothing to copy, only to set up.
    if same_dir(installed_dir(true), &dir) {
        let own = make_right(&dir, false);
        return set_up_service(&dir, config.as_deref(), own);
    }
    let read = |p: PathBuf| fs::read(&p).map_err(|e| format!("can't read {}: {e}", p.display()));
    let app = read(dir.join("orbitdesk.exe"))?;
    let me = read(std::env::current_exe().map_err(|e| e.to_string())?)?;
    let theirs = hive(true).open_subkey(uninstall_key()).ok().and_then(|key| key.get_value::<String, _>("DisplayVersion").ok());
    if theirs.is_some_and(|theirs| version(&theirs) > version(VERSION)) {
        return Err(format!("A newer {0} is installed for everyone. Open that one and turn on the service there.", brand().name));
    }
    let i = Install { all_users: true, service: true, desktop, config, dir: installed_dir(true), ..Install::default() };
    let places = Places::new(true, i.dir.as_deref())?;
    let fresh = !places.dir.join("orbitdesk.exe").exists();
    let done = install_of(&i, &app, &me);
    if done.is_err() && fresh && !service_from(&places.dir) {
        // The service, if there was one, is still registered as before.
        let _ = remove_copy(&places.dir, true, false);
    }
    done
}

/// Moves the copy installed for this person to an install for everyone, with
/// the service, and opens that one. Windows asks for an administrator. Until
/// that half has worked, everything stays as it was. A copy that is for everyone
/// already stays where it is, and only its service is set up.
pub fn move_to_everyone(config: Option<PathBuf>, result: Option<&Path>) -> i32 {
    let dir = match own_dir() {
        Ok(dir) => dir,
        Err(e) => return report(result, &e),
    };
    let there = same_dir(installed_dir(true), &dir);
    if !there && !same_dir(installed_dir(false), &dir) {
        return report(result, &format!("{} isn't installed just for you in this folder, so nothing changed.", brand().name));
    }
    let desktop = Places::new(false, Some(&dir)).is_ok_and(|places| places.desktop.exists());
    let done = if is_admin() {
        promote(config, desktop)
    } else {
        as_admin(|said| crate::promote_args(config.as_deref(), desktop, said))
    };
    if let Err(e) = done {
        return report(result, &e);
    }
    if there {
        return 0;
    }
    // Only now, with the other one and its service in place. This also closes
    // the program that asked.
    if let Err(e) = uninstall(&dir, false) {
        crate::ui::message(&format!("{} now runs for everyone, but the old copy wasn't fully removed: {e}", brand().name), true);
    }
    open(&Install { all_users: true, dir: installed_dir(true), ..Install::default() });
    0
}

/// Removes Orbitdesk from the folder this uninstaller is in.
fn uninstall(dir: &Path, all_users: bool) -> Result<(), String> {
    let app = dir.join("orbitdesk.exe");
    // First, so that a refused UAC prompt leaves everything as it was.
    if service_exists() && (all_users || service_from(dir)) {
        if !is_admin() {
            // 4: stopped and marked, and Windows has not forgotten it yet,
            // which the wait below is for.
            if !matches!(run_as_admin(&app, "service uninstall")?, 0 | 4) {
                return Err("the service didn't uninstall".into());
            }
        } else if !quiet(&app, &[OsStr::new("service"), OsStr::new("uninstall")]) {
            stop_service();
            sc(&["delete", SERVICE]);
        }
        // Windows forgets it once its process has ended.
        for _ in 0..30 {
            if !service_exists() {
                break;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    }
    remove_copy(dir, all_users, true)
}

/// Removes the program, its shortcuts and its entry, leaving any service
/// alone. `close` ends the programs that are running first.
fn remove_copy(dir: &Path, all_users: bool, close: bool) -> Result<(), String> {
    if all_users {
        quiet(&dir.join("orbitdesk.exe"), &[OsStr::new("printer"), OsStr::new("uninstall")]);
    }
    if close {
        close_orbitdesk();
        std::thread::sleep(Duration::from_millis(300));
    }
    for file in ["orbitdesk.exe", "LICENSE.txt", "BeVietnamPro-OFL.txt", "orbitdesk.cfg"] {
        let p = dir.join(file);
        // A program that just ended lets go of its file a moment later.
        let mut left = 10;
        while p.exists() {
            match fs::remove_file(&p) {
                Ok(()) => {}
                Err(e) if left == 0 => return Err(format!("can't remove {}: {e}", p.display())),
                Err(_) => {
                    left -= 1;
                    std::thread::sleep(Duration::from_millis(300));
                }
            }
        }
        for end in ASIDE.iter().chain([&".new"]) {
            let _ = fs::remove_file(beside(&p, end));
        }
    }
    if let Ok(places) = Places::new(all_users, Some(dir)) {
        let _ = fs::remove_file(places.start_menu);
        let _ = fs::remove_file(places.desktop);
    }
    let _ = hive(all_users).delete_subkey_all(uninstall_key());
    let _ = leave(dir);
    Ok(())
}

pub fn uninstall_main(silent: bool, result: Option<PathBuf>) -> i32 {
    let me = std::env::current_exe().ok();
    let Some(dir) = me.as_deref().and_then(Path::parent).map(Path::to_path_buf) else {
        return report(result.as_deref(), "can't tell where Orbitdesk is installed");
    };
    let same = |d| same_dir(d, &dir);
    let all_users = same(installed_dir(true)) || (!same(installed_dir(false)) && dir.starts_with(known(&FOLDERID_ProgramFiles).unwrap_or_default()));
    if !silent && !crate::ui::confirm(&format!("Remove {} from this computer?\n\nYour settings are kept, so installing it again picks them up.", brand().name)) {
        return 1;
    }
    if all_users && !is_admin() {
        return match elevate(&crate::Install::default(), false) {
            Ok(()) => {
                if !silent {
                    crate::ui::message(&format!("{} was removed from this computer.", brand().name), false);
                }
                0
            }
            Err(e) if silent => report(result.as_deref(), &e),
            Err(e) => {
                crate::ui::message(&e, true);
                1
            }
        };
    }
    match uninstall(&dir, all_users) {
        Ok(()) => {
            if !silent {
                crate::ui::message(&format!("{} was removed from this computer.", brand().name), false);
            }
            0
        }
        Err(e) if silent => report(result.as_deref(), &e),
        Err(e) => {
            crate::ui::message(&format!("{} wasn't fully removed: {e}", brand().name), true);
            1
        }
    }
}

/// Passes an error to the window that started this copy, or shows it.
pub fn report(result: Option<&Path>, error: &str) -> i32 {
    match result {
        Some(file) => {
            let _ = fs::write(file, error);
        }
        None => crate::ui::message(error, true),
    }
    1
}

fn wide(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain(Some(0)).collect()
}

/// Runs this program again as administrator (Windows asks first) with the
/// same choices and no window, and waits for it. Its error comes back
/// through a file.
pub fn elevate(i: &Install, installer: bool) -> Result<(), String> {
    as_admin(|said| crate::elevated_args(i, said, installer))
}

fn as_admin(line: impl Fn(&Path) -> String) -> Result<(), String> {
    let result = std::env::temp_dir().join(format!("orbitdesk-setup-{}.txt", std::process::id()));
    let _ = fs::remove_file(&result);
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    if run_as_admin(&exe, &line(&result))? == 0 {
        return Ok(());
    }
    let why = fs::read_to_string(&result).unwrap_or_else(|_| "it stopped with an error".into());
    let _ = fs::remove_file(&result);
    Err(why)
}

/// Runs a program as administrator (the UAC prompt) and waits for it: its exit
/// code, or why it never started.
fn run_as_admin(program: &Path, args: &str) -> Result<u32, String> {
    let file = wide(program.as_os_str());
    let params = wide(OsStr::new(args));
    let verb = wide(OsStr::new("runas"));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: PCWSTR(verb.as_ptr()),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(params.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe {
        if let Err(e) = ShellExecuteExW(&mut info) {
            if e.code() == ERROR_CANCELLED.to_hresult() {
                return Err("Windows didn't get administrator permission, so nothing changed.".into());
            }
            return Err(format!("couldn't get administrator permission: {e}"));
        }
        WaitForSingleObject(info.hProcess, INFINITE);
        let mut code = 1u32;
        let _ = GetExitCodeProcess(info.hProcess, &mut code);
        let _ = CloseHandle(info.hProcess);
        Ok(code)
    }
}

/// Opens Orbitdesk, from the install window or after a silent install: as the
/// person at the computer, never as administrator. With `/TRAY` it opens in the
/// tray, as it was when it asked for its update.
pub fn open(i: &Install) {
    let Ok(places) = Places::new(i.all_users, i.dir.as_deref()) else { return };
    let app = places.dir.join("orbitdesk.exe");
    if !app.exists() {
        return;
    }
    let args: &[&str] = if i.tray { &["--tray"] } else { &[] };
    if is_admin() {
        start_as_desktop_user(&app, args, &places.dir);
    } else {
        let _ = Command::new(&app).args(args).current_dir(&places.dir).spawn();
    }
}

/// Starts `program` as whoever is at the desktop, with their rights: what an
/// elevated installer starts itself would run as administrator, or as the
/// account whose password allowed the install. With nobody at a desktop (a
/// deployment tool in the background) nothing is started.
fn start_as_desktop_user(program: &Path, args: &[&str], dir: &Path) {
    unsafe {
        // The desktop's own process (Explorer) has the token wanted.
        let shell = GetShellWindow();
        let mut pid = 0;
        if shell.is_invalid() || GetWindowThreadProcessId(shell, Some(&mut pid)) == 0 {
            return;
        }
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return };
        let mut theirs = HANDLE::default();
        let opened = OpenProcessToken(process, TOKEN_DUPLICATE, &mut theirs);
        let _ = CloseHandle(process);
        if opened.is_err() {
            return;
        }
        let mut token = HANDLE::default();
        let rights = TOKEN_QUERY | TOKEN_DUPLICATE | TOKEN_ASSIGN_PRIMARY | TOKEN_ADJUST_DEFAULT | TOKEN_ADJUST_SESSIONID;
        let copied = DuplicateTokenEx(theirs, rights, None, SecurityImpersonation, TokenPrimary, &mut token);
        let _ = CloseHandle(theirs);
        if copied.is_err() {
            return;
        }
        let mut env = std::ptr::null_mut();
        let has_env = CreateEnvironmentBlock(&mut env, Some(token), false).is_ok();
        let file = wide(program.as_os_str());
        let mut line = wide(OsStr::new(&format!("\"{}\" {}", program.display(), args.join(" "))));
        let cwd = wide(dir.as_os_str());
        let info = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, ..Default::default() };
        let mut started = PROCESS_INFORMATION::default();
        if CreateProcessWithTokenW(
            token,
            CREATE_PROCESS_LOGON_FLAGS(0),
            PCWSTR(file.as_ptr()),
            Some(PWSTR(line.as_mut_ptr())),
            CREATE_UNICODE_ENVIRONMENT,
            has_env.then_some(env as *const _),
            PCWSTR(cwd.as_ptr()),
            &info,
            &mut started,
        )
        .is_ok()
        {
            let _ = CloseHandle(started.hThread);
            let _ = CloseHandle(started.hProcess);
        }
        if has_env {
            let _ = DestroyEnvironmentBlock(env);
        }
        let _ = CloseHandle(token);
    }
}

/// Shows the license in Notepad.
pub fn show_license() {
    let path = std::env::temp_dir().join("Orbitdesk-LICENSE.txt");
    if fs::write(&path, LICENSE.replace("\r\n", "\n").replace('\n', "\r\n")).is_ok() {
        let _ = Command::new(system32("notepad.exe")).arg(path).spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::fs::OpenOptionsExt;
    use std::process::Stdio;
    use std::time::Instant;

    const FILE_SHARE_READ: u32 = 1;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("orbitdesk-setup-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn versions_compare_by_their_numbers() {
        assert!(version("0.10.0") > version("0.2.0"));
        assert!(version("0.2.0") == version("0.2.0-rc1"));
    }

    #[test]
    fn a_failed_write_leaves_the_file_that_was_there() {
        let dir = scratch("put");
        let file = dir.join("orbitdesk.exe");
        put_closing(&file, b"one", || panic!("nothing holds it")).unwrap();
        put_closing(&file, b"two", || panic!("nothing holds it")).unwrap();
        assert_eq!(fs::read(&file).unwrap(), b"two");
        assert!(!beside(&file, ".new").exists());
        // The new one can't be written: a folder is in its way.
        fs::create_dir(beside(&file, ".new")).unwrap();
        assert!(put_closing(&file, b"three", || {}).is_err());
        assert_eq!(fs::read(&file).unwrap(), b"two");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_running_program_that_cannot_be_ended_is_set_aside() {
        let dir = scratch("aside");
        let file = dir.join("orbitdesk.exe");
        fs::copy(system32("ping.exe"), &file).unwrap();
        let mut running = Command::new(&file).args(["-n", "60", "127.0.0.1"]).creation_flags(NO_WINDOW).stdout(Stdio::null()).spawn().unwrap();
        let asked = std::cell::Cell::new(false);
        let done = put_closing(&file, b"new", || asked.set(true));
        let _ = running.kill();
        let _ = running.wait();
        done.unwrap();
        assert!(asked.get(), "Orbitdesk was to be closed first");
        assert_eq!(fs::read(&file).unwrap(), b"new");
        assert!(beside(&file, ".old").exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn installing_at_once_after_a_removal_keeps_the_new_uninstaller() {
        let dir = scratch("again");
        let un = dir.join("uninstall.exe");
        // Left by a removal whose late command never ran.
        fs::write(beside(&un, ".gone-1"), b"old").unwrap();
        // The uninstaller removes, running from its own file.
        fs::copy(system32("ping.exe"), &un).unwrap();
        let mut removing = Command::new(&un).args(["-n", "60", "127.0.0.1"]).creation_flags(NO_WINDOW).stdout(Stdio::null()).spawn().unwrap();
        let mut late = leave(&dir).unwrap();
        // It exits, and Orbitdesk is installed again before the late command
        // runs.
        let _ = removing.kill();
        let _ = removing.wait();
        put_closing(&un, b"new", || panic!("nothing holds the name")).unwrap();
        late.wait().unwrap();
        assert_eq!(fs::read(&un).unwrap(), b"new");
        let found: Vec<_> = fs::read_dir(&dir).unwrap().map(|entry| entry.unwrap().file_name()).collect();
        assert_eq!(found, ["uninstall.exe"], "nothing moved aside is left");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_removal_alone_takes_the_uninstaller_and_the_empty_folder() {
        let dir = scratch("leave");
        fs::write(dir.join("uninstall.exe"), b"old").unwrap();
        leave(&dir).unwrap().wait().unwrap();
        assert!(!dir.exists());
    }

    /// That `late` ends by itself, well before it would give up.
    fn ends(mut late: Child) {
        let end = Instant::now() + Duration::from_secs(30);
        while late.try_wait().unwrap().is_none() {
            assert!(Instant::now() < end, "the late command goes on");
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    #[test]
    fn the_late_command_waits_for_the_uninstaller_to_end() {
        // With a name `cmd` could trip over.
        let dir = scratch("read (1) & %i");
        let un = dir.join("uninstall.exe");
        fs::copy(system32("ping.exe"), &un).unwrap();
        // It runs for some five seconds more, as while its last message is read.
        let mut removing = Command::new(&un).args(["-n", "6", "127.0.0.1"]).creation_flags(NO_WINDOW).stdout(Stdio::null()).spawn().unwrap();
        let late = leave(&dir).unwrap();
        std::thread::sleep(Duration::from_secs(4));
        assert!(removing.try_wait().unwrap().is_none());
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1, "still running from it");
        removing.wait().unwrap();
        ends(late);
        assert!(!dir.exists());
    }

    #[test]
    fn what_could_not_move_aside_is_tried_once() {
        let dir = scratch("once");
        let un = dir.join("uninstall.exe");
        fs::write(&un, b"old").unwrap();
        // Held so that it can be neither renamed nor deleted.
        let held = fs::OpenOptions::new().read(true).share_mode(FILE_SHARE_READ).open(&un).unwrap();
        ends(leave(&dir).unwrap());
        assert!(un.exists());
        drop(held);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_folder_taken_while_still_empty_is_made_again() {
        let dir = scratch("taken");
        fs::remove_dir(&dir).unwrap();
        put_closing(&dir.join("orbitdesk.exe"), b"new", || {}).unwrap();
        assert_eq!(fs::read(dir.join("orbitdesk.exe")).unwrap(), b"new");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn only_what_moved_aside_is_swept() {
        let dir = scratch("sweep");
        let ours = ["uninstall.exe.gone-123", "Uninstall.EXE.gone-4"];
        let theirs = ["uninstall.exe.gone-", "uninstall.exe.gone-1.txt", "uninstall.exe.gone-x", "mine.exe.gone-1", "uninstall.exe"];
        for name in ours.iter().chain(&theirs) {
            fs::write(dir.join(name), b"x").unwrap();
        }
        fs::create_dir(dir.join("uninstall.exe.gone-9")).unwrap();
        sweep(&dir);
        for name in ours {
            assert!(!dir.join(name).exists(), "{name}");
        }
        for name in theirs {
            assert!(dir.join(name).exists(), "{name}");
        }
        assert!(dir.join("uninstall.exe.gone-9").is_dir());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn goes_over_what_is_installed_already() {
        let dir = scratch("folder");
        let default = dir.join("default");
        assert_eq!(folder(None, default.clone()), default);
        assert_eq!(folder(Some(dir.clone()), default.clone()), dir);
        // What was written down and is gone counts for nothing.
        assert_eq!(folder(Some(dir.join("gone")), default.clone()), default);
        // And a folder is the same however it was written down.
        let written = dir.display().to_string();
        for spelled in [format!(r"{written}\"), format!(r"\\?\{written}"), written.to_uppercase(), written.replace('\\', "/")] {
            assert!(same_dir(Some(PathBuf::from(&spelled)), &dir), "{spelled}");
        }
        assert!(!same_dir(Some(default), &dir));
        assert!(!same_dir(None, &dir));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn knows_a_service_of_its_own_folder() {
        let dir = Path::new(r"C:\Users\A B\AppData\Local\Programs\Orbitdesk");
        assert!(runs_from(r#""C:\users\a b\appdata\local\programs\orbitdesk\ORBITDESK.EXE" service run --config-dir "x""#, dir));
        // As `service install` writes it.
        assert!(runs_from(r#""\\?\C:\Users\A B\AppData\Local\Programs\Orbitdesk\orbitdesk.exe" service run --config-dir "x""#, dir));
        assert!(runs_from(r#""\\?\UNC\server\homes\ab\orbitdesk.exe" service run"#, Path::new(r"\\server\homes\ab")));
        assert!(!runs_from(r#""\\?\C:\Program Files\Orbitdesk\orbitdesk.exe" service run"#, dir));
        assert!(!runs_from(r#""C:\Program Files\Orbitdesk\orbitdesk.exe" service run"#, dir));
    }
}

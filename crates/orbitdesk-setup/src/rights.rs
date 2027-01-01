//! Who may change what an install for everyone put on the computer.
//!
//! A program that has the whole of an administrator's rights without Windows
//! having asked for them (over ssh or WinRM, a deployment tool, the built-in
//! Administrator, UAC switched off) owns what it makes, and Program Files
//! writes that account down with full control. A service may not run from such
//! a place, so the installer gives the folder and its files to Administrators
//! and leaves them only what the folder above hands down.
//!
//! Nothing else is gone through: each is opened by its own name, a link or a
//! junction is left as it is, and what is handed down is not passed on to what
//! else lies in the folder.

use std::fs;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use windows::core::{BOOL, HSTRING, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, LocalFree, ERROR_ACCESS_DENIED, ERROR_SUCCESS, HLOCAL};
use windows::Win32::Security::Authorization::{ConvertStringSecurityDescriptorToSecurityDescriptorW, GetNamedSecurityInfoW, SDDL_REVISION_1, SE_FILE_OBJECT};
use windows::Win32::Security::{
    CreatePrivateObjectSecurityEx, DestroyPrivateObjectSecurity, GetSecurityDescriptorDacl, SetKernelObjectSecurity, SetSecurityDescriptorControl, ACL, DACL_SECURITY_INFORMATION, GENERIC_MAPPING,
    GROUP_SECURITY_INFORMATION, OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, SEF_AVOID_OWNER_CHECK, SEF_AVOID_PRIVILEGE_CHECK, SEF_DACL_AUTO_INHERIT, SE_DACL_AUTO_INHERIT_REQ,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION, FILE_ALL_ACCESS, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS,
    FILE_FLAG_OPEN_REPARSE_POINT, FILE_GENERIC_EXECUTE, FILE_GENERIC_READ, FILE_GENERIC_WRITE, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING, READ_CONTROL, WRITE_DAC,
    WRITE_OWNER,
};

const ADMINISTRATORS: &str = "S-1-5-32-544";

/// What an install puts in its folder.
const FILES: [&str; 5] = ["orbitdesk.exe", "uninstall.exe", "LICENSE.txt", "BeVietnamPro-OFL.txt", "orbitdesk.cfg"];
/// What one of them is called while it is written, or set aside.
const ENDS: [&str; 5] = ["", ".new", ".old", ".old1", ".old2"];

/// Whether `dir` is a folder that holds nothing but what an install puts there.
pub fn only_ours(dir: &Path) -> bool {
    let Ok(mut entries) = fs::read_dir(dir) else { return false };
    entries.all(|entry| {
        let Ok(entry) = entry else { return false };
        let found = entry.file_name().to_string_lossy().to_lowercase();
        let named = FILES.iter().any(|file| ENDS.iter().any(|end| found == format!("{}{end}", file.to_lowercase())));
        entry.file_type().is_ok_and(|kind| kind.is_file()) && (named || crate::ops::moved_aside(&found))
    })
}

/// Gives the files an install put in `dir`, and the folder itself when it is
/// the program's own, to Administrators. What can't be changed stays as it is:
/// the service looks for itself before it is set up.
pub fn make_right(dir: &Path, folder: bool) {
    make_right_for(dir, folder, ADMINISTRATORS);
}

fn make_right_for(dir: &Path, folder: bool, owner: &str) {
    // The folder first: the files take what it then hands down.
    if folder {
        let _ = own(dir, true, owner);
    }
    for file in FILES {
        for end in ENDS {
            let _ = own(&dir.join(format!("{file}{end}")), false, owner);
        }
    }
}

/// Makes `owner` the owner of one file or folder, with no entries but those the
/// folder above hands down.
fn own(path: &Path, folder: bool, owner: &str) -> windows::core::Result<()> {
    let refused = || windows::core::Error::from(ERROR_ACCESS_DENIED);
    let above = path.parent().ok_or_else(refused)?;
    let wide = |p: &Path| p.as_os_str().encode_wide().chain(Some(0)).collect::<Vec<u16>>();
    let (name, above) = (wide(path), wide(above));
    unsafe {
        // The link itself, not what it leads to.
        let handle = CreateFileW(
            PCWSTR(name.as_ptr()),
            (READ_CONTROL | WRITE_DAC | WRITE_OWNER).0,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            None,
            OPEN_EXISTING,
            FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS,
            None,
        )?;
        let done = (|| {
            let mut info = BY_HANDLE_FILE_INFORMATION::default();
            GetFileInformationByHandle(handle, &mut info)?;
            // A link, a junction, a folder where a file was meant, or a file
            // that has a second name somewhere else: not what was put here.
            if info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0
                || (info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY.0 != 0) != folder
                || (!folder && info.nNumberOfLinks != 1)
            {
                return Err(refused());
            }
            let mut parent = PSECURITY_DESCRIPTOR::default();
            let read = GetNamedSecurityInfoW(
                PCWSTR(above.as_ptr()),
                SE_FILE_OBJECT,
                OWNER_SECURITY_INFORMATION | GROUP_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
                None,
                None,
                None,
                None,
                &mut parent,
            );
            if read != ERROR_SUCCESS {
                return Err(read.into());
            }
            let done = hand_down(parent, folder, owner).and_then(|new| {
                let done = SetKernelObjectSecurity(handle, OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION, new);
                let _ = DestroyPrivateObjectSecurity(&new);
                done
            });
            LocalFree(Some(HLOCAL(parent.0)));
            done
        })();
        let _ = CloseHandle(handle);
        done
    }
}

/// What Windows would give something new of `owner`'s under a folder with
/// `parent`'s rights. To be destroyed with `DestroyPrivateObjectSecurity`.
unsafe fn hand_down(parent: PSECURITY_DESCRIPTOR, folder: bool, owner: &str) -> windows::core::Result<PSECURITY_DESCRIPTOR> {
    let mut creator = PSECURITY_DESCRIPTOR::default();
    ConvertStringSecurityDescriptorToSecurityDescriptorW(&HSTRING::from(format!("O:{owner}G:{owner}")), SDDL_REVISION_1, &mut creator, None)?;
    let mapping = GENERIC_MAPPING { GenericRead: FILE_GENERIC_READ.0, GenericWrite: FILE_GENERIC_WRITE.0, GenericExecute: FILE_GENERIC_EXECUTE.0, GenericAll: FILE_ALL_ACCESS.0 };
    let mut new = PSECURITY_DESCRIPTOR::default();
    let made = CreatePrivateObjectSecurityEx(Some(parent), Some(creator), &mut new, None, folder, SEF_DACL_AUTO_INHERIT | SEF_AVOID_OWNER_CHECK | SEF_AVOID_PRIVILEGE_CHECK, None, &mapping);
    LocalFree(Some(HLOCAL(creator.0)));
    made?;
    // With no list, or an empty one, where the folder above hands nothing down,
    // everybody or nobody could do anything: leave it as it is.
    let (mut present, mut defaulted, mut list) = (BOOL::default(), BOOL::default(), std::ptr::null_mut::<ACL>());
    let usable = GetSecurityDescriptorDacl(new, &mut present, &mut list, &mut defaulted).is_ok() && present.as_bool() && !list.is_null() && (*list).AceCount > 0;
    // Kept as handed down, so that what changes above later still arrives.
    let kept = SetSecurityDescriptorControl(new, SE_DACL_AUTO_INHERIT_REQ, SE_DACL_AUTO_INHERIT_REQ);
    if usable && kept.is_ok() {
        Ok(new)
    } else {
        let _ = DestroyPrivateObjectSecurity(&new);
        Err(ERROR_ACCESS_DENIED.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::process::CommandExt;
    use std::path::PathBuf;
    use std::process::Command;
    use windows::core::PWSTR;
    use windows::Win32::Security::Authorization::ConvertSecurityDescriptorToStringSecurityDescriptorW;

    /// A file's or folder's owner and entries, as Windows writes them.
    fn rights(path: &Path) -> String {
        let name: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        let what = OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION;
        unsafe {
            let mut descriptor = PSECURITY_DESCRIPTOR::default();
            assert_eq!(GetNamedSecurityInfoW(PCWSTR(name.as_ptr()), SE_FILE_OBJECT, what, None, None, None, None, &mut descriptor), ERROR_SUCCESS);
            let mut text = PWSTR::null();
            ConvertSecurityDescriptorToStringSecurityDescriptorW(descriptor, SDDL_REVISION_1, what, &mut text, None).unwrap();
            let rights = text.to_string().unwrap();
            LocalFree(Some(HLOCAL(text.0.cast())));
            LocalFree(Some(HLOCAL(descriptor.0)));
            rights
        }
    }

    fn owner_of(path: &Path) -> String {
        let all = rights(path);
        all[2..all.find("D:").unwrap()].to_string()
    }

    /// The entries alone, each "type;flags;rights;;;who".
    fn entries(path: &Path) -> Vec<String> {
        let all = rights(path);
        all[all.find("D:").unwrap()..].split('(').skip(1).map(|e| e.trim_end_matches(')').to_string()).collect()
    }

    /// Whether every entry came from the folder above, and more can still come.
    fn only_handed_down(path: &Path) -> bool {
        let all = rights(path);
        let flags = &all[all.find("D:").unwrap() + 2..all.find('(').unwrap()];
        flags.contains("AI") && !flags.contains('P') && entries(path).iter().all(|e| e.split(';').nth(1).is_some_and(|f| f.contains("ID")))
    }

    fn run(program: &str, args: &[&std::ffi::OsStr]) {
        let system = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32");
        let done = Command::new(system.join(program)).args(args).creation_flags(0x0800_0000).output().unwrap();
        assert!(done.status.success(), "{program}: {}", String::from_utf8_lossy(&done.stdout));
    }

    /// Everybody may do everything, by an entry of its own.
    fn open_to_all(path: &Path, how: &[&str]) {
        let mut args = vec![path.as_os_str()];
        args.extend(how.iter().map(std::ffi::OsStr::new));
        args.extend(["/grant", "*S-1-1-0:F"].map(std::ffi::OsStr::new));
        run("icacls.exe", &args);
    }

    fn junction(at: &Path, to: &Path) {
        run("cmd.exe", &["/C", "mklink", "/J"].map(std::ffi::OsStr::new).into_iter().chain([at.as_os_str(), to.as_os_str()]).collect::<Vec<_>>());
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("orbitdesk-setup-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// An install as a program with the whole of an administrator's rights
    /// leaves it, with a file that isn't ours beside it.
    fn made_by_such_a_program(root: &Path) -> PathBuf {
        let dir = root.join("Orbitdesk");
        fs::create_dir(&dir).unwrap();
        for file in ["orbitdesk.exe", "uninstall.exe", "LICENSE.txt", "mine.txt"] {
            fs::write(dir.join(file), file).unwrap();
        }
        open_to_all(&dir, &[]);
        open_to_all(&dir.join("orbitdesk.exe"), &[]);
        // One that takes nothing from above any more.
        open_to_all(&dir.join("uninstall.exe"), &["/inheritance:r"]);
        open_to_all(&dir.join("mine.txt"), &[]);
        dir
    }

    #[test]
    fn a_folder_and_its_files_get_only_what_the_folder_above_hands_down() {
        let root = scratch("rights");
        let dir = made_by_such_a_program(&root);
        assert!(!only_handed_down(&dir.join("uninstall.exe")));
        let foreign = rights(&dir.join("mine.txt"));
        // Whoever makes a file here is one it may be given to without an
        // administrator's rights.
        fs::create_dir(root.join("new")).unwrap();
        let owner = owner_of(&root.join("new"));

        make_right_for(&dir, true, &owner);

        for file in ["", "orbitdesk.exe", "uninstall.exe", "LICENSE.txt"] {
            let path = dir.join(file);
            assert!(only_handed_down(&path), "{file}: {}", rights(&path));
            assert_eq!(owner_of(&path), owner, "{file}");
        }
        // As a folder and a file made there now have it.
        assert_eq!(entries(&dir), entries(&root.join("new")));
        fs::write(dir.join("new.txt"), "new").unwrap();
        assert_eq!(entries(&dir.join("orbitdesk.exe")), entries(&dir.join("new.txt")));
        // What isn't ours is as it was.
        assert_eq!(rights(&dir.join("mine.txt")), foreign);
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_folder_that_is_not_its_own_keeps_its_rights() {
        let root = scratch("not-own");
        let dir = made_by_such_a_program(&root);
        run("icacls.exe", &[dir.as_os_str(), "/grant".as_ref(), "*S-1-1-0:(OI)(CI)F".as_ref()]);
        let before = rights(&dir);
        let owner = owner_of(&dir);

        make_right_for(&dir, false, &owner);

        assert_eq!(rights(&dir), before);
        // Our files in it have only what it hands down.
        assert!(only_handed_down(&dir.join("orbitdesk.exe")));
        assert!(entries(&dir.join("orbitdesk.exe")).iter().any(|e| e.ends_with(";WD")));
        assert!(only_handed_down(&dir.join("uninstall.exe")));
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn links_and_second_names_are_not_followed() {
        let root = scratch("links");
        let elsewhere = root.join("elsewhere");
        fs::create_dir(&elsewhere).unwrap();
        fs::write(elsewhere.join("orbitdesk.exe"), "theirs").unwrap();
        open_to_all(&elsewhere, &[]);
        open_to_all(&elsewhere.join("orbitdesk.exe"), &[]);
        let before = (rights(&elsewhere), rights(&elsewhere.join("orbitdesk.exe")));
        assert!(!only_handed_down(&elsewhere.join("orbitdesk.exe")));
        let owner = owner_of(&elsewhere);

        // The folder itself a junction: neither it nor what it leads to. The
        // files are reached through it, as the installer wrote them there.
        junction(&root.join("link"), &elsewhere);
        make_right_for(&root.join("link"), true, &owner);
        assert_eq!(rights(&elsewhere), before.0);
        assert!(only_handed_down(&elsewhere.join("orbitdesk.exe")));

        // A junction where a file should be, and a file with a second name.
        let dir = root.join("Orbitdesk");
        fs::create_dir(&dir).unwrap();
        junction(&dir.join("orbitdesk.cfg"), &elsewhere);
        fs::write(root.join("outside.txt"), "outside").unwrap();
        open_to_all(&root.join("outside.txt"), &[]);
        fs::hard_link(root.join("outside.txt"), dir.join("LICENSE.txt")).unwrap();
        let outside = rights(&root.join("outside.txt"));
        let theirs = rights(&elsewhere.join("orbitdesk.exe"));
        make_right_for(&dir, true, &owner);
        assert_eq!((rights(&elsewhere), rights(&elsewhere.join("orbitdesk.exe"))), (before.0, theirs));
        assert_eq!(rights(&root.join("outside.txt")), outside);

        // The junctions first: removing them leaves what they lead to.
        fs::remove_dir(root.join("link")).unwrap();
        fs::remove_dir(dir.join("orbitdesk.cfg")).unwrap();
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn administrators_are_given_what_an_administrator_installs() {
        // Only an administrator may hand something to Administrators.
        if !crate::ops::is_admin() {
            return;
        }
        let root = scratch("admins");
        let dir = made_by_such_a_program(&root);
        make_right(&dir, true);
        for file in ["", "orbitdesk.exe", "uninstall.exe", "LICENSE.txt"] {
            assert_eq!(owner_of(&dir.join(file)), "BA", "{file}");
            assert!(only_handed_down(&dir.join(file)));
        }
        assert_ne!(owner_of(&dir.join("mine.txt")), "");
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_folder_of_its_own_holds_nothing_but_what_was_installed() {
        let dir = scratch("only");
        assert!(only_ours(&dir));
        for file in ["Orbitdesk.EXE", "uninstall.exe", "LICENSE.txt", "BeVietnamPro-OFL.txt", "orbitdesk.cfg", "orbitdesk.exe.old1"] {
            fs::write(dir.join(file), file).unwrap();
        }
        assert!(only_ours(&dir));
        fs::write(dir.join("mine.txt"), "mine").unwrap();
        assert!(!only_ours(&dir));
        fs::remove_file(dir.join("mine.txt")).unwrap();
        fs::create_dir(dir.join("more")).unwrap();
        assert!(!only_ours(&dir));
        assert!(!only_ours(&dir.join("gone")));
        fs::remove_dir_all(&dir).unwrap();
    }
}

//! Who may change a program that Windows runs with more rights than the person
//! at the computer has: the service's.

use std::{
    os::windows::ffi::OsStrExt,
    path::{Component, Path, Prefix},
};

use windows::{
    core::{PCWSTR, PWSTR},
    Win32::{
        Foundation::{LocalFree, ERROR_SUCCESS, HLOCAL},
        Security::{
            Authorization::{ConvertSidToStringSidW, GetNamedSecurityInfoW, SE_FILE_OBJECT},
            GetAce, ACCESS_ALLOWED_ACE, ACL, DACL_SECURITY_INFORMATION, INHERIT_ONLY_ACE, OWNER_SECURITY_INFORMATION,
            PSECURITY_DESCRIPTOR, PSID,
        },
    },
};

/// SYSTEM, Administrators and TrustedInstaller.
const ADMINS: [&str; 3] = ["S-1-5-18", "S-1-5-32-544", "S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464"];
/// Nobody signs in with these: they stand for the owner, who is looked at too.
const OWNER: [&str; 2] = ["S-1-3-0", "S-1-3-4"];

// The rights that let somebody put another program in its place.
const WRITE: u32 = 0x2; // a file's data, or a new file in a folder
const ADD: u32 = 0x4; // more data, or a new folder in a folder
const DELETE_CHILD: u32 = 0x40;
const DELETE: u32 = 0x0001_0000;
const CHANGE_RIGHTS: u32 = 0x0004_0000 | 0x0008_0000; // WRITE_DAC, WRITE_OWNER
const GENERIC_ALL: u32 = 0x1000_0000;
const GENERIC_WRITE: u32 = 0x4000_0000;

/// Whether anybody but SYSTEM, Administrators and TrustedInstaller can change
/// what runs as `program`: the file; its folder, where a library put beside it
/// would be loaded; or a folder above, which could be moved away and another
/// put there. What can't be read counts as yes.
pub fn others_can_change(program: &Path) -> bool {
    let Ok(program) = std::fs::canonicalize(program) else { return true };
    // What is on a share is for its server to say.
    if matches!(program.components().next(), Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::UNC(..) | Prefix::VerbatimUNC(..))) {
        return true;
    }
    program.ancestors().enumerate().any(|(above, path)| {
        let rights = match above {
            0 => WRITE | ADD | DELETE | CHANGE_RIGHTS | GENERIC_ALL | GENERIC_WRITE,
            1 => WRITE | ADD | DELETE_CHILD | DELETE | CHANGE_RIGHTS | GENERIC_ALL | GENERIC_WRITE,
            // A drive's own root can't be taken away.
            _ if path.parent().is_none() => DELETE_CHILD | CHANGE_RIGHTS | GENERIC_ALL,
            _ => DELETE_CHILD | DELETE | CHANGE_RIGHTS | GENERIC_ALL,
        };
        !only_admins(path, rights)
    })
}

/// Whether none of `rights` to this file or folder is anybody else's.
fn only_admins(path: &Path, rights: u32) -> bool {
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut owner = PSID::default();
    let mut list: *mut ACL = std::ptr::null_mut();
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    let read = unsafe {
        GetNamedSecurityInfoW(
            PCWSTR(wide.as_ptr()),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
            Some(&mut owner),
            None,
            Some(&mut list),
            None,
            &mut descriptor,
        )
    };
    if read != ERROR_SUCCESS {
        return false;
    }
    // With no list at all everybody may do everything. The owner can always
    // change the rights.
    let only = !list.is_null()
        && ADMINS.contains(&name(owner).as_str())
        && (0..u32::from(unsafe { (*list).AceCount })).all(|n| {
            let mut entry = std::ptr::null_mut();
            if unsafe { GetAce(list, n, &mut entry) }.is_err() {
                return false;
            }
            let entry = unsafe { &*(entry as *const ACCESS_ALLOWED_ACE) };
            // Only the allowing entries give anything (0, and 9 with a
            // condition), and one for the folder's contents alone says nothing
            // of the folder: each of those is looked at itself.
            if !matches!(entry.Header.AceType, 0 | 9) || u32::from(entry.Header.AceFlags) & INHERIT_ONLY_ACE.0 != 0 || entry.Mask & rights == 0 {
                return true;
            }
            let who = name(PSID(std::ptr::addr_of!(entry.SidStart) as *mut _));
            ADMINS.contains(&who.as_str()) || OWNER.contains(&who.as_str())
        });
    unsafe { LocalFree(Some(HLOCAL(descriptor.0))) };
    only
}

/// A security identifier as it is written, like "S-1-5-18".
pub(crate) fn name(sid: PSID) -> String {
    let mut text = PWSTR::null();
    if unsafe { ConvertSidToStringSidW(sid, &mut text) }.is_err() {
        return String::new();
    }
    let name = unsafe { text.to_string() }.unwrap_or_default();
    unsafe { LocalFree(Some(HLOCAL(text.0.cast()))) };
    name
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_administrators_change_what_lies_in_windows_and_program_files() {
        assert!(!others_can_change(&crate::actions::system_program("cmd.exe")));
        let shared = Path::new(&std::env::var_os("ProgramFiles").unwrap()).join("Common Files");
        assert!(!others_can_change(&shared));

        let dir = std::env::temp_dir().join(format!("orbitdesk-rights-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let program = dir.join("orbitdesk.exe");
        std::fs::write(&program, b"not a program").unwrap();
        assert!(others_can_change(&program));
        std::fs::remove_dir_all(&dir).unwrap();
        // Gone, it can't be vouched for.
        assert!(others_can_change(&program));
    }
}

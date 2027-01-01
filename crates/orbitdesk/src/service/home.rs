//! Where the Windows service keeps this computer's settings: its ID, its
//! private key, its secret at the server and the check value of its password.
//!
//! A person who sets the service up shares their own settings with it. A
//! service set up with no person behind it (the .msi or the installer run by
//! SYSTEM) keeps them in SYSTEM's own profile, which only SYSTEM and
//! administrators can open. Never in the Default profile, which every account
//! may read and Windows copies into each new one, nor in the Public one.

use std::{
    ffi::OsString,
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
};

use anyhow::{anyhow, Context, Result};
use windows::{
    core::{HSTRING, PWSTR},
    Win32::{
        Foundation::{CloseHandle, HANDLE},
        Security::{GetTokenInformation, TokenUser, TOKEN_QUERY, TOKEN_USER},
        System::{
            Environment::ExpandEnvironmentStringsW,
            Threading::{GetCurrentProcess, OpenProcessToken},
        },
        UI::Shell::GetDefaultUserProfileDirectoryW,
    },
};
use winreg::{enums::HKEY_LOCAL_MACHINE, RegKey};

const SYSTEM: &str = "S-1-5-18";

/// Whose folders Windows says are whose.
pub struct Profiles {
    /// The Default and the Public profile.
    pub shared: Vec<PathBuf>,
    /// People's, as Windows lists them.
    pub people: Vec<PathBuf>,
    /// The settings folder in SYSTEM's own profile.
    pub system: PathBuf,
}

impl Profiles {
    pub fn read() -> Result<Profiles> {
        let mut shared = vec![default_profile()?];
        shared.extend(dirs::public_dir());
        let list = RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList")
            .context("can't read the list of profiles")?;
        let (mut people, mut system) = (Vec::new(), None);
        for sid in list.enum_keys().flatten() {
            let Ok(path) = list.open_subkey(&sid).and_then(|k| k.get_value::<String, _>("ProfileImagePath")) else { continue };
            let path = PathBuf::from(expand(&path));
            if sid == SYSTEM {
                system = Some(path);
            } else if sid.starts_with("S-1-5-21-") || sid.starts_with("S-1-12-1-") {
                // Accounts of this computer or a domain, and of Microsoft Entra.
                people.push(path);
            }
        }
        let system = system.context("Windows doesn't list SYSTEM's profile")?.join(r"AppData\Roaming\orbitdesk");
        Ok(Profiles { shared, people, system })
    }

    /// Whether others can read what lies in `folder`: it is in a profile that
    /// is everybody's.
    pub fn readable(&self, folder: &Path) -> bool {
        self.shared.iter().any(|base| within(folder, base))
    }
}

fn default_profile() -> Result<PathBuf> {
    let mut text = [0u16; 512];
    let mut length = text.len() as u32;
    unsafe { GetDefaultUserProfileDirectoryW(Some(PWSTR(text.as_mut_ptr())), &mut length) }.context("can't tell where the Default profile is")?;
    let end = text.iter().position(|&c| c == 0).unwrap_or(text.len());
    Ok(OsString::from_wide(&text[..end]).into())
}

/// A path as the registry writes it, with the system's own folders put in.
fn expand(text: &str) -> OsString {
    let text = HSTRING::from(text);
    let mut out = [0u16; 512];
    let length = unsafe { ExpandEnvironmentStringsW(&text, Some(&mut out)) } as usize;
    if length == 0 || length > out.len() {
        return OsString::from_wide(&text);
    }
    OsString::from_wide(&out[..length - 1])
}

/// Whether this program runs as SYSTEM.
pub fn as_system() -> bool {
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        // A TOKEN_USER and the identifier it points to, which is 68 bytes at most.
        let mut buffer = [0u64; 16];
        let mut length = 0;
        let read = GetTokenInformation(token, TokenUser, Some(buffer.as_mut_ptr().cast()), std::mem::size_of_val(&buffer) as u32, &mut length);
        let _ = CloseHandle(token);
        read.is_ok() && crate::rights::name((*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid) == SYSTEM
    }
}

#[derive(Debug, PartialEq)]
pub struct Choice {
    /// The service's settings folder.
    pub dir: PathBuf,
    /// Settings to move there first, from where others can read them.
    pub from: Option<PathBuf>,
}

/// `named` is the folder somebody said: `ORBITDESK_CONFIG_DIR`, the service
/// that is there, or whoever sets it up. Without one it is `own`, this
/// account's, which follows the environment and so may be anybody's.
pub fn choose(named: Option<PathBuf>, own: &Path, as_system: bool, profiles: &Profiles) -> Choice {
    let by_default = named.is_none();
    // The service starts in the system folder.
    let folder = super::in_full(&named.unwrap_or_else(|| own.to_path_buf()));
    let readable = profiles.readable(&folder);
    // Nobody said it, SYSTEM asks, and it is neither a person's nor in use: no
    // person is behind this.
    let nobody = by_default && as_system && !has_settings(&folder) && !profiles.people.iter().any(|base| within(&folder, base));
    if !readable && !nobody {
        return Choice { dir: folder, from: None };
    }
    // What a service uses moves with it. What was only found lying there
    // doesn't take the place of what SYSTEM has.
    let from = (readable && has_settings(&folder) && (!by_default || !has_settings(&profiles.system))).then_some(folder);
    Choice { dir: profiles.system.clone(), from }
}

fn has_settings(folder: &Path) -> bool {
    folder.join("config.json").is_file()
}

/// Whether `folder` is `base` or inside it.
fn within(folder: &Path, base: &Path) -> bool {
    let (folder, base) = (real(folder), real(base));
    let mut parts = folder.components();
    base.components().all(|of| parts.next().is_some_and(|part| part.as_os_str().eq_ignore_ascii_case(of.as_os_str())))
}

/// `path` as the disk has it, as far as it is there: no links, no short names.
fn real(path: &Path) -> PathBuf {
    for above in path.ancestors() {
        if let Ok(found) = std::fs::canonicalize(above) {
            return found.join(path.strip_prefix(above).unwrap_or(Path::new("")));
        }
    }
    path.to_path_buf()
}

/// Registers the service on the chosen folder with `register`, moving its
/// settings there first when they are where others can read them. The old files
/// go only once it is registered on the new folder. When they can't be moved it
/// is registered where they are; what comes back then is what to tell.
pub fn settle(chosen: Choice, mut register: impl FnMut(&Path) -> Result<()>) -> Result<Option<String>> {
    let Some(from) = chosen.from else {
        register(&chosen.dir)?;
        return Ok(None);
    };
    let to = chosen.dir;
    if let Err(e) = copy_settings(&from, &to) {
        register(&from)?;
        return Ok(Some(format!(
            "this computer's settings couldn't be moved to {}, so they are still in {}, where other accounts can read them ({e:#})",
            to.display(),
            from.display()
        )));
    }
    register(&to)?;
    Ok(remove_settings(&from).err().map(|e| {
        format!("this computer's settings are in {} now, but the old files, which other accounts can read, weren't all removed: {e:#}", to.display())
    }))
}

/// The notes of what a session left to undo, then the identity, which is whole
/// or not there at all. When it fails, what it copied is taken back.
fn copy_settings(from: &Path, to: &Path) -> Result<()> {
    std::fs::create_dir_all(to).with_context(|| format!("can't make {}", to.display()))?;
    let notes = from.join("undo.json");
    let noted = notes.is_file();
    if noted {
        copy(&notes, &to.join("undo.json"))?;
    }
    copy(&from.join("config.json"), &to.join("config.json")).inspect_err(|_| {
        if noted {
            let _ = std::fs::remove_file(to.join("undo.json"));
        }
    })
}

fn copy(from: &Path, to: &Path) -> Result<()> {
    let data = std::fs::read(from).with_context(|| format!("can't read {}", from.display()))?;
    let next = to.with_extension("tmp");
    crate::config::write_private(&next, &data)
        .and_then(|()| Ok(std::fs::rename(&next, to)?))
        .inspect_err(|_| {
            let _ = std::fs::remove_file(&next);
        })
        .with_context(|| format!("can't write {}", to.display()))
}

/// A file this program keeps in its settings folder.
fn is_ours(name: &str) -> bool {
    matches!(name, "config.json" | "config.tmp" | "config.lock" | "config.watch" | "host.lock" | "host.yield" | "undo.json" | "undo.json.new" | "undo.turn")
        || name.strip_prefix("undo-").and_then(|n| n.strip_suffix(".lock")).is_some_and(|pid| pid.parse::<u32>().is_ok())
}

/// Takes the program's own files out of `folder`, and the folder too when
/// nothing else is in it.
fn remove_settings(folder: &Path) -> Result<()> {
    let mut left = None;
    for entry in std::fs::read_dir(folder).with_context(|| format!("can't look into {}", folder.display()))? {
        let entry = entry?;
        // Files alone: not a folder or a link that has such a name.
        if entry.file_type()?.is_file() && entry.file_name().to_str().is_some_and(is_ours) {
            if let Err(e) = std::fs::remove_file(entry.path()) {
                left.get_or_insert(anyhow!("can't remove {}: {e}", entry.path().display()));
            }
        }
    }
    // Only when it is empty.
    let _ = std::fs::remove_dir(folder);
    left.map_or(Ok(()), Err)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A computer made of folders: its Default, Public, SYSTEM and one
    /// person's profile.
    struct Computer {
        root: PathBuf,
        profiles: Profiles,
    }

    impl Drop for Computer {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    impl Computer {
        fn new(name: &str) -> Computer {
            let root = std::env::temp_dir().join(format!("orbitdesk-home-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            for profile in ["Default", "Public", "Ann", "systemprofile"] {
                std::fs::create_dir_all(root.join(profile)).unwrap();
            }
            let profiles = Profiles {
                shared: vec![root.join("Default"), root.join("Public")],
                people: vec![root.join("Ann")],
                system: root.join(r"systemprofile\orbitdesk"),
            };
            Computer { root, profiles }
        }

        /// A settings folder under `profile`, with settings in it when `who` says whose.
        fn folder(&self, profile: &str, who: Option<&str>) -> PathBuf {
            let folder = self.root.join(profile).join("orbitdesk");
            if let Some(who) = who {
                std::fs::create_dir_all(&folder).unwrap();
                std::fs::write(folder.join("config.json"), who).unwrap();
            }
            folder
        }
    }

    fn held(folder: &Path) -> Option<String> {
        std::fs::read_to_string(folder.join("config.json")).ok()
    }

    #[test]
    fn a_person_s_settings_stay_theirs_and_nobody_s_go_to_system() {
        let pc = Computer::new("choice");
        let (p, system) = (&pc.profiles, pc.profiles.system.clone());
        let choice = |dir: &Path, from: Option<&Path>| Choice { dir: dir.to_path_buf(), from: from.map(Path::to_path_buf) };

        // A person, by themselves or through an installer that runs as SYSTEM
        // in their environment.
        let ann = pc.folder("Ann", None);
        assert_eq!(choose(None, &ann, false, p), choice(&ann, None));
        assert_eq!(choose(None, &ann, true, p), choice(&ann, None));
        // Another folder somebody chose.
        let chosen = pc.folder("chosen", None);
        assert_eq!(choose(Some(chosen.clone()), &ann, true, p), choice(&chosen, None));
        assert_eq!(choose(None, &chosen, false, p), choice(&chosen, None));
        // SYSTEM, in an environment that points at no person's folder.
        assert_eq!(choose(None, &chosen, true, p), choice(&system, None));
        assert_eq!(choose(None, &system, true, p), choice(&system, None));
        // One that is in use is somebody's, as a folder moved off the system drive.
        let moved = pc.folder("moved", Some("theirs"));
        assert_eq!(choose(None, &moved, true, p), choice(&moved, None));

        // Never the Default or the Public profile, whoever asks and however it is said.
        for (profile, as_system) in [("Default", true), ("Default", false), ("Public", true), ("Public", false)] {
            let there = pc.folder(profile, None);
            assert_eq!(choose(None, &there, as_system, p), choice(&system, None), "{profile}");
            assert_eq!(choose(Some(there.clone()), &ann, as_system, p), choice(&system, None), "{profile}");
        }
        // Also written another way.
        let shout = PathBuf::from(pc.folder("default", None).display().to_string().to_uppercase());
        assert_eq!(choose(Some(shout), &ann, false, p), choice(&system, None));
        // A name that only begins the same is another folder.
        let like = pc.folder("Default User Two", None);
        assert_eq!(choose(Some(like.clone()), &ann, false, p), choice(&like, None));
    }

    #[test]
    fn a_service_s_settings_move_from_where_others_can_read_them() {
        let pc = Computer::new("from");
        let (p, system, ann) = (&pc.profiles, pc.profiles.system.clone(), pc.folder("Ann", Some("hers")));
        let default = pc.folder("Default", Some("the service's"));
        let from_default = Choice { dir: system.clone(), from: Some(default.clone()) };
        assert_eq!(choose(Some(default.clone()), &ann, true, p), from_default);
        // Left there with no service: taken along.
        assert_eq!(choose(None, &default, true, p), from_default);

        std::fs::create_dir_all(&system).unwrap();
        std::fs::write(system.join("config.json"), "an older one").unwrap();
        // The service that is there uses the Default one: that computer is known by it.
        assert_eq!(choose(Some(default.clone()), &ann, true, p), from_default);
        // Only found lying there: SYSTEM's own stays.
        assert_eq!(choose(None, &default, true, p), Choice { dir: system, from: None });
    }

    #[test]
    fn the_old_files_go_once_the_service_is_on_the_new_ones() {
        let pc = Computer::new("move");
        let (old, new) = (pc.folder("Default", Some("the identity")), pc.profiles.system.clone());
        for file in ["config.tmp", "config.lock", "config.watch", "host.lock", "host.yield", "undo.json", "undo.turn", "undo-12.lock", "mine.txt"] {
            std::fs::write(old.join(file), file).unwrap();
        }
        std::fs::create_dir(old.join("undo.json.new")).unwrap();

        let mut registered = Vec::new();
        let chosen = Choice { dir: new.clone(), from: Some(old.clone()) };
        let left = settle(chosen, |folder| {
            // Both are whole while it is registered.
            assert_eq!((held(&old), held(folder)), (Some("the identity".into()), Some("the identity".into())));
            registered.push(folder.to_path_buf());
            Ok(())
        });
        assert_eq!(left.unwrap(), None);
        assert_eq!(registered, [new.clone()]);
        assert_eq!(std::fs::read_to_string(new.join("undo.json")).unwrap(), "undo.json");
        // What isn't ours stays, and so does the folder that holds it.
        let mut kept: Vec<_> = std::fs::read_dir(&old).unwrap().map(|e| e.unwrap().file_name()).collect();
        kept.sort();
        assert_eq!(kept, ["mine.txt", "undo.json.new"]);

        // With nothing else in it the folder goes; the profile stays.
        let old = pc.folder("Public", Some("the identity"));
        let chosen = Choice { dir: new, from: Some(old.clone()) };
        assert_eq!(settle(chosen, |_| Ok(())).unwrap(), None);
        assert!(!old.exists() && pc.root.join("Public").is_dir());
    }

    #[test]
    fn a_move_that_fails_leaves_the_old_one_working_and_says_so() {
        let pc = Computer::new("fails");
        let (old, new) = (pc.folder("Default", Some("the identity")), pc.profiles.system.clone());
        std::fs::write(old.join("undo.json"), "notes").unwrap();
        // Half way: the notes are copied, then the identity can't be written,
        // as a folder lies where it goes.
        std::fs::create_dir_all(new.join(r"config.json\in the way")).unwrap();

        let mut registered = Vec::new();
        let chosen = Choice { dir: new.clone(), from: Some(old.clone()) };
        let left = settle(chosen, |folder| {
            registered.push(folder.to_path_buf());
            Ok(())
        });
        let left = left.unwrap().expect("it says so");
        assert!(left.contains("still in") && left.contains("config.json"), "{left}");
        assert_eq!(registered, [old.clone()]);
        assert_eq!((held(&old), std::fs::read_to_string(old.join("undo.json")).unwrap()), (Some("the identity".into()), "notes".into()));
        assert!(!new.join("undo.json").exists() && !new.join("config.tmp").exists(), "what was copied is taken back");

        // The service can't be registered: nothing is taken out of the old folder.
        std::fs::remove_dir_all(new.join("config.json")).unwrap();
        let chosen = Choice { dir: new, from: Some(old.clone()) };
        assert!(settle(chosen, |_| Err(anyhow!("can't update the service"))).is_err());
        assert_eq!(held(&old), Some("the identity".into()));
    }

    /// What Windows itself says, on the computer that runs the test. Read only.
    #[test]
    fn windows_says_whose_folders_are_whose() {
        let profiles = Profiles::read().unwrap();
        let end = |path: &Path| path.display().to_string().to_ascii_lowercase();
        assert!(profiles.shared.iter().any(|p| end(p).ends_with(r"\default")), "{:?}", profiles.shared);
        assert!(end(&profiles.system).ends_with(r"\config\systemprofile\appdata\roaming\orbitdesk"), "{:?}", profiles.system);
        assert!(!end(&profiles.system).contains('%'));
        // Whoever runs this is a person, and their temporary folder is theirs alone.
        if !as_system() {
            let mine = dirs::home_dir().unwrap();
            assert!(profiles.people.iter().any(|p| within(&mine, p)), "{:?}", profiles.people);
            assert!(!profiles.readable(&mine));
        }
        assert!(profiles.readable(&profiles.shared[0].join(r"AppData\Roaming\orbitdesk")));
    }
}

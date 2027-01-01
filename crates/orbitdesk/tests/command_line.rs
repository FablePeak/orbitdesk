//! What the command line writes, run as the real program: it says so when the
//! Orbitdesk that is running would not take it over.

use std::{
    fs::{File, OpenOptions},
    path::Path,
    process::Command,
};

fn held(file: &Path) -> File {
    OpenOptions::new().create(true).truncate(false).read(true).write(true).open(file).unwrap()
}

fn orbitdesk(folder: &Path, args: &[&str]) -> (bool, String) {
    let ran = Command::new(env!("CARGO_BIN_EXE_orbitdesk")).args(args).env("ORBITDESK_CONFIG_DIR", folder).env_remove("ORBITDESK_SERVER").output().unwrap();
    let said = String::from_utf8_lossy(&ran.stdout).into_owned() + &String::from_utf8_lossy(&ran.stderr);
    (ran.status.success(), said)
}

#[test]
fn a_command_beside_a_running_program() {
    let folder = std::env::temp_dir().join(format!("orbitdesk-command-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    let password = || {
        let settings: serde_json::Value = serde_json::from_slice(&std::fs::read(folder.join("config.json")).unwrap()).unwrap();
        settings["permanent"].clone()
    };

    // Nothing runs.
    let (ok, said) = orbitdesk(&folder, &["set-password", "first"]);
    assert!(ok && said.contains("permanent password set"), "{said}");
    let first = password();
    assert!(first.is_array());

    // One that shares the computer, and watches nothing: a version from before.
    let sharing = held(&folder.join("host.lock"));
    sharing.lock().unwrap();
    for args in [&["set-password", "second"][..], &["direct-access", "off"], &["set-server", "ws://127.0.0.1:9"]] {
        let (ok, said) = orbitdesk(&folder, args);
        assert!(!ok && said.contains("not in effect"), "{args:?}: {said}");
    }

    // One of this version watches.
    let watching = held(&folder.join("config.watch"));
    watching.lock_shared().unwrap();
    let (ok, said) = orbitdesk(&folder, &["set-password", "third"]);
    assert!(ok && said.contains("permanent password set"), "{said}");
    assert!(password().is_array() && password() != first);
    let (ok, said) = orbitdesk(&folder, &["set-password", ""]);
    assert!(ok && said.contains("permanent password removed"), "{said}");
    assert!(password().is_null());

    drop((sharing, watching));
    let _ = std::fs::remove_dir_all(folder);
}

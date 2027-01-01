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

    // Every command that writes leaves what the others wrote.
    let line = folder.join("server.txt");
    std::fs::write(&line, "ws://127.0.0.1:11").unwrap();
    let line = line.display().to_string();
    let writing: [&[&str]; 8] = [
        &["set-server", "ws://127.0.0.1:9"],
        &["--config", "ws://127.0.0.1:10"],
        &["--import-config", &line],
        &["direct-access", "on"],
        &["direct-access", "off"],
        &["book", "add", "123456789", "--tag", "work"],
        &["book", "tag", "123456789", "home"],
        &["book", "remove", "123456789"],
    ];
    for args in writing {
        let (ok, said) = orbitdesk(&folder, args);
        assert!(ok, "{args:?}: {said}");
        assert_eq!(password(), first, "{args:?}");
    }

    // One that shares the computer, and watches nothing: a version from before.
    let sharing = held(&folder.join("host.lock"));
    sharing.lock().unwrap();
    let beside: [&[&str]; 6] = [
        &["set-password", "second"],
        &["direct-access", "off"],
        &["set-server", "ws://127.0.0.1:9"],
        &["--config", "ws://127.0.0.1:9"],
        &["--import-config", &line],
        &["book", "add", "123456789"],
    ];
    for args in beside {
        let (ok, said) = orbitdesk(&folder, args);
        assert!(!ok && said.contains("older version"), "{args:?}: {said}");
    }
    // Asking makes no mark that one of this version is running.
    assert!(!folder.join("config.watch").exists());

    // One of this version watches.
    let watching = held(&folder.join("config.watch"));
    watching.lock_shared().unwrap();
    let (ok, said) = orbitdesk(&folder, &["set-password", "third"]);
    assert!(ok && said.contains("permanent password set"), "{said}");
    assert!(password().is_array() && password() != first);
    let (ok, said) = orbitdesk(&folder, &["set-password", ""]);
    assert!(ok && said.contains("permanent password removed"), "{said}");
    assert!(password().is_null());

    // Gone beside one that runs: a command makes no new computer.
    std::fs::remove_file(folder.join("config.json")).unwrap();
    let (ok, said) = orbitdesk(&folder, &["set-password", "fourth"]);
    assert!(!ok && said.contains("settings file is gone"), "{said}");
    assert!(!folder.join("config.json").exists());

    drop((sharing, watching));
    let _ = std::fs::remove_dir_all(folder);
}

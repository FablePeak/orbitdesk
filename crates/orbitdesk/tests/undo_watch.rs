//! `orbitdesk undo-watch`, the process that undoes a session's changes, run as
//! the real program: it waits while the program it watches lives and acts
//! once that is gone. The note it acts on here changes nothing.

use std::{
    fs::OpenOptions,
    process::Command,
    time::{Duration, Instant},
};

#[test]
fn undo_watch_waits_for_the_program_it_watches_to_end() {
    let dir = std::env::temp_dir().join(format!("orbitdesk-undo-watch-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // The program watched, as number 1: this test holds its lock, as it would
    // while it lived.
    let alive = OpenOptions::new().create(true).truncate(false).read(true).write(true).open(dir.join("undo-1.lock")).unwrap();
    alive.lock().unwrap();
    // Input left switched off: on Linux by a start of the system that is over,
    // so no X server is asked; elsewhere there is nothing to switch on.
    let boot = if cfg!(target_os = "linux") { r#""a start long ago""# } else { "null" };
    let note = format!(r#"[{{"by":1,"boot":{boot},"server":null,"change":{{"what":"input","devices":[]}}}}]"#);
    std::fs::write(dir.join("undo.json"), note).unwrap();

    let mut watcher = Command::new(env!("CARGO_BIN_EXE_orbitdesk")).args(["undo-watch", "1"]).env("ORBITDESK_CONFIG_DIR", &dir).spawn().unwrap();
    std::thread::sleep(Duration::from_secs(1));
    assert!(watcher.try_wait().unwrap().is_none(), "it didn't wait");
    assert!(dir.join("undo.json").exists());

    drop(alive);
    let until = Instant::now() + Duration::from_secs(20);
    let status = loop {
        if let Some(status) = watcher.try_wait().unwrap() {
            break status;
        }
        if Instant::now() > until {
            let _ = watcher.kill();
            panic!("it waits still");
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    assert!(status.success(), "{status}");
    assert!(!dir.join("undo.json").exists() && !dir.join("undo-1.lock").exists());
    let _ = std::fs::remove_dir_all(dir);
}

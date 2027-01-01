//! `orbitdesk host`, run as the real program, is told the screen's real pixels
//! on scaled displays. It only waits here, for a lock this test holds: it
//! shares nothing.

#![cfg(windows)]

use std::{
    fs::OpenOptions,
    io::{BufRead, BufReader},
    os::windows::{io::AsRawHandle, process::CommandExt},
    process::{Child, Command, Stdio},
    sync::mpsc,
    time::Duration,
};
use windows::Win32::{
    Foundation::HANDLE,
    UI::HiDpi::{AreDpiAwarenessContextsEqual, GetDpiAwarenessContextForProcess, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2},
};

/// No console window for the program.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Ended however the test goes.
struct Host(Child);

impl Drop for Host {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn a_host_without_a_window_sees_each_display_s_real_pixels() {
    let dir = std::env::temp_dir().join(format!("orbitdesk-host-dpi-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // Somebody else shares this computer, as far as the host can tell.
    let taken = OpenOptions::new().create(true).truncate(false).read(true).write(true).open(dir.join("host.lock")).unwrap();
    taken.lock().unwrap();
    for args in [&["host"][..], &["host", "--service"]] {
        let program = Command::new(env!("CARGO_BIN_EXE_orbitdesk"))
            .args(args)
            .env("ORBITDESK_CONFIG_DIR", &dir)
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .unwrap();
        let mut host = Host(program);
        // It says it waits: everything before that has run.
        let said = BufReader::new(host.0.stderr.take().unwrap());
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(said.lines().map_while(Result::ok).any(|l| l.starts_with("waiting:")));
        });
        assert_eq!(rx.recv_timeout(Duration::from_secs(30)), Ok(true), "{args:?} never waited");
        // SAFETY: the handle is the child's, open while `host` lives.
        let aware = unsafe {
            let context = GetDpiAwarenessContextForProcess(HANDLE(host.0.as_raw_handle()));
            AreDpiAwarenessContextsEqual(context, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2).as_bool()
        };
        assert!(aware, "{args:?} is told scaled sizes");
    }
    drop(taken);
    let _ = std::fs::remove_dir_all(dir);
}

//! Block user input: while a controller holds it, the mouse and keyboard of
//! the person at this computer do nothing, and the controller's own input
//! (which this app injects) still works.
//!
//! * Windows: low-level keyboard and mouse hooks drop every event that
//!   wasn't injected. Ctrl+Alt+Del still reaches Windows, which is the way
//!   out for the person at the computer.
//! * Linux (X11): the physical keyboards and pointers are switched off with
//!   XInput 2's "Device Enabled" property, and switched back on after. The
//!   XTEST devices the controller's input goes through stay on. The X server
//!   keeps them off when this program is killed, so they are written down
//!   first and switched on by `leftovers`.
//! * macOS: an event tap drops every keyboard and mouse event that another
//!   process posted (the person's own), and lets this app's through. It needs
//!   the Accessibility permission, which controlling this Mac already needs.
//!
//! Wayland has no way for an app to do this, so there it's refused.
//!
//! Input stays blocked while any session holds a [`Guard`].

use anyhow::Result;
use std::sync::Mutex;
use tracing::info;

static STATE: Mutex<Option<(usize, imp::Blocker)>> = Mutex::new(None);

/// Keeps input blocked until dropped.
pub struct Guard(());

impl Drop for Guard {
    fn drop(&mut self) {
        let mut st = STATE.lock().unwrap();
        if let Some((n, _)) = st.as_mut() {
            *n -= 1;
            if *n == 0 {
                if let Some((_, b)) = st.take() {
                    b.stop();
                }
                info!("user input unblocked");
            }
        }
    }
}

/// Switches on those of `devices` that are still off, on the X server
/// `server`: what a program that was killed left.
pub fn switch_on(server: Option<&str>, devices: &[(u16, String)]) -> Result<()> {
    #[cfg(target_os = "linux")]
    return imp::switch_on(server, devices);
    #[cfg(not(target_os = "linux"))]
    {
        // Elsewhere what blocks the input goes with the program that did it.
        let _ = (server, devices);
        Ok(())
    }
}

/// Lets go of the keys and buttons the X server `server` still holds down for
/// a program that was killed while pressing them.
pub fn let_go(server: Option<&str>) -> Result<()> {
    #[cfg(target_os = "linux")]
    return imp::let_go(server);
    #[cfg(not(target_os = "linux"))]
    {
        let _ = server;
        Ok(())
    }
}

/// Those of `switched` that are here under the same number and name, and off.
/// (A number can be another device's after one is unplugged.)
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn still_off(switched: &[(u16, String)], here: &[(u16, String, bool)]) -> Vec<u16> {
    let off = |&&(id, ref name): &&(u16, String)| here.iter().any(|(i, n, on)| *i == id && n == name && !on);
    switched.iter().filter(off).map(|(id, _)| *id).collect()
}

/// Block the person's input (or keep it blocked for one more session). Blocking.
pub fn enable() -> Result<Guard> {
    let mut st = STATE.lock().unwrap();
    match st.as_mut() {
        Some((n, _)) => *n += 1,
        None => {
            let b = imp::Blocker::start()?;
            *st = Some((1, b));
            info!("user input blocked");
        }
    }
    Ok(Guard(()))
}

#[cfg(target_os = "linux")]
mod imp {
    use anyhow::{anyhow, bail, Result};
    use x11rb::{
        connection::Connection,
        protocol::{
            xinput::{self, ConnectionExt as _, DeviceType, XIChangePropertyAux},
            xproto::{AtomEnum, ConnectionExt as _, PropMode},
        },
        rust_connection::RustConnection,
    };

    /// The devices switched off, to switch back on.
    pub struct Blocker {
        x: X,
        off: Vec<u16>,
    }

    /// A connection that can switch devices off and on.
    struct X {
        conn: RustConnection,
        enabled_atom: u32,
    }

    impl X {
        fn open(server: Option<&str>) -> Result<X> {
            let (conn, _) = x11rb::connect(server).map_err(|e| anyhow!("can't reach the X display: {e}"))?;
            conn.xinput_xi_query_version(2, 0)
                .map_err(|e| anyhow!("{e}"))?
                .reply()
                .map_err(|_| anyhow!("the X server has no XInput 2"))?;
            let enabled_atom = conn.intern_atom(false, b"Device Enabled")?.reply()?.atom;
            Ok(X { conn, enabled_atom })
        }

        /// Every device: its number, name, kind and whether it is on.
        fn devices(&self) -> Result<Vec<(u16, String, DeviceType, bool)>> {
            let devices = self.conn.xinput_xi_query_device(0u16)?.reply()?;
            Ok(devices.infos.into_iter().map(|d| (d.deviceid, String::from_utf8_lossy(&d.name).into_owned(), d.type_, d.enabled)).collect())
        }

        fn set(&self, id: u16, on: bool) -> Result<()> {
            xinput::xi_change_property(
                &self.conn,
                id,
                PropMode::REPLACE,
                self.enabled_atom,
                AtomEnum::INTEGER.into(),
                1,
                &XIChangePropertyAux::Data8(vec![on as u8]),
            )?
            .check()?;
            Ok(())
        }
    }

    pub fn switch_on(server: Option<&str>, devices: &[(u16, String)]) -> Result<()> {
        let x = X::open(server)?;
        let here: Vec<(u16, String, bool)> = x.devices()?.into_iter().map(|(id, name, _, on)| (id, name, on)).collect();
        for id in super::still_off(devices, &here) {
            x.set(id, true)?;
        }
        x.conn.flush()?;
        Ok(())
    }

    /// Injected input goes through X's XTEST devices, and what they hold down
    /// stays down after the program that pressed it is gone.
    pub fn let_go(server: Option<&str>) -> Result<()> {
        use x11rb::protocol::{xinput::InputStateData, xproto, xtest::ConnectionExt as _};
        let x = X::open(server)?;
        for (id, name, _, _) in x.devices()? {
            if !name.contains("XTEST") {
                continue;
            }
            let state = x.conn.xinput_query_device_state(id as u8)?.reply()?;
            for class in state.classes {
                let (release, down) = match class.data {
                    InputStateData::Key(k) => (xproto::KEY_RELEASE_EVENT, k.keys),
                    InputStateData::Button(b) => (xproto::BUTTON_RELEASE_EVENT, b.buttons),
                    _ => continue,
                };
                for code in (0..=255u8).filter(|&c| down[usize::from(c / 8)] & (1 << (c % 8)) != 0) {
                    x.conn.xtest_fake_input(release, code, 0, x11rb::NONE, 0, 0, 0)?.check()?;
                    tracing::info!("let go of a key or button a session had left down");
                }
            }
        }
        x.conn.flush()?;
        Ok(())
    }

    /// A physical keyboard or pointer: not one of X's own virtual devices,
    /// through which injected input arrives.
    pub(super) fn physical(name: &str, kind: DeviceType) -> bool {
        matches!(kind, DeviceType::SLAVE_KEYBOARD | DeviceType::SLAVE_POINTER)
            && !name.contains("XTEST")
            && !name.starts_with("Virtual core")
            && !name.contains("orbitdesk")
    }

    impl Blocker {
        pub fn start() -> Result<Blocker> {
            if crate::wayland::active() {
                bail!("blocking the mouse and keyboard isn't possible on Wayland");
            }
            // What a program that is gone left off would be missed here, and
            // lost to its note.
            crate::leftovers::undo_left();
            let x = X::open(None)?;
            let off: Vec<(u16, String)> =
                x.devices()?.into_iter().filter(|(_, name, kind, on)| *on && physical(name, *kind)).map(|(id, name, ..)| (id, name)).collect();
            // Written down first: they stay off when this program is killed.
            crate::leftovers::here().switching_off(&off)?;
            let mut b = Blocker { x, off: Vec::new() };
            for (id, _) in off {
                if let Err(e) = b.x.set(id, false) {
                    b.stop();
                    return Err(e);
                }
                b.off.push(id);
            }
            b.x.conn.flush()?;
            Ok(b)
        }

        pub fn stop(self) {
            let mut all = true;
            for &id in &self.off {
                if let Err(e) = self.x.set(id, true) {
                    tracing::warn!("can't switch input device {id} back on: {e:#}");
                    all = false;
                }
            }
            let _ = self.x.conn.flush();
            if all {
                crate::leftovers::here().switched_on();
            }
        }
    }
}

#[cfg(windows)]
mod imp {
    use anyhow::{anyhow, Result};
    use std::{sync::mpsc, thread::JoinHandle, time::Duration};
    use windows::Win32::{
        Foundation::{LPARAM, LRESULT, WPARAM},
        System::Threading::GetCurrentThreadId,
        UI::WindowsAndMessaging::*,
    };

    pub struct Blocker {
        thread_id: u32,
        thread: Option<JoinHandle<()>>,
    }

    unsafe extern "system" fn keyboard(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
        unsafe {
            if code == HC_ACTION as i32 {
                let k = &*(l.0 as *const KBDLLHOOKSTRUCT);
                if k.flags.0 & LLKHF_INJECTED.0 == 0 {
                    return LRESULT(1);
                }
            }
            CallNextHookEx(None, code, w, l)
        }
    }

    unsafe extern "system" fn mouse(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
        unsafe {
            if code == HC_ACTION as i32 {
                let m = &*(l.0 as *const MSLLHOOKSTRUCT);
                if m.flags & LLMHF_INJECTED == 0 {
                    return LRESULT(1);
                }
            }
            CallNextHookEx(None, code, w, l)
        }
    }

    impl Blocker {
        pub fn start() -> Result<Blocker> {
            let (tx, rx) = mpsc::channel::<Result<u32>>();
            let thread = std::thread::Builder::new().name("orbitdesk-block-input".into()).spawn(move || unsafe {
                let k = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard), None, 0);
                let m = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse), None, 0);
                let (k, m) = match (k, m) {
                    (Ok(k), Ok(m)) => (k, m),
                    (k, m) => {
                        let err = k.as_ref().err().or(m.as_ref().err()).map(|e| e.to_string()).unwrap_or_default();
                        if let Ok(k) = k {
                            let _ = UnhookWindowsHookEx(k);
                        }
                        if let Ok(m) = m {
                            let _ = UnhookWindowsHookEx(m);
                        }
                        let _ = tx.send(Err(anyhow!("can't block the mouse and keyboard: {err}")));
                        return;
                    }
                };
                let _ = tx.send(Ok(GetCurrentThreadId()));
                // The hooks run on this thread's message loop.
                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                let _ = UnhookWindowsHookEx(k);
                let _ = UnhookWindowsHookEx(m);
            })?;
            match rx.recv_timeout(Duration::from_secs(5)) {
                Ok(Ok(thread_id)) => Ok(Blocker { thread_id, thread: Some(thread) }),
                Ok(Err(e)) => Err(e),
                Err(_) => Err(anyhow!("blocking the mouse and keyboard didn't start")),
            }
        }

        pub fn stop(mut self) {
            unsafe {
                let _ = PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
            }
            if let Some(t) = self.thread.take() {
                let _ = t.join();
            }
        }
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use anyhow::{anyhow, Result};
    use std::{ffi::c_void, sync::mpsc, thread::JoinHandle, time::Duration};

    type CFMachPortRef = *mut c_void;
    type CFRunLoopRef = *mut c_void;
    type CFRunLoopSourceRef = *mut c_void;
    type CGEventRef = *mut c_void;
    type CGEventTapProxy = *mut c_void;
    type Callback = unsafe extern "C" fn(CGEventTapProxy, u32, CGEventRef, *mut c_void) -> CGEventRef;

    const SESSION_TAP: u32 = 1; // kCGSessionEventTap
    const HEAD_INSERT: u32 = 0; // kCGHeadInsertEventTap
    const DEFAULT_TAP: u32 = 0; // kCGEventTapOptionDefault
    const SOURCE_PID: u32 = 41; // kCGEventSourceUnixProcessID
    const TAP_DISABLED_BY_TIMEOUT: u32 = 0xFFFF_FFFE;
    const TAP_DISABLED_BY_USER: u32 = 0xFFFF_FFFF;
    /// Key down, key up, flags changed; mouse buttons, moves, drags, scroll.
    const MASK: u64 = (1 << 1) | (1 << 2) | (1 << 3) | (1 << 4) | (1 << 5) | (1 << 6) | (1 << 7) | (1 << 10) | (1 << 11) | (1 << 12) | (1 << 22) | (1 << 25) | (1 << 26) | (1 << 27);

    #[link(name = "ApplicationServices", kind = "framework")]
    unsafe extern "C" {
        fn CGEventTapCreate(tap: u32, place: u32, options: u32, mask: u64, callback: Callback, info: *mut c_void) -> CFMachPortRef;
        fn CGEventTapEnable(tap: CFMachPortRef, enable: bool);
        fn CGEventGetIntegerValueField(event: CGEventRef, field: u32) -> i64;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        static kCFRunLoopCommonModes: *const c_void;
        fn CFMachPortCreateRunLoopSource(alloc: *const c_void, port: CFMachPortRef, order: isize) -> CFRunLoopSourceRef;
        fn CFRunLoopGetCurrent() -> CFRunLoopRef;
        fn CFRunLoopAddSource(rl: CFRunLoopRef, source: CFRunLoopSourceRef, mode: *const c_void);
        fn CFRunLoopRun();
        fn CFRunLoopStop(rl: CFRunLoopRef);
        fn CFRelease(cf: *const c_void);
    }

    struct Tap(CFMachPortRef);

    unsafe extern "C" fn callback(_: CGEventTapProxy, kind: u32, event: CGEventRef, info: *mut c_void) -> CGEventRef {
        unsafe {
            if kind == TAP_DISABLED_BY_TIMEOUT || kind == TAP_DISABLED_BY_USER {
                // macOS switches a slow tap off; switch it back on.
                let tap = &*(info as *const Tap);
                CGEventTapEnable(tap.0, true);
                return event;
            }
            if CGEventGetIntegerValueField(event, SOURCE_PID) == std::process::id() as i64 {
                event
            } else {
                std::ptr::null_mut()
            }
        }
    }

    /// The run loop, handed back to stop it from another thread.
    struct RunLoop(CFRunLoopRef);
    unsafe impl Send for RunLoop {}

    pub struct Blocker {
        run_loop: RunLoop,
        thread: Option<JoinHandle<()>>,
    }

    impl Blocker {
        pub fn start() -> Result<Blocker> {
            let (tx, rx) = mpsc::channel::<Result<RunLoop>>();
            let thread = std::thread::Builder::new().name("orbitdesk-block-input".into()).spawn(move || unsafe {
                let tap = Box::into_raw(Box::new(Tap(std::ptr::null_mut())));
                let port = CGEventTapCreate(SESSION_TAP, HEAD_INSERT, DEFAULT_TAP, MASK, callback, tap as *mut c_void);
                if port.is_null() {
                    drop(Box::from_raw(tap));
                    let _ = tx.send(Err(anyhow!("blocking the mouse and keyboard needs the Accessibility permission for Orbitdesk")));
                    return;
                }
                (*tap).0 = port;
                let source = CFMachPortCreateRunLoopSource(std::ptr::null(), port, 0);
                let rl = CFRunLoopGetCurrent();
                CFRunLoopAddSource(rl, source, kCFRunLoopCommonModes);
                CGEventTapEnable(port, true);
                let _ = tx.send(Ok(RunLoop(rl)));
                CFRunLoopRun();
                CGEventTapEnable(port, false);
                CFRelease(source as *const c_void);
                CFRelease(port as *const c_void);
                drop(Box::from_raw(tap));
            })?;
            match rx.recv_timeout(Duration::from_secs(5)) {
                Ok(Ok(run_loop)) => Ok(Blocker { run_loop, thread: Some(thread) }),
                Ok(Err(e)) => Err(e),
                Err(_) => Err(anyhow!("blocking the mouse and keyboard didn't start")),
            }
        }

        pub fn stop(mut self) {
            unsafe { CFRunLoopStop(self.run_loop.0) };
            if let Some(t) = self.thread.take() {
                let _ = t.join();
            }
        }
    }
}

#[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
mod imp {
    pub struct Blocker;
    impl Blocker {
        pub fn start() -> anyhow::Result<Blocker> {
            anyhow::bail!("blocking the mouse and keyboard isn't supported on this system")
        }
        pub fn stop(self) {}
    }
}

#[cfg(test)]
mod tests_anywhere {
    use super::still_off;

    #[test]
    fn only_what_is_still_off_is_switched_on_again() {
        let switched = vec![(6, "a mouse".to_string()), (7, "a keyboard".to_string()), (8, "a pad".to_string()), (9, "a pen".to_string())];
        let here = vec![
            (6, "a mouse".to_string(), false),
            // Switched on since.
            (7, "a keyboard".to_string(), true),
            // The number is another's now; the pen was unplugged.
            (8, "a camera's button".to_string(), false),
        ];
        assert_eq!(still_off(&switched, &here), [6]);
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::imp::physical;
    use x11rb::protocol::xinput::DeviceType;

    #[test]
    fn only_physical_devices_are_switched_off() {
        assert!(physical("AT Translated Set 2 keyboard", DeviceType::SLAVE_KEYBOARD));
        assert!(physical("SynPS/2 Synaptics TouchPad", DeviceType::SLAVE_POINTER));
        assert!(!physical("Virtual core XTEST keyboard", DeviceType::SLAVE_KEYBOARD));
        assert!(!physical("Virtual core XTEST pointer", DeviceType::SLAVE_POINTER));
        assert!(!physical("Virtual core pointer", DeviceType::MASTER_POINTER));
        assert!(!physical("Power Button", DeviceType::MASTER_KEYBOARD));
    }

    /// Needs an X display (`DISPLAY=:99 cargo test -- --ignored`).
    #[test]
    #[ignore]
    fn blocks_and_unblocks_on_x11() {
        use x11rb::protocol::xinput::ConnectionExt as _;
        let states = || {
            let (c, _) = x11rb::connect(None).unwrap();
            c.xinput_xi_query_version(2, 0).unwrap().reply().unwrap();
            let r = c.xinput_xi_query_device(0u16).unwrap().reply().unwrap();
            r.infos
                .into_iter()
                .filter(|d| physical(&String::from_utf8_lossy(&d.name), d.type_))
                .map(|d| (String::from_utf8_lossy(&d.name).to_string(), d.enabled))
                .collect::<Vec<_>>()
        };
        let before = states();
        assert!(before.iter().all(|(_, on)| *on), "{before:?}");
        let g = super::enable().unwrap();
        let during = states();
        assert!(during.iter().all(|(_, on)| !*on), "{during:?}");
        drop(g);
        assert_eq!(states(), before);
        eprintln!("devices: {before:?}");
    }
}

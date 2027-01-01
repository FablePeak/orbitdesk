//! Privacy mode: the screen of the computer being controlled goes black for
//! anyone sitting at it, while the controller keeps seeing and using it.
//!
//! Each system does it its own way:
//! * Linux (X11): a black override-redirect window covers the screen and
//!   lets clicks through; screen capture then builds the picture from each
//!   window's own contents (the Composite extension), leaving that window out.
//! * Windows (10 2004 and later): a black topmost window marked
//!   `WDA_EXCLUDEFROMCAPTURE`, so screen capture never sees it.
//! * macOS: a black window at screen-saver level, made by a small JavaScript
//!   for Automation helper (osascript). The picture is what lies under it:
//!   macOS 15 and later capture a window whatever its sharing type says.
//!
//! The black covers the screen at all times: on a display added or moved and
//! on another size, by growing with it, and beforehand where this program
//! makes the change (a visitor's choice of resolution). It never shrinks.
//!
//! The mode stays on while any session holds a [`Guard`].

use anyhow::{anyhow, Result};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Mutex,
};
use tracing::info;

static ACTIVE: AtomicBool = AtomicBool::new(false);
static STATE: Mutex<Option<(usize, imp::Overlay)>> = Mutex::new(None);

/// Privacy mode is on (some session holds it). The X11 and macOS captures ask.
#[cfg_attr(not(any(target_os = "linux", target_os = "macos")), allow(dead_code))]
pub fn active() -> bool {
    ACTIVE.load(Ordering::Acquire)
}

/// Keeps privacy mode on until dropped.
pub struct Guard(());

impl Drop for Guard {
    fn drop(&mut self) {
        let mut st = STATE.lock().unwrap();
        if let Some((n, _)) = st.as_mut() {
            *n -= 1;
            if *n == 0 {
                ACTIVE.store(false, Ordering::Release);
                if let Some((_, o)) = st.take() {
                    o.close();
                }
                info!("privacy mode off");
            }
        }
    }
}

/// Turn privacy mode on (or keep it on for one more session). Blocking.
pub fn enable() -> Result<Guard> {
    let mut st = STATE.lock().unwrap();
    match st.as_mut() {
        Some((n, _)) => *n += 1,
        None => {
            let o = imp::Overlay::open()?;
            *st = Some((1, o));
            ACTIVE.store(true, Ordering::Release);
            info!("privacy mode on");
        }
    }
    Ok(Guard(()))
}

/// The capture to use while privacy mode is on (Windows needs none: it
/// leaves the black window out of the normal capture).
#[cfg(target_os = "linux")]
pub use imp::{cover, Grabber};
/// Before this program makes a display larger by so much.
#[cfg(windows)]
pub use imp::cover_growth;
/// Before this program makes a display so large.
#[cfg(target_os = "macos")]
pub use imp::cover_coming;
/// The picture while privacy mode is on: what lies under the black.
#[cfg(target_os = "macos")]
pub use imp::grab_under;

/// Left, top, right and bottom.
#[cfg_attr(not(windows), allow(dead_code))]
type Area = (i32, i32, i32, i32);

/// The black window's place: over the screen now and `more` beyond it on each
/// side, and over all it has covered before.
#[cfg_attr(not(windows), allow(dead_code))]
fn over(covered: Option<Area>, screen: Area, more: (i32, i32)) -> Area {
    let want = (screen.0 - more.0, screen.1 - more.1, screen.2 + more.0, screen.3 + more.1);
    covered.map_or(want, |c| (c.0.min(want.0), c.1.min(want.1), c.2.max(want.2), c.3.max(want.3)))
}

/// The macOS helper that draws the black, and what tells one left behind.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
mod helper {
    /// Black, borderless, above everything, ignored by the mouse, and left
    /// out of screen sharing; the capture takes what is under the first, which
    /// lies lowest and whose number it says. Two windows for each display: one of its size,
    /// and a larger spare where a display about to grow will reach. (With
    /// separate Spaces a window shows on one display only, so the spare alone
    /// wouldn't do.) They follow displays added and moved, and go when this
    /// program does, however it ends.
    pub const SCRIPT: &str = r#"
ObjC.import('Cocoa');
ObjC.import('stdlib');
ObjC.bindFunction('getppid', ['int', []]);
var parent = $.getppid();
var app = $.NSApplication.sharedApplication;
app.setActivationPolicy($.NSApplicationActivationPolicyAccessory);
var keep = [];
var level = Number($.NSScreenSaverWindowLevel) || 1000;
// The largest size a display is about to take.
var most = { width: 0, height: 0 };
function place(n, x, y, width, height) {
  var r = $.NSMakeRect(x, y, width, height);
  if (n == keep.length) {
    var w = $.NSWindow.alloc.initWithContentRectStyleMaskBackingDefer(r, $.NSWindowStyleMaskBorderless, $.NSBackingStoreBuffered, false);
    w.backgroundColor = $.NSColor.blackColor;
    // The first lies under the others, whatever is ordered later.
    w.level = level + (n == 0 ? 0 : 1);
    w.sharingType = $.NSWindowSharingNone;
    w.ignoresMouseEvents = true;
    w.collectionBehavior = $.NSWindowCollectionBehaviorCanJoinAllSpaces | $.NSWindowCollectionBehaviorStationary;
    w.orderFrontRegardless;
    keep.push(w);
    if (n == 0) { console.log('window ' + w.windowNumber); }
  }
  var o = keep[n].frame;
  if (o.origin.x != x || o.origin.y != y || o.size.width != width || o.size.height != height) {
    keep[n].setFrameDisplay(r, true);
  }
}
function cover() {
  var screens = $.NSScreen.screens;
  for (var i = 0; i < screens.count; i++) {
    var f = screens.objectAtIndex(i).frame;
    place(2 * i, f.origin.x, f.origin.y, f.size.width, f.size.height);
    // The spare covers a larger size from the top left corner or the bottom
    // left one, whichever stays where it is.
    var width = Math.max(2 * f.size.width, most.width);
    var height = Math.max(2 * f.size.height, most.height);
    place(2 * i + 1, f.origin.x, f.origin.y + f.size.height - height, width, 2 * height - f.size.height);
  }
}
var input = $.NSFileHandle.fileHandleWithStandardInput;
ObjC.registerSubclass({
  name: 'OrbitdeskCover',
  methods: {
    'tick:': {
      types: ['void', ['id']],
      implementation: function (timer) {
        var now = $.getppid();
        if (now != parent || now == 1) { $.exit(0); }
        cover();
      }
    },
    // A width and a height to come, or the end of the program's side.
    'told:': {
      types: ['void', ['id']],
      implementation: function (note) {
        var data = note.userInfo.objectForKey($.NSFileHandleNotificationDataItem);
        if (data.length == 0) { $.exit(0); }
        var words = $.NSString.alloc.initWithDataEncoding(data, $.NSUTF8StringEncoding).js.split(/\s+/);
        for (var i = 0; i + 1 < words.length; i += 2) {
          most.width = Math.max(most.width, Number(words[i]));
          most.height = Math.max(most.height, Number(words[i + 1]));
        }
        cover();
        input.readInBackgroundAndNotify;
      }
    }
  }
});
var me = $.OrbitdeskCover.alloc.init;
cover();
$.NSTimer.scheduledTimerWithTimeIntervalTargetSelectorUserInfoRepeats(0.1, me, 'tick:', $(), true);
try {
  $.NSNotificationCenter.defaultCenter.addObserverSelectorNameObject(me, 'told:', $.NSFileHandleReadCompletionNotification, input);
  input.readInBackgroundAndNotify;
} catch (e) {
  console.log('not told of sizes to come: ' + e);
}
app.run;
"#;

    /// The one of versions 0.1.0 to 0.1.2, which stays when its program is
    /// killed.
    pub const RELEASED: &str = r#"
ObjC.import('Cocoa');
var app = $.NSApplication.sharedApplication;
app.setActivationPolicy($.NSApplicationActivationPolicyAccessory);
var screens = $.NSScreen.screens;
var keep = [];
for (var i = 0; i < screens.count; i++) {
  var w = $.NSWindow.alloc.initWithContentRectStyleMaskBackingDefer(screens.objectAtIndex(i).frame, $.NSWindowStyleMaskBorderless, $.NSBackingStoreBuffered, false);
  w.backgroundColor = $.NSColor.blackColor;
  w.level = $.NSScreenSaverWindowLevel;
  w.sharingType = $.NSWindowSharingNone;
  w.ignoresMouseEvents = true;
  w.collectionBehavior = $.NSWindowCollectionBehaviorCanJoinAllSpaces | $.NSWindowCollectionBehaviorStationary;
  w.orderFrontRegardless;
  keep.push(w);
}
app.run;
"#;

    /// Of `ps`'s lines of pid, parent and program: the orphaned osascripts.
    pub fn orphans(ps: &str) -> Vec<u32> {
        ps.lines()
            .filter_map(|line| {
                let mut words = line.split_whitespace();
                let pid = words.next()?.parse().ok()?;
                (words.next()? == "1" && words.next()?.ends_with("osascript")).then_some(pid)
            })
            .collect()
    }

    /// Whether a command line, as `ps` writes it, runs one of the two scripts.
    pub fn ours(command: &str) -> bool {
        // `ps` may write a line break as \012; spacing says nothing.
        let plain = |s: &str| s.replace("\\012", "").split_whitespace().collect::<String>();
        let command = plain(command);
        [SCRIPT, RELEASED].iter().any(|script| command.contains(&plain(script)))
    }
}

/// Ends a black that a program which is gone left up: nothing of the other
/// systems' stays by itself. Only a helper of this user's, with no parent,
/// running this program's script.
pub fn clear_left() {
    #[cfg(target_os = "macos")]
    {
        let run = |program: &str, args: &[&str]| std::process::Command::new(program).args(args).output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
        for pid in helper::orphans(&run("/bin/ps", &["-x", "-o", "pid=,ppid=,comm="])) {
            let pid = pid.to_string();
            if helper::ours(&run("/bin/ps", &["-ww", "-o", "command=", "-p", &pid])) {
                info!("ending the black screen an earlier Orbitdesk left ({pid})");
                run("/bin/kill", &["-9", &pid]);
            }
        }
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use super::*;
    use std::{
        sync::Arc,
        thread::JoinHandle,
        time::{Duration, Instant},
    };
    use x11rb::{
        connection::Connection,
        protocol::{
            composite::{self, ConnectionExt as _},
            shape,
            xfixes::{self, ConnectionExt as _},
            xproto::{self, ConnectionExt as _, CreateWindowAux, EventMask, StackMode, WindowClass},
            Event,
        },
        rust_connection::RustConnection,
        wrapper::ConnectionExt as _,
    };

    /// The black window's id, so capture leaves it out.
    static WINDOW: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    /// How large it has been made. It only grows.
    static SIZE: Mutex<(u16, u16)> = Mutex::new((0, 0));

    /// Makes the black window at least this large.
    fn grow(conn: &impl Connection, win: u32, width: u32, height: u32) -> Result<()> {
        let mut size = SIZE.lock().unwrap();
        let (width, height) = (u16::try_from(width).unwrap_or(u16::MAX), u16::try_from(height).unwrap_or(u16::MAX));
        if width <= size.0 && height <= size.1 {
            return Ok(());
        }
        let to = (size.0.max(width), size.1.max(height));
        let place = xproto::ConfigureWindowAux::new().width(u32::from(to.0)).height(u32::from(to.1)).stack_mode(StackMode::ABOVE);
        conn.configure_window(win, &place)?.check()?;
        *size = to;
        Ok(())
    }

    /// Before this program makes the screen `width` x `height`: black there
    /// already when it does.
    pub fn cover(conn: &impl Connection, width: u32, height: u32) {
        let win = WINDOW.load(Ordering::Acquire);
        if win != 0 {
            if let Err(e) = grow(conn, win, width, height) {
                tracing::warn!("privacy mode: covering {width}x{height}: {e:#}");
            }
        }
    }

    pub struct Overlay {
        stop: Arc<AtomicBool>,
        thread: Option<JoinHandle<()>>,
    }

    impl Overlay {
        pub fn open() -> Result<Overlay> {
            if std::env::var("XDG_SESSION_TYPE").is_ok_and(|v| v == "wayland") || std::env::var_os("DISPLAY").is_none() {
                anyhow::bail!("privacy mode needs an X11 desktop on Linux (Wayland isn't supported yet)");
            }
            let (conn, screen) = x11rb::connect(None).map_err(|e| anyhow!("can't open the display: {e}"))?;
            for ext in [composite::X11_EXTENSION_NAME, xfixes::X11_EXTENSION_NAME, shape::X11_EXTENSION_NAME] {
                if x11rb::connection::RequestConnection::extension_information(&conn, ext).ok().flatten().is_none() {
                    anyhow::bail!("privacy mode needs the X server's {ext} extension");
                }
            }
            conn.composite_query_version(0, 4)?.reply()?;
            conn.xfixes_query_version(5, 0)?.reply()?;
            let root = conn.setup().roots[screen].clone();
            // Keep every window's contents off screen too, so capture can read
            // what the black window hides.
            conn.composite_redirect_subwindows(root.root, composite::Redirect::AUTOMATIC)?.check()?;
            let win = conn.generate_id()?;
            conn.create_window(
                x11rb::COPY_DEPTH_FROM_PARENT,
                win,
                root.root,
                0,
                0,
                root.width_in_pixels,
                root.height_in_pixels,
                0,
                WindowClass::INPUT_OUTPUT,
                x11rb::COPY_FROM_PARENT,
                &CreateWindowAux::new().override_redirect(1).background_pixel(root.black_pixel).event_mask(EventMask::EXPOSURE),
            )?
            .check()?;
            conn.change_property8(xproto::PropMode::REPLACE, win, xproto::AtomEnum::WM_NAME, xproto::AtomEnum::STRING, b"Orbitdesk privacy mode")?;
            // An empty input shape: clicks go through to the windows below,
            // so the controller's mouse keeps working.
            let region = conn.generate_id()?;
            conn.xfixes_create_region(region, &[])?;
            conn.xfixes_set_window_shape_region(win, shape::SK::INPUT, 0, 0, region)?;
            conn.xfixes_destroy_region(region)?;
            conn.map_window(win)?;
            conn.flush()?;
            *SIZE.lock().unwrap() = (root.width_in_pixels, root.height_in_pixels);
            WINDOW.store(win, Ordering::Release);
            let stop = Arc::new(AtomicBool::new(false));
            let st = stop.clone();
            let thread = std::thread::Builder::new().name("orbitdesk-privacy".into()).spawn(move || run(conn, root, win, st))?;
            Ok(Overlay { stop, thread: Some(thread) })
        }

        pub fn close(mut self) {
            self.stop.store(true, Ordering::Release);
            if let Some(t) = self.thread.take() {
                let _ = t.join();
            }
            WINDOW.store(0, Ordering::Release);
        }
    }

    fn run(conn: RustConnection, root: xproto::Screen, win: u32, stop: Arc<AtomicBool>) {
        const TEXT: &[u8] = b"This computer is being used remotely.";
        let font = conn.generate_id().ok();
        let gc = conn.generate_id().ok();
        if let (Some(font), Some(gc)) = (font, gc) {
            let _ = conn.open_font(font, b"fixed");
            let _ = conn.create_gc(gc, win, &xproto::CreateGCAux::new().foreground(0x8a8a8a).background(root.black_pixel).font(font));
        }
        // In the middle of the screen as it is.
        let draw = |conn: &RustConnection, screen: (u16, u16)| {
            if let Some(gc) = gc {
                let x = (screen.0 as i32 - TEXT.len() as i32 * 6) / 2;
                let _ = conn.image_text8(win, gc, x.max(0) as i16, screen.1 as i16 / 2, TEXT);
                let _ = conn.flush();
            }
        };
        let mut screen = (0, 0);
        let mut last_raise = Instant::now() - Duration::from_secs(1);
        while !stop.load(Ordering::Acquire) {
            // The screen may change at any time, and not only by this program:
            // a display added or moved, another size picked at this computer.
            if let Ok(Ok(g)) = conn.get_geometry(root.root).map(|c| c.reply()) {
                if (g.width, g.height) != screen {
                    screen = (g.width, g.height);
                    if let Err(e) = grow(&conn, win, u32::from(g.width), u32::from(g.height)) {
                        tracing::warn!("privacy mode: covering the screen: {e:#}");
                    }
                    // Wipes the words, and asks for them again.
                    let _ = conn.clear_area(true, win, 0, 0, 0, 0);
                    let _ = conn.flush();
                }
            }
            while let Ok(Some(ev)) = conn.poll_for_event() {
                if let Event::Expose(_) = ev {
                    draw(&conn, screen);
                }
            }
            // Stay above windows opened later.
            if last_raise.elapsed() > Duration::from_millis(250) {
                let _ = conn.configure_window(win, &xproto::ConfigureWindowAux::new().stack_mode(StackMode::ABOVE));
                let _ = conn.flush();
                last_raise = Instant::now();
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let _ = conn.destroy_window(win);
        let _ = conn.flush();
        // Closing the connection also ends the redirection it asked for.
    }

    /// Builds the screen picture from the windows' own contents, without the
    /// black window. One per capture thread.
    pub struct Grabber {
        conn: RustConnection,
        root: u32,
    }

    impl Grabber {
        pub fn new() -> Result<Grabber> {
            let (conn, screen) = x11rb::connect(None).map_err(|e| anyhow!("can't open the display: {e}"))?;
            let root = conn.setup().roots[screen].root;
            Ok(Grabber { conn, root })
        }

        /// The rectangle (in root coordinates) as it would look without the black window.
        pub fn grab(&self, x: i32, y: i32, w: u32, h: u32) -> Result<image::RgbaImage> {
            let skip = WINDOW.load(Ordering::Acquire);
            let mut img = image::RgbaImage::from_pixel(w, h, image::Rgba([0, 0, 0, 255]));
            let tree = self.conn.query_tree(self.root)?.reply()?;
            for &child in &tree.children {
                if child == skip {
                    continue;
                }
                let Ok(Ok(attr)) = self.conn.get_window_attributes(child).map(|c| c.reply()) else { continue };
                if attr.map_state != xproto::MapState::VIEWABLE || attr.class != WindowClass::INPUT_OUTPUT {
                    continue;
                }
                let Ok(Ok(g)) = self.conn.get_geometry(child).map(|c| c.reply()) else { continue };
                let (ww, wh) = (g.width as i32 + 2 * g.border_width as i32, g.height as i32 + 2 * g.border_width as i32);
                // The part of the window inside the rectangle.
                let (x0, y0) = ((g.x as i32).max(x), (g.y as i32).max(y));
                let (x1, y1) = ((g.x as i32 + ww).min(x + w as i32), (g.y as i32 + wh).min(y + h as i32));
                if x1 <= x0 || y1 <= y0 {
                    continue;
                }
                let pix = self.conn.generate_id()?;
                if self.conn.composite_name_window_pixmap(child, pix)?.check().is_err() {
                    continue;
                }
                let r = self
                    .conn
                    .get_image(xproto::ImageFormat::Z_PIXMAP, pix, (x0 - g.x as i32) as i16, (y0 - g.y as i32) as i16, (x1 - x0) as u16, (y1 - y0) as u16, !0)
                    .map(|c| c.reply());
                let _ = self.conn.free_pixmap(pix);
                let Ok(Ok(r)) = r else { continue };
                let (rw, rh) = ((x1 - x0) as usize, (y1 - y0) as usize);
                if r.data.len() < rw * rh * 4 || !(r.depth == 24 || r.depth == 32) {
                    continue;
                }
                for row in 0..rh {
                    for col in 0..rw {
                        let s = (row * rw + col) * 4;
                        let p = image::Rgba([r.data[s + 2], r.data[s + 1], r.data[s], 255]);
                        img.put_pixel((x0 - x) as u32 + col as u32, (y0 - y) as u32 + row as u32, p);
                    }
                }
            }
            Ok(img)
        }
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::{
        cell::Cell,
        sync::{atomic::AtomicIsize, mpsc, Arc},
        thread::JoinHandle,
        time::Duration,
    };
    use windows::{
        core::w,
        Win32::{
            Foundation::{HWND, LPARAM, LRESULT, WPARAM},
            Graphics::Gdi::{GetStockObject, BLACK_BRUSH, HBRUSH},
            System::LibraryLoader::GetModuleHandleW,
            UI::WindowsAndMessaging::*,
        },
    };

    /// Asks the window to cover so much more on each side.
    const GROW: u32 = WM_APP + 1;
    /// The black window, for `cover_growth`.
    static WINDOW: AtomicIsize = AtomicIsize::new(0);

    thread_local! {
        /// Where the window is, on the thread that owns it.
        static COVERED: Cell<Option<Area>> = const { Cell::new(None) };
    }

    /// Puts the window over every display and `more` beyond, never smaller
    /// than it was. Only the window's own thread moves it.
    unsafe fn fit(h: HWND, more: (i32, i32)) {
        unsafe {
            let (x, y) = (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN));
            let screen = (x, y, x + GetSystemMetrics(SM_CXVIRTUALSCREEN), y + GetSystemMetrics(SM_CYVIRTUALSCREEN));
            let area = over(COVERED.get(), screen, more);
            if COVERED.get() != Some(area) {
                let (w, hgt) = (area.2 - area.0, area.3 - area.1);
                if SetWindowPos(h, Some(HWND_TOPMOST), area.0, area.1, w, hgt, SWP_NOACTIVATE).is_ok() {
                    COVERED.set(Some(area));
                }
            }
        }
    }

    /// Before this program makes a display `dw` wider and `dh` taller: black
    /// there already when it does. The others may move by as much either way.
    pub fn cover_growth(dw: u32, dh: u32) {
        let h = WINDOW.load(Ordering::Acquire);
        if h != 0 && (dw, dh) != (0, 0) {
            unsafe {
                SendMessageTimeoutW(HWND(h as *mut _), GROW, WPARAM(dw as usize), LPARAM(dh as isize), SMTO_ABORTIFHUNG, 1000, None);
            }
        }
    }

    pub struct Overlay {
        stop: Arc<AtomicBool>,
        thread: Option<JoinHandle<()>>,
    }

    unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        unsafe {
            match m {
                WM_DISPLAYCHANGE => fit(h, (0, 0)),
                GROW => {
                    fit(h, (w.0 as i32, l.0 as i32));
                    return LRESULT(0);
                }
                _ => {}
            }
            DefWindowProcW(h, m, w, l)
        }
    }

    impl Overlay {
        pub fn open() -> Result<Overlay> {
            let stop = Arc::new(AtomicBool::new(false));
            let st = stop.clone();
            let (tx, rx) = mpsc::channel::<Result<()>>();
            let thread = std::thread::Builder::new().name("orbitdesk-privacy".into()).spawn(move || unsafe {
                let inst = match GetModuleHandleW(None) {
                    Ok(i) => i,
                    Err(e) => {
                        let _ = tx.send(Err(anyhow!("{e}")));
                        return;
                    }
                };
                let class = WNDCLASSW {
                    lpfnWndProc: Some(proc),
                    hInstance: inst.into(),
                    lpszClassName: w!("OrbitdeskPrivacy"),
                    hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
                    ..Default::default()
                };
                RegisterClassW(&class);
                let (x, y) = (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN));
                let (cw, ch) = (GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN));
                let hwnd = match CreateWindowExW(
                    WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE,
                    w!("OrbitdeskPrivacy"),
                    w!("Orbitdesk privacy mode"),
                    WS_POPUP,
                    x,
                    y,
                    cw,
                    ch,
                    None,
                    None,
                    Some(inst.into()),
                    None,
                ) {
                    Ok(h) => h,
                    Err(e) => {
                        let _ = tx.send(Err(anyhow!("can't make the privacy window: {e}")));
                        return;
                    }
                };
                let _ = SetLayeredWindowAttributes(hwnd, windows::Win32::Foundation::COLORREF(0), 255, LWA_ALPHA);
                // Screen capture (ours included) leaves this window out.
                if let Err(e) = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE) {
                    let _ = DestroyWindow(hwnd);
                    let _ = tx.send(Err(anyhow!("privacy mode needs Windows 10 version 2004 or later ({e})")));
                    return;
                }
                COVERED.set(Some((x, y, x + cw, y + ch)));
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                WINDOW.store(hwnd.0 as isize, Ordering::Release);
                let _ = tx.send(Ok(()));
                let mut n = 0u32;
                while !st.load(Ordering::Acquire) {
                    let mut msg = MSG::default();
                    while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                    // A display added, moved or resized by anyone.
                    fit(hwnd, (0, 0));
                    n += 1;
                    if n % 5 == 0 {
                        let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                    }
                    // Woken at once by a change of the displays.
                    MsgWaitForMultipleObjects(None, false, 50, QS_ALLINPUT);
                }
                WINDOW.store(0, Ordering::Release);
                let _ = DestroyWindow(hwnd);
            })?;
            match rx.recv_timeout(Duration::from_secs(5)) {
                Ok(Ok(())) => Ok(Overlay { stop, thread: Some(thread) }),
                Ok(Err(e)) => Err(e),
                Err(_) => {
                    stop.store(true, Ordering::Release);
                    Err(anyhow!("the privacy window didn't open"))
                }
            }
        }

        pub fn close(mut self) {
            self.stop.store(true, Ordering::Release);
            if let Some(t) = self.thread.take() {
                let _ = t.join();
            }
        }
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use super::*;
    use std::{
        io::{BufRead, BufReader, Write},
        process::{Child, ChildStdin, Stdio},
        sync::atomic::AtomicU32,
        time::Duration,
    };

    /// The number of the lowest of the black windows.
    static LOWEST: AtomicU32 = AtomicU32::new(0);

    /// The part of the screen at `x`, `y`, `w` by `h` points, as it is under
    /// the black.
    #[allow(deprecated)] // ScreenCaptureKit is for streams; one picture is this.
    pub fn grab_under(x: i32, y: i32, w: u32, h: u32) -> Result<image::RgbaImage> {
        use objc2_core_foundation::{CGPoint, CGRect, CGSize};
        use objc2_core_graphics::{CGDataProvider, CGImage, CGWindowImageOption, CGWindowListCreateImage, CGWindowListOption};

        let window = LOWEST.load(Ordering::Acquire);
        if window == 0 {
            anyhow::bail!("the black has no window");
        }
        let at = CGRect { origin: CGPoint { x: f64::from(x), y: f64::from(y) }, size: CGSize { width: f64::from(w), height: f64::from(h) } };
        let shot = CGWindowListCreateImage(at, CGWindowListOption::OptionOnScreenBelowWindow, window, CGWindowImageOption::Default);
        let shot = shot.as_deref();
        let (width, height, row) = (CGImage::width(shot), CGImage::height(shot), CGImage::bytes_per_row(shot));
        let data = CGDataProvider::data(CGImage::data_provider(shot).as_deref())
            .ok_or_else(|| anyhow!("can't capture what is under the black"))?
            .to_vec();
        if width == 0 || height == 0 || row < width * 4 || data.len() < row * (height - 1) + width * 4 {
            anyhow::bail!("an odd picture of what is under the black");
        }
        // BGRA, with some bytes after each row.
        let mut rgba = Vec::with_capacity(width * height * 4);
        for line in data.chunks(row).take(height) {
            for bgra in line[..width * 4].chunks_exact(4) {
                rgba.extend_from_slice(&[bgra[2], bgra[1], bgra[0], 255]);
            }
        }
        image::RgbaImage::from_raw(width as u32, height as u32, rgba).ok_or_else(|| anyhow!("an odd picture of what is under the black"))
    }

    /// The helper's input, to tell it of a size to come; closing it ends it.
    static INPUT: Mutex<Option<ChildStdin>> = Mutex::new(None);

    /// Before this program makes a display `width` x `height`: black there
    /// already when it does.
    pub fn cover_coming(width: u32, height: u32) {
        if let Some(input) = INPUT.lock().unwrap().as_mut() {
            if writeln!(input, "{width} {height}").and_then(|_| input.flush()).is_ok() {
                // It reads at once; the window follows within a frame or two.
                std::thread::sleep(Duration::from_millis(200));
            }
        }
    }

    pub struct Overlay {
        child: Child,
    }

    impl Overlay {
        pub fn open() -> Result<Overlay> {
            let mut child = std::process::Command::new("osascript")
                .args(["-l", "JavaScript", "-e", helper::SCRIPT])
                .stdin(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .map_err(|e| anyhow!("can't start the privacy window: {e}"))?;
            // Read on, or it stops once what it has to say fills the pipe.
            // It says which window is its first; without that there is no
            // picture to send from under the black, and no black.
            let (said, window) = std::sync::mpsc::channel();
            if let Some(err) = child.stderr.take() {
                std::thread::spawn(move || {
                    let mut heard = Vec::new();
                    for line in BufReader::new(err).lines().map_while(Result::ok) {
                        match line.strip_prefix("window ").and_then(|n| n.trim().parse::<u32>().ok()) {
                            Some(number) => {
                                let _ = said.send(Ok(number));
                            }
                            None => {
                                tracing::warn!("privacy window: {line}");
                                heard.push(line);
                            }
                        }
                    }
                    let _ = said.send(Err(heard.join(" ")));
                });
            }
            let number = match window.recv_timeout(Duration::from_secs(5)) {
                Ok(Ok(number)) if number > 0 => number,
                other => {
                    let _ = child.kill();
                    let status = child.wait().map(|s| s.to_string()).unwrap_or_default();
                    let why = match other {
                        Ok(Err(why)) => why,
                        _ => "it showed no window".into(),
                    };
                    anyhow::bail!("can't black out the screen ({status}): {why}");
                }
            };
            // On the screen within a few frames. The rest of the script has
            // then run, or ended it.
            std::thread::sleep(Duration::from_millis(500));
            if let Ok(Some(status)) = child.try_wait() {
                anyhow::bail!("the privacy window closed at once ({status})");
            }
            LOWEST.store(number, Ordering::Release);
            *INPUT.lock().unwrap() = child.stdin.take();
            let overlay = Overlay { child };
            // No black rather than a visitor who gets no picture.
            if let Err(e) = grab_under(0, 0, 16, 16) {
                overlay.close();
                return Err(e);
            }
            Ok(overlay)
        }

        pub fn close(mut self) {
            LOWEST.store(0, Ordering::Release);
            *INPUT.lock().unwrap() = None;
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

#[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
mod imp {
    use super::*;
    pub struct Overlay;
    impl Overlay {
        pub fn open() -> Result<Overlay> {
            anyhow::bail!("privacy mode isn't supported on this system")
        }
        pub fn close(self) {}
    }
}

#[cfg(test)]
mod tests {
    use super::{helper, over};

    #[test]
    fn only_an_orphaned_helper_running_our_script_is_ended() {
        let ps = "  501     1 /usr/bin/osascript\n  502   400 /usr/bin/osascript\n  503     1 /usr/sbin/other\n  504     1 osascript\n";
        assert_eq!(helper::orphans(ps), [501, 504]);
        for script in [helper::SCRIPT, helper::RELEASED] {
            // As `ps` may write it: one line, with \012 for the breaks.
            let line = format!("osascript -l JavaScript -e {}\n", script.replace('\n', "\\012"));
            assert!(helper::ours(&line));
            assert!(helper::ours(&format!("/usr/bin/osascript -l JavaScript -e {script}")));
        }
        assert!(!helper::ours("osascript -l JavaScript -e ObjC.import('Cocoa');\nvar app = $.NSApplication.sharedApplication;\napp.run;"));
        assert!(!helper::ours("osascript -e display dialog"));
    }

    #[test]
    fn the_black_grows_with_the_screen_and_never_shrinks() {
        let first = over(None, (0, 0, 1280, 720), (0, 0));
        assert_eq!(first, (0, 0, 1280, 720));
        // A display added to the left.
        let two = over(Some(first), (-1920, 0, 1280, 1080), (0, 0));
        assert_eq!(two, (-1920, 0, 1280, 1080));
        // It goes again: still covered, should it come back.
        assert_eq!(over(Some(two), (0, 0, 1280, 720), (0, 0)), two);
        // About to grow by 640 x 360: covered beforehand, whichever way the others move.
        assert_eq!(over(Some(first), (0, 0, 1280, 720), (640, 360)), (-640, -360, 1920, 1080));
    }
}

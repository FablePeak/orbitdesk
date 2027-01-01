"""GNOME on Wayland, a real one without a screen (gnome-shell --headless), and its portal: the question to the person, the picture, keys, text with Vietnamese, clicks, the wheel, and what is let go at the end and when the host quits. The person is GNOME's own remote input (Mutter's), and the pictures are GNOME's own screenshots."""
import live
import x11
from live import *
from x11 import *
import held as HE
live.PARTS.clear()

H, PORT = {}, 21811
Hands = HE.Hands
VN = "Tiếng Việt: ắ ằ ẳ ẵ ặ ế ề ể ễ ệ ộ ớ ờ ở ỡ ợ ứ ừ ử ữ ự ý ỳ, Đường Nguyễn Huệ 12/3 @home #1 $5. "
T, LOG = WORK / "typed.txt", WORK / "typed.log"
SIZE = (1280, 800)

TARGET = r'''
import os, sys, gi
gi.require_version("Gtk", "4.0")
from gi.repository import Gtk, Gdk, GLib
log = open(sys.argv[2], "w", buffering=1, encoding="utf-8")
def begin(app):
    w = Gtk.ApplicationWindow(application=app, title="Typed here")
    w.set_default_size(700, 420)
    b = Gtk.TextView(); b.set_wrap_mode(Gtk.WrapMode.CHAR)
    s = Gtk.ScrolledWindow(); s.set_child(b); s.set_hexpand(True)
    a = Gtk.Label(label="CLICKS"); a.set_size_request(260, 300)
    o = Gtk.Box(); o.append(s); o.append(a); w.set_child(o)
    k = Gtk.EventControllerKey(); k.set_propagation_phase(Gtk.PropagationPhase.CAPTURE)
    k.connect("key-pressed", lambda c, v, code, st: (log.write(f"key down {Gdk.keyval_name(v)}\n"), False)[1])
    k.connect("key-released", lambda c, v, code, st: log.write(f"key up {Gdk.keyval_name(v)}\n"))
    w.add_controller(k)
    # Clicks and the wheel beside the text, where nothing else takes them.
    g = Gtk.GestureClick(); g.set_button(0)
    g.connect("pressed", lambda c, n, x, y: log.write(f"down {c.get_current_button()} {x:.0f} {y:.0f}\n"))
    g.connect("released", lambda c, n, x, y: log.write(f"up {c.get_current_button()} {x:.0f} {y:.0f}\n"))
    g.connect("cancel", lambda c, q: log.write("cancelled\n"))
    a.add_controller(g)
    r = Gtk.EventControllerScroll(); r.set_flags(Gtk.EventControllerScrollFlags.VERTICAL)
    r.connect("scroll", lambda c, dx, dy: (log.write(f"wheel {dy}\n"), True)[1])
    a.add_controller(r)
    last = [None]
    def save():
        f = b.get_buffer(); t = f.get_text(*f.get_bounds(), True)
        if os.path.exists(sys.argv[1] + ".empty"):
            os.remove(sys.argv[1] + ".empty"); f.set_text("")
        elif t != last[0]:
            last[0] = t
            open(sys.argv[1] + ".new", "w", encoding="utf-8").write(t); os.replace(sys.argv[1] + ".new", sys.argv[1])
        return True
    GLib.timeout_add(80, save)
    w.present(); b.grab_focus()
a = Gtk.Application(application_id="live.Typed"); a.connect("activate", begin); a.run([])
'''

PERSON = r'''
# The person at this computer: GNOME's own way to be told a mouse and keys. Lines: to x y | click | key <evdev code>
import sys, time, dbus
b = dbus.SessionBus()
m = dbus.Interface(b.get_object("org.gnome.Mutter.RemoteDesktop", "/org/gnome/Mutter/RemoteDesktop"), "org.gnome.Mutter.RemoteDesktop")
s = dbus.Interface(b.get_object("org.gnome.Mutter.RemoteDesktop", m.CreateSession()), "org.gnome.Mutter.RemoteDesktop.Session")
s.Start(); print("ready", flush=True)
for l in sys.stdin:
    w = l.split()
    if w[0] == "to":
        # By way of the lower right corner: the upper left one opens the overview.
        s.NotifyPointerMotionRelative(5000.0, 5000.0); time.sleep(0.05)
        s.NotifyPointerMotionRelative(float(w[1]) - 1279, float(w[2]) - 799)
    elif w[0] == "click":
        for d in (True, False):
            s.NotifyPointerButton(272, d); time.sleep(0.05)
    elif w[0] == "chord":
        for d, ks in ((True, w[1:]), (False, w[:0:-1])):
            for k in ks:
                s.NotifyKeyboardKeycode(dbus.UInt32(int(k)), d); time.sleep(0.05)
    elif w[0] == "key":
        for d in (True, False):
            s.NotifyKeyboardKeycode(dbus.UInt32(int(w[1])), d); time.sleep(0.04)
    time.sleep(0.1); print("done", l.strip(), flush=True)
'''


def gnome(js):
    c, out = sh(["gdbus", "call", "--session", "--dest", "org.gnome.Shell", "--object-path", "/org/gnome/Shell", "--method", "org.gnome.Shell.Eval", js], 20, H["e"], quiet=True)
    return out.strip()


def look(name):
    f = OUT / f"{name}.png"
    f.unlink(missing_ok=True)
    c, out = sh(["gdbus", "call", "--session", "--dest", "org.gnome.Shell.Screenshot", "--object-path", "/org/gnome/Shell/Screenshot", "--method", "org.gnome.Shell.Screenshot.Screenshot", "true", "false", str(f)], 30, H["e"], quiet=True)
    if not f.exists():
        raise RuntimeError("no picture of GNOME: " + out[-300:])
    return f


def person(*lines):
    for l in lines:
        H["person"].stdin.write(l + "\n")
        H["person"].stdin.flush()
        time.sleep(0.25)


def click_words(phrase, name, t=8):
    end = time.time() + t
    while time.time() < end:
        f = look(name)
        p = where(f, phrase)
        if p:
            person(f"to {p[0]} {p[1]}", "click")
            return p
        time.sleep(0.5)
    return None


def box():
    time.sleep(0.4)
    return T.read_text(encoding="utf-8") if T.exists() else ""


def lines():
    time.sleep(0.4)
    return LOG.read_text(encoding="utf-8").splitlines() if LOG.exists() else []


def still(t=40):
    last, since, end = box(), time.time(), time.time() + t
    while time.time() < end and time.time() - since < 2:
        now = box()
        if now != last:
            last, since = now, time.time()
    return last


def empty():
    pathlib.Path(str(T) + ".empty").write_text("")
    time.sleep(0.6)


@part
def begin():
    packages(*BASE, "gnome-shell", "gnome-session-bin", "xdg-desktop-portal", "xdg-desktop-portal-gnome", "pipewire", "wireplumber", "pipewire-bin", "python3-dbus", "python3-gi", "gir1.2-gtk-4.0", "gsettings-desktop-schemas", "adwaita-icon-theme", "libglib2.0-bin", "fonts-cantarell", "dbus-user-session", "xwayland")
    check(install_app(), "installed")
    c = sh(f"cargo build --release --manifest-path {(ROOT / 'tools/live/hands/Cargo.toml').as_posix()}", 500)
    check(c[0] == 0, "the visitor's hands are built", c[1][-300:])
    server()
    run_ = WORK / "xdg"
    run_.mkdir(mode=0o700, exist_ok=True)
    e = H["e"] = dict(os.environ, XDG_RUNTIME_DIR=str(run_), XDG_SESSION_TYPE="wayland", XDG_CURRENT_DESKTOP="GNOME", XDG_SESSION_DESKTOP="gnome", GSK_RENDERER="cairo", LC_ALL="C.UTF-8", NO_AT_BRIDGE="1")
    for k in ("DISPLAY", "WAYLAND_DISPLAY", "DBUS_SESSION_BUS_ADDRESS"):
        e.pop(k, None)
    addr = f"unix:path={run_}/bus"
    Proc(["dbus-daemon", "--session", "--nofork", f"--address={addr}"], "bus", e)
    e["DBUS_SESSION_BUS_ADDRESS"] = addr
    time.sleep(1)
    for p in ("pipewire", "wireplumber"):
        Proc([p], p, e)
    time.sleep(1)
    H["shell"] = Proc(["gnome-shell", "--headless", "--wayland", "--unsafe-mode", "--virtual-monitor", f"{SIZE[0]}x{SIZE[1]}"], "gnome-shell", e)
    w = until(lambda: next((x.name for x in run_.glob("wayland-*") if not x.name.endswith(".lock")), None), 40, 0.5)
    if not check(w, "GNOME is up on Wayland (the check itself works)", H["shell"].text()[-600:]):
        raise RuntimeError("no GNOME")
    e["WAYLAND_DISPLAY"] = w
    sh(["dbus-update-activation-environment", "WAYLAND_DISPLAY", "XDG_CURRENT_DESKTOP", "XDG_SESSION_TYPE", "XDG_RUNTIME_DIR", "GSK_RENDERER", "LC_ALL"], 20, e)
    time.sleep(6)
    note("GNOME", sh("gnome-shell --version; /usr/libexec/xdg-desktop-portal --version; dpkg-query -W -f '${Package} ${Version}\\n' xdg-desktop-portal-gnome mutter-common", quiet=True)[1])
    gnome("Main.welcomeDialog && Main.welcomeDialog.close()")
    # As on any GNOME desktop: the older programs' display beside it.
    m = re.search(r":\d+", gnome("imports.gi.GLib.getenv('DISPLAY')"))
    if m:
        e["DISPLAY"] = m.group(0)
        sh(["dbus-update-activation-environment", "DISPLAY"], 20, e)
    auth = next(iter(run_.glob(".mutter-Xwaylandauth*")), None)
    if auth:
        e["XAUTHORITY"] = str(auth)
    note("XWayland beside it", (e.get("DISPLAY"), bool(auth)))
    gnome("Main.overview.hide()")
    f = WORK / "person.py"
    f.write_text(PERSON)
    H["person"] = subprocess.Popen(["/usr/bin/python3", str(f)], stdin=subprocess.PIPE, stdout=open(OUT / "person.log", "w"), stderr=subprocess.STDOUT, text=True, env=e)
    f = WORK / "target.py"
    f.write_text(TARGET)
    sh(["gsettings", "set", "org.gnome.desktop.interface", "enable-hot-corners", "false"], 20, e, quiet=True)
    target()
    gnome("Main.overview.hide()")
    time.sleep(1)
    p = look("wayland-desktop")
    say("in front:", gnome("global.display.focus_window && global.display.focus_window.title"))
    check("Typed here" in text_of(p), "a program's window is on it (the check itself works)", (text_of(p)[:200], H["t"].text()[-300:]))
    person("to 450 350", "click", "key 30", "key 30", "key 30")
    ok = check(until(lambda: "a" in box(), 5), "the person's key arrives in it (the check itself works)", (repr(box()), (OUT / "person.log").read_text()[-300:], lines()))
    look("wayland-person")
    # Out of the way of GNOME's question.
    H["t"].kill()
    c, out = sh(["gdbus", "introspect", "--session", "--dest", "org.freedesktop.portal.Desktop", "--object-path", "/org/freedesktop/portal/desktop"], 40, e, quiet=True)
    check("RemoteDesktop" in out and "ScreenCast" in out, "the portal offers the screen and the input (the check itself works)", re.findall(r"interface (\S+)", out))


def target():
    T.unlink(missing_ok=True)
    H["t"] = Proc(["/usr/bin/python3", WORK / "target.py", T, LOG], "target", H["e"])
    time.sleep(5)


def env():
    e = H["e"]
    return {k: e.get(k) for k in ("XDG_RUNTIME_DIR", "XDG_SESSION_TYPE", "XDG_CURRENT_DESKTOP", "WAYLAND_DISPLAY", "DBUS_SESSION_BUS_ADDRESS", "DISPLAY", "XAUTHORITY")} | dict(ORBITDESK_TEST_NO_REBOOT="1")


def visit(name, answer=True):
    """A session: GNOME asks the person, who allows it."""
    import threading
    got = {}

    def go():
        try:
            got["h"] = Hands()
        except Exception as x:
            got["x"] = str(x)
    t = threading.Thread(target=go)
    t.start()
    if answer:
        time.sleep(4)
        f = look(f"{name}-asked")
        say("GNOME asks:", text_of(f)[:600])
        H["asked"] = text_of(f)
        # The display to share, the switch for the input, then Share.
        # The only display is picked already.
        s = where(f, "Allow Remote Interaction") or where(f, "Remote Interaction")
        if s:
            person(f"to {SIZE[0] // 2 + 250} {s[1]}", "click")
            time.sleep(0.8)
        look(f"{name}-ready")
        # White on blue isn't read: in line with the title, at the right.
        q = where(f, "Remote Desktop") or (SIZE[0] // 2, 189)
        person(f"to {SIZE[0] // 2 + 287} {q[1]}", "click")
        time.sleep(1.5)
        look(f"{name}-after")
    t.join(40)
    return got


@part
def asked_and_shared():
    quiet_config("host", direct_access=True, direct_port=PORT)
    p, H["id"] = host("host", **env())
    H["p"] = p
    got = visit("wayland")
    say(p.text()[-1500:])
    check("h" in got, "the person is asked, allows it, and the visitor sees a picture", got.get("x", "")[:400] + " | " + p.text()[-400:])
    if "h" not in got:
        raise RuntimeError("no session")
    h = H["h"] = got["h"]
    m = re.search(r"picture (\d+) (\d+) (\d+)", h.f.read_text())
    check(m and (int(m.group(2)), int(m.group(3))) == SIZE, "the picture has the display's size", m and m.group(0))
    check("input through the portal" in p.text(), "keys and mouse go through the portal (the check itself works)", re.findall(r"portal: .*", p.text()))


def into_the_box(h):
    """The visitor's own click into the text box; afterwards their pointer is beside it, where clicks are counted."""
    if not H["t"].alive():
        target()
    f = look("wayland-box")
    q = where(f, "Typed here") or (640, 165)
    c = where(f, "CLICKS") or (q[0] + 220, q[1] + 200)
    h.do(f"move {q[0] - 150} {q[1] + 150}", "down left", "up left", wait=0.6)
    h.do(f"move {c[0]} {c[1] + 40}", wait=0.3)


@part
def round_of_input():
    h = H["h"]
    into_the_box(h)
    empty()
    for c in "hello":
        h.do(f"key {c} down", f"key {c} up", wait=0.05)
    for k in ("enter", "x", "y", "z", "backspace", "left", "b"):
        h.do(f"key {k} down", f"key {k} up", wait=0.05)
    check(still(8) == "hello\nxby", "keys: letters, Enter, Backspace and an arrow arrive in their order", repr(box()))
    empty()
    text = VN * 4
    h.do("text " + text)
    got = still()
    check(got == text, f"a text of {len(text)} letters with Vietnamese in it", (len(got), next(((i, got[max(0, i - 8):i + 12], text[max(0, i - 8):i + 12]) for i in range(len(text)) if got[i:i + 1] != text[i]), None)))
    empty()
    n = len(lines())
    for b in ("left", "right", "middle"):
        h.do(f"down {b}", f"up {b}", wait=0.6)
    h.do("scroll 3", wait=0.6)
    h.do("scroll -2", wait=0.6)
    got = lines()[n:]
    check([" ".join(l.split()[:2]) for l in got if l[:2] in ("do", "up")][:4] == ["down 1", "up 1", "down 3", "up 3"] and "down 2" in " ".join(got), "clicks: left, right, middle", got)
    check(sum(l.startswith("wheel") for l in got) >= 2, "the wheel turns", [l for l in got if l.startswith("wheel")])
    look("wayland-round")


def open_ends(ls):
    """What is down and wasn't let go, by what the window was told."""
    down = set()
    for l in ls:
        w = l.split()
        if w[0] == "key":
            (down.add if w[1] == "down" else down.discard)(w[2])
        elif w[0] in ("down", "up"):
            (down.add if w[0] == "down" else down.discard)("button " + w[1])
    return down


@part
def let_go():
    h = H["h"]
    for what, end in (("Disconnect", lambda: h.do("bye")), ("the host told to quit", lambda: os.kill(H["p"].pid, signal.SIGTERM))):
        if what != "Disconnect":
            h = H["h"] = visit("wayland-again", False).get("h")
            if not h:
                # GNOME didn't remember the yes: asked again.
                h = H["h"] = visit("wayland-again").get("h")
            if not check(h, "a second session", H["p"].text()[-400:]):
                return
            note("GNOME asked again for the second session", "no" if "wayland_token" in json.dumps(config("host")) else "yes")
            into_the_box(h)
        n = len(lines())
        h.do("key shift down", "down left", wait=0.8)
        a = open_ends(lines()[n:])
        check({"Shift_L", "button 1"} <= a, f"{what}: Shift and the left button are held before (the check itself works)", sorted(a))
        t0 = time.time()
        end()
        ok = until(lambda: not open_ends(lines()[n:]), 6, 0.1)
        check(ok, f"{what}: both are let go", (sorted(open_ends(lines()[n:])), lines()[n:][-6:]))
        if what != "Disconnect":
            check(until(lambda: not H["p"].alive(), 10, 0.1), "and the host has quit", round(time.time() - t0, 1))
            say(H["p"].text()[-500:])
        h.p.kill()
        time.sleep(3)
    look("wayland-end")


@part
def what_is_copied():
    """Copied at the visitor and pasted here by the person, and the other way round."""
    p, H["id"] = host("host", **env())
    H["p"] = p
    h = visit("wayland-clip", False).get("h") or visit("wayland-clip").get("h")
    if not check(h, "a session for the clipboard", p.text()[-400:]):
        return
    note("what the host says of the clipboard", re.findall(r".*lipboard.*", p.text())[-3:])
    into_the_box(h)
    empty()
    words_ = "Tiếng Việt từ xa"
    h.do("clip " + words_, wait=2)
    person("chord 29 47")
    check(until(lambda: words_ in box(), 5), "copied at the visitor, pasted here: the letters are all there", repr(box()))
    look("wayland-pasted")
    empty()
    person("key 30", "key 30", "chord 29 30", "chord 29 46")
    check(until(lambda: "clipboard aa" in h.f.read_text(), 8), "copied here: it comes to the visitor", h.f.read_text()[-200:])
    h.do("bye")
    h.p.kill()
    p.stop()


@part
def its_window():
    """Orbitdesk's own window on GNOME with Wayland."""
    quiet_config("window")
    p = Proc([app()], "window", env_of("window", **env()))
    time.sleep(12)
    f = look("wayland-window")
    check(p.alive() and "Enter Remote ID" in text_of(f), "Orbitdesk's window opens on GNOME with Wayland", (text_of(f)[:300], p.text()[-400:]))
    p.stop()


if __name__ == "__main__":
    main()

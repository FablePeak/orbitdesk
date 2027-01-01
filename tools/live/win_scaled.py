"""A Windows display at 125, 150 and 200 %: the whole picture, the pointer, privacy mode, and the program's own window."""
import shutil, struct
import live
import win_service as S
from win32 import *
from scaled import *

live.PARTS.clear()
H = {}
STEPS = [100, 125, 150, 175, 200, 225, 250, 300, 350, 400, 450, 500]


def display():
    """(adapter and number of the first display's source, as Windows wants them)."""
    n, m = C.c_uint(), C.c_uint()
    u.GetDisplayConfigBufferSizes(2, C.byref(n), C.byref(m))
    p, q = C.create_string_buffer(72 * n.value), C.create_string_buffer(64 * m.value)
    r = u.QueryDisplayConfig(2, C.byref(n), p, C.byref(m), q, None)
    if r or not n.value:
        raise RuntimeError(f"no display configuration: {r}, {n.value}")
    return p.raw[:12]


def scale(want=None):
    """Windows' own "Scale" in its settings, by the call they use; gives (now, [all there are])."""
    who = display()
    b = C.create_string_buffer(struct.pack("<iI", -3, 32) + who + b"\0" * 12, 32)
    r = u.DisplayConfigGetDeviceInfo(b)
    least, now, most = struct.unpack("<iii", b.raw[20:32])
    if r:
        raise RuntimeError(f"the scale can't be read: {r}")
    zero = -least
    if want:
        r = u.DisplayConfigSetDeviceInfo(C.create_string_buffer(struct.pack("<iI", -4, 24) + who + struct.pack("<i", STEPS.index(want) - zero), 24))
        time.sleep(3)
        return r, scale()
    return STEPS[zero + now], STEPS[:zero + most + 1]


@part
def begin():
    tesseract()
    quiet_desktop()
    server()
    try:
        note("the scale now, and those there are", scale())
    except Exception as e:
        note("scale", repr(e))
    set_resolution(1920, 1080)
    note("resolution", resolution())
    try:
        note("the scale at this size", scale())
    except Exception as e:
        note("scale", repr(e))
    for i, (x, y) in enumerate(((10, 10), (1300, 20), (20, 700), (1300, 700))):
        ps(f"Start-Process notepad", quiet=True)
        time.sleep(1.5)
        w = next((w for w in windows() if w[2] == "Notepad" and w[0] not in H.values()), None)
        if w:
            H[f"n{i}"] = w[0]
            u.SetWindowPos(w[0], None, x, y, 500, 300, 0x14)
    quiet_config("v")


def awareness(pid):
    """How Windows treats a program on a display drawn larger: 0 hands it smaller numbers and pictures, 2 the real ones."""
    a, h = C.c_int(-1), k.OpenProcess(0x1000, False, pid)
    C.WinDLL("shcore").GetProcessDpiAwareness(W.HANDLE(h), C.byref(a))
    return a.value


def one(what, kind, want, size):
    """A host of one kind: the picture, the pointer, privacy mode."""
    if kind == "without a window":
        p, i = host("host", ORBITDESK_TEST_NO_REBOOT="1")
        stop = p.stop
    else:
        q = Win(f"app-{want}", ORBITDESK_TEST_NO_REBOOT="1")
        i = until(lambda: config(f"app-{want}").get("last_id"), 20)
        p, stop = q.p, q.p.stop
        u.ShowWindow(W.HWND(q.h), 6)
        time.sleep(1)
    note(f"{what}: Windows gives it real sizes (2, 1) or smaller ones (0)", awareness(p.pid))
    u.SetCursorPos(size[0] // 2, size[1] // 2)
    seen_whole(what, i, shot, size)
    pointer_lands(what, i, [(100, 100), (size[0] - 20, 60), (60, size[1] - 20), (size[0] - 20, size[1] - 20), (size[0] // 2, size[1] // 2)], cursor)
    tag = f"{want}-{'app' if kind == 'with its window' else 'command'}"
    f = OUT / f"scaled-privacy-{tag}.png"
    v = visitor("v", i, "--privacy", "--wait", "7", "--snapshot", f, log=f"v-privacy-{tag}")
    v.wait_for("connected;", 15)

    def covered():
        # The black window isn't in pictures of the screen; its place is what counts.
        return [w[4] for w in windows() if w[2] == "OrbitdeskPrivacy"]
    c = until(covered, 10, 0.3) or []
    check(any(x <= 0 and y <= 0 and x + w >= size[0] and y + h >= size[1] for x, y, w, h in c), f"{what}, privacy mode: the black window covers the whole display", (c, size))
    v.done(30)
    time.sleep(1)
    d = near(f, shot("scaled-after")) if f.exists() else None
    check((d or 0) > 24, f"{what}, privacy mode: the visitor sees the whole display", dict(picture=image(f).size if f.exists() else None, dB=d))
    f = OUT / f"scaled-size-{tag}.png"
    v = visitor("v", i, "--resolution", "1280x720", "--wait", "6", "--snapshot", f, log=f"v-size-{tag}")
    there = until(lambda: resolution() == (1280, 720), 12, 0.3)
    v.done(30)
    back = until(lambda: resolution() == size, 12, 0.3)
    check(there and back and f.exists() and image(f).size == (1280, 720), f"{what}: another resolution, seen in that size, and back at the end", (bool(there), bool(back), image(f).size if f.exists() else None))
    # Windows may choose another scale with another size.
    if scale()[0] != want:
        note(f"{what}: the scale after the resolution went back", scale()[0])
        scale(want)
    stop()


@part
def each_scale():
    for want in (100, 125, 150, 175, 200):
        what = f"{want} %"
        now, all_ = scale()
        if want not in all_:
            skip(what, f"this display offers {all_}")
            continue
        r = scale(want)
        if not check(r[1][0] == want, f"{what}: Windows draws at it (the check itself works)", r):
            continue
        size = resolution()
        for kind in ("without a window", "with its window"):
            one(f"{what}, the host {kind}", kind, want, size)
        # The program's own window, to be looked at, and the window of a request.
        q = Win(f"page-{want}")
        time.sleep(2)
        shot(f"scaled-window-{want}")
        b = q.box() if hasattr(q, "box") else None
        note(f"{what}: the window", b)
        check(b and b[0] >= 0 and b[1] >= 0 and b[2] <= size[0] + 10 and b[3] <= size[1] + 10, f"{what}: the program's window fits on the display", (b, size))
        i2 = until(lambda: config(f"page-{want}").get("last_id"), 15)
        v = visitor("v", i2, "--wait", "6", log=f"v-card-{want}")
        v.wait_for("connected;", 15)
        time.sleep(2)
        shot(f"scaled-card-{want}")
        w = [x[4] for x in windows(q.p.pid) if "Connection" in x[3]]
        check(w and w[0][0] >= 0 and w[0][1] >= 0 and w[0][0] + w[0][2] <= size[0] + 10 and w[0][1] + w[0][3] <= size[1] + 10, f"{what}: the Connection window is whole on the display", (w, size))
        v.done(20)
        q.p.stop()


@part
def changed_while_it_runs():
    """The same host, the scale changed under it."""
    scale(100)
    size = resolution()
    p, i = host("host", ORBITDESK_TEST_NO_REBOOT="1")
    for want in (150, 100, 125):
        scale(want)
        u.SetCursorPos(size[0] // 2, size[1] // 2)
        what = f"changed to {want} % while `orbitdesk host` runs"
        seen_whole(what, i, shot, size)
        pointer_lands(what, i, [(100, 100), (size[0] - 20, size[1] - 20)], cursor)
    # And in the middle of a session.
    v = visitor("v", i, "--wait", "12", "--move", "1900,1060", log="v-scale-change")
    v.wait_for("connected;", 15)
    time.sleep(2)
    a = cursor()
    scale(175)
    time.sleep(2)
    check(v.done(1) is None and v.p.poll() is None, "changed to 175 % in the middle of a session: it goes on", v.text()[-200:])
    v.done(30)
    pointer_lands("after that, 175 %", i, [(100, 100), (size[0] - 20, size[1] - 20)], cursor)
    p.stop()
    scale(100)


@part
def the_service():
    """The host as Windows starts it: in Program Files, for everyone."""
    d = pathlib.Path(os.environ["ProgramFiles"]) / "Orbitdesk live"
    d.mkdir(exist_ok=True)
    shutil.copy(app(), d / "orbitdesk.exe")
    sh(["icacls", str(d), "/setowner", "*S-1-5-32-544", "/T"], quiet=True)
    sh(["icacls", str(d), "/reset", "/T"], quiet=True)
    old, live.APP = app(), str(d / "orbitdesk.exe")
    try:
        S.own("set-password", PW, quiet=True)
        f = S.cfgdir() / "config.json"
        c = json.loads(f.read_text(encoding="utf-8"))
        c.update(server=f"ws://{SERVER}", lan_discovery=False, direct_access=False, check_updates=False, language="en")
        f.write_text(json.dumps(c), encoding="utf-8")
        if not check(S.own("service", "install")[0] == 0 and until(lambda: "--service" in S.procs(), 20, 1), "the service runs", S.procs()):
            return
        i = until(lambda: json.loads(f.read_text(encoding="utf-8")).get("last_id"), 30, 1)
        time.sleep(4)
        for want in (100, 150):
            scale(want)
            size = resolution()
            what = f"{want} %, the host as a service"
            pid = re.search(r"(\d+) s\d+ .*--service", S.procs())
            note(f"{what}: Windows gives it real sizes (2, 1) or smaller ones (0)", awareness(int(pid.group(1))) if pid else None)
            u.SetCursorPos(size[0] // 2, size[1] // 2)
            seen_whole(what, i, shot, size)
            pointer_lands(what, i, [(100, 100), (size[0] - 20, 60), (60, size[1] - 20), (size[0] - 20, size[1] - 20)], cursor)
        S.own("service", "uninstall")
    finally:
        live.APP = old


@part
def as_in_012():
    """The released 0.1.2 the same way: is it new?"""
    import urllib.request
    z = WORK / "012.zip"
    urllib.request.urlretrieve("https://github.com/FablePeak/orbitdesk/releases/download/v0.1.2/orbitdesk-0.1.2-windows-x86_64.zip", z)
    shutil.unpack_archive(z, WORK / "012")
    new, size = app(), resolution()
    scale(150)
    for kind, args in (("without a window", ["host"]), ("with its window", [])):
        live.APP = str(next((WORK / "012").rglob("orbitdesk.exe")))
        name = f"old-{'command' if args else 'app'}"
        quiet_config(name)
        p = Proc([app(), *args], name, env_of(name, ORBITDESK_TEST_NO_REBOOT="1"))
        i = until(lambda: config(name).get("last_id"), 30)
        time.sleep(5)
        note(f"0.1.2 {kind}: real sizes (2, 1) or smaller ones (0)", awareness(p.pid))
        live.APP = new
        out = {}
        for q in ((100, 100), (60, size[1] - 20)):
            v = visitor("v", i, "--move", f"{q[0]},{q[1]}", "--wait", "3", log="v-pointer")
            v.wait_for("connected;", 15)
            time.sleep(2)
            out[q] = cursor()
            v.done(20)
        note(f"0.1.2 {kind} at 150 %: where the pointer lands", out)
        p.kill()
    scale(100)


if __name__ == "__main__":
    main()

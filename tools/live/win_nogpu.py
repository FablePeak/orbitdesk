"""A Windows computer without a graphics card, as virtual machines and servers are: does the visitor see the other computer's screen? The released 0.1.2 and this version, one after the other."""
import urllib.request
from win32 import *

H = {}
MINE = pathlib.Path(os.environ["LOCALAPPDATA"]) / "Programs" / "Orbitdesk" / "orbitdesk.exe"


def guid(s):
    import uuid
    return (C.c_byte * 16).from_buffer_copy(uuid.UUID(s).bytes_le)


@part
def begin():
    set_resolution(1920, 1080)
    tesseract()
    server()
    ps("Get-CimInstance Win32_VideoController | Format-List Name, VideoProcessor, DriverVersion, Status")
    d = C.c_void_p()
    # What Windows itself can do here: Direct3D 12 on the first adapter and on its software one, Direct3D 11 in hardware and software.
    r = {}
    try:
        d12, dxgi, d11 = C.WinDLL("d3d12"), C.WinDLL("dxgi"), C.WinDLL("d3d11")
        r["Direct3D 12, first adapter"] = hex(d12.D3D12CreateDevice(None, 0xB000, C.byref(guid("189819f1-1db6-4b57-be54-1821339b85f7")), C.byref(d)) & 0xFFFFFFFF)
        for n, t in (("hardware", 1), ("software (WARP)", 5)):
            r[f"Direct3D 11, {n}"] = hex(d11.D3D11CreateDevice(None, t, None, 0, None, 0, 7, C.byref(d), None, None) & 0xFFFFFFFF)
    except Exception as e:
        r["error"] = repr(e)
    note("what Windows can do on this machine (0x0 is yes)", r)
    H["p"], H["id"] = host("host")
    v = visitor("v", H["id"], "--wait", "1", "--snapshot", OUT / "nogpu-truth.png")
    v.done(40)
    check(mostly(OUT / "nogpu-truth.png")[1] > 3, "the picture that is sent isn't black", mostly(OUT / "nogpu-truth.png"))
    S = H["setup"] = WORK / "released-0.1.2-setup.exe"
    urllib.request.urlretrieve("https://github.com/FablePeak/orbitdesk/releases/download/v0.1.2/orbitdesk-0.1.2-windows-x86_64-setup.exe", S)
    subprocess.run([str(S), "/S", "/CURRENTUSER", "/NORUN"])
    busy()


BUSY = r'''
import tkinter as t
r = t.Tk(); r.overrideredirect(True); r.geometry("640x480+1200+80"); r.attributes("-topmost", True)
c = t.Canvas(r, width=640, height=480, highlightthickness=0); c.pack()
b = [c.create_rectangle(i * 16, 0, i * 16 + 16, 480, width=0) for i in range(40)]
n = 0
def go():
    global n
    n += 1
    for i, x in enumerate(b): c.itemconfig(x, fill="#%02x%02x%02x" % ((n * 7 + i * 9) % 256, (n * 3 + i * 5) % 256, (n * 11) % 256))
    r.after(15, go)
go(); r.mainloop()
'''
MARK = (255, 0, 255)
AT = (1500, 760)


def busy():
    """A part of the screen that changes some 60 times a second, and a bright square to aim at."""
    (WORK / "busy.py").write_text(BUSY)
    (WORK / "mark.py").write_text(f"import tkinter as t\nr = t.Tk(); r.overrideredirect(True); r.geometry('40x40+{AT[0] - 20}+{AT[1] - 20}'); r.attributes('-topmost', True); r.configure(bg='#ff00ff'); r.mainloop()\n")
    for n in ("busy", "mark"):
        Proc([sys.executable, WORK / f"{n}.py"], n)
    time.sleep(2)


def rate(x, y, secs=6.0):
    """How often a small piece of the screen changes in a second."""
    dc, mem = u.GetDC(None), g.CreateCompatibleDC(None)
    bm = g.CreateCompatibleBitmap(W.HDC(dc), 24, 24)
    g.SelectObject(W.HDC(mem), W.HGDIOBJ(bm))
    buf = C.create_string_buffer(24 * 24 * 4)
    n, looks, last, end = 0, 0, None, time.time() + secs
    while time.time() < end:
        g.BitBlt(W.HDC(mem), 0, 0, 24, 24, W.HDC(dc), int(x), int(y), 0xCC0020)
        g.GetBitmapBits(W.HBITMAP(bm), len(buf), buf)
        looks += 1
        if last is not None and buf.raw != last:
            n += 1
        last = buf.raw
        time.sleep(0.002)
    return round(n / secs, 1), round(looks / secs)


def cpu(pid):
    h = k.OpenProcess(0x1000, False, pid)
    t = [W.FILETIME() for _ in range(4)]
    k.GetProcessTimes(W.HANDLE(h), *[C.byref(x) for x in t])
    return sum((x.dwHighDateTime << 32 | x.dwLowDateTime) / 1e7 for x in t[2:])


def find_mark(f, box):
    im = image(f).crop(box)
    px = im.load()
    pts = [(x, y) for y in range(0, im.height, 2) for x in range(0, im.width, 2) if all(abs(a - b) < 70 for a, b in zip(px[x, y], MARK))]
    return (box[0] + sum(p[0] for p in pts) / len(pts), box[1] + sum(p[1] for p in pts) / len(pts)) if len(pts) > 2 else None


def measure(p, box, what, styles=True):
    """Pictures a second, load, and where clicks land: the pointer of this desktop goes where the host puts it."""
    L, T, Wd, Hd = box[0] + 80, box[1] + 92, box[2] - box[0] - 88, box[3] - box[1] - 100
    f = shot("look")
    a, b, t = cpu(p.pid), cpu(H["p"].pid), time.time()
    # Where the changing part is in the picture that fits: 1200..1840 of 1920 across, 80..560 of 1080 down.
    s = min(Wd / 1920, Hd / 1080)
    x0, y0 = L + (Wd - 1920 * s) / 2, T + (Hd - 1080 * s) / 2
    r = rate(x0 + 1500 * s, y0 + 400 * s)
    t = time.time() - t
    note(f"{what}: pictures a second (looks a second), processor in per cent of one core: visitor, host", (r, round(100 * (cpu(p.pid) - a) / t), round(100 * (cpu(H["p"].pid) - b) / t)))
    if not styles:
        return
    w = Win.__new__(Win)
    w.name, w.p, w.h = what, p, next(x[0] for x in windows(p.pid) if x[2] == "NshWindow" and x[3] == "Orbitdesk")
    for s_ in ("Stretch to fit", "Shrink to fit"):
        w.front()
        w.tool("picture")
        if not w.click_text(s_, must=False, wait=1.5):
            keys("esc")
            continue
        f = shot("nogpu-" + re.sub(r"[^a-z]+", "-", (what + " " + s_).lower()))
        q = find_mark(f, (L, T, L + Wd, T + Hd))
        if check(q, f"{what}, {s_}: the picture shows its square"):
            click_at(*q, wait=1)
            c = W.POINT()
            u.GetCursorPos(C.byref(c))
            check(abs(c.x - AT[0]) < 6 and abs(c.y - AT[1]) < 6, f"{what}, {s_}: a click lands where it was aimed", f"wanted {AT}, got {(c.x, c.y)}")


def session(exe, name, **more):
    """A session in the program's window; gives the spread of colours where the other screen is shown."""
    quiet_config(name, **more)
    p = Proc([exe], name, dict(env_of(name), RUST_LOG="info,nsh_engine=debug,wgpu_core=info,wgpu_hal=debug,naga=warn"))
    w = until(lambda: next((w for w in windows(p.pid) if w[3].startswith("Orbitdesk") and w[4][2] > 400), None), 30)
    if not w:
        check(False, f"{name}: a window", p.text()[-500:])
        return None
    time.sleep(3)
    u.SetWindowPos(w[0], W.HWND(0), 0, 0, 0, 0, 0x1)
    send(key_event(0x87), key_event(0x87, flags=2))
    u.SetForegroundWindow(w[0])
    time.sleep(1)
    r = W.RECT()
    u.GetWindowRect(w[0], C.byref(r))
    box = (max(r.left, 0), max(r.top, 0), r.right, r.bottom)
    a = until(lambda: where(shot("look"), "Remote ID", box=box), 15, 0.5)
    shot(f"{name}-home")
    if not a:
        check(False, f"{name}: the box for the ID", text_of(shot("look"), box=box)[:300])
        return None
    click_at(*a)
    type_text(H["id"])
    since = len(p.text())
    keys("enter", 1.5)
    if until(lambda: where(shot("look"), "Password", box=box), 8, 0.5) and not re.search("connected to", p.text()[since:]):
        type_text(PW)
        keys("enter", 1)
    ok = until(lambda: re.search(r"connected to", p.text()[since:]), 20)
    check(ok, f"{name}: connected", p.text()[since:][-300:])
    time.sleep(3)
    # 0.1.2 opens a window of its own for the session.
    own = next((x for x in windows(p.pid) if x[0] != w[0] and x[3] and x[4][2] > 400), None)
    if own:
        say("the session's own window:", own)
        u.SetWindowPos(own[0], W.HWND(0), 0, 0, 1136, 759, 0)
        u.GetWindowRect(own[0], C.byref(r))
        box = (max(r.left, 0), max(r.top, 0), r.right, r.bottom)
    time.sleep(3)
    f = shot(f"{name}-session")
    m = mostly(f, (box[0] + 100, box[1] + 230, box[2] - 40, box[3] - 40))
    say("\n".join(l for l in p.text().splitlines() if re.search(r"adapter|GPU|dx12|d3d|gles|Direct", l))[:6000])
    return m, p, box


@part
def the_released_one():
    r = session(MINE, "nogpu-012")
    if r:
        if check(r[0][1] > 3, "0.1.2 shows the other computer's screen", r[0]):
            measure(r[1], r[2], "0.1.2", styles=False)
        r[1].kill()


@part
def this_one():
    r = session(app(), "nogpu-new")
    if r:
        if check(r[0][1] > 3, "this version shows the other computer's screen", r[0]):
            measure(r[1], r[2], "this version")
        r[1].kill()


@part
def this_one_without_the_plate():
    """Is it the plate's own drawing that takes the software adapter away from the session's?"""
    for s in ("off", "still"):
        r = session(app(), f"nogpu-{s}", scene=s)
        if r:
            if check(r[0][1] > 3, f"with the 3D scene {s} this version shows the other computer's screen", r[0]):
                measure(r[1], r[2], f"3D scene {s}", styles=s == "off")
            r[1].kill()


@part
def graphics_driver_restarts():
    """The display adapter is switched off and on while a session runs, as at a driver update."""
    r = session(app(), "nogpu-lost", scene="off")
    if not r:
        return
    m, p, box = r
    i = ps("(Get-PnpDevice -Class Display -PresentOnly | Select -First 1).InstanceId", quiet=True)[1].strip()
    sh(["pnputil", "/disable-device", i])
    time.sleep(4)
    sh(["pnputil", "/enable-device", i])
    time.sleep(8)
    set_resolution(1920, 1080)
    time.sleep(2)
    f = shot("nogpu-after-driver")
    check(p.alive(), "after the display driver went and came back the program runs", p.text()[-300:])
    after = mostly(f, (box[0] + 100, box[1] + 230, box[2] - 40, box[3] - 40))
    note("the session's picture before and after the display driver went and came back", (m, after))
    say("\n".join(l for l in p.text().splitlines() if re.search(r"lost|GPU views|removed", l))[-1500:])
    p.kill()


@part
def plate_without_it():
    """Home with computers on it, where the plate can't be drawn."""
    names = ["Office PC", "Studio Mac", "Reception", "Warehouse", "Accounts"]
    t = int(time.time())
    quiet_config("plate", recent=[str(100000001 + i) for i in range(5)], peers={str(100000001 + i): dict(alias=n, hostname=n, username="", os="windows", favorite=False, last=t - 60 * i) for i, n in enumerate(names)})
    w = Win("plate")
    time.sleep(2)
    f = shot("nogpu-plate")
    seen = [n for n in names if where(f, n, box=w.box())]
    check(len(seen) == 5, "every computer can be seen by name", seen)
    p = where(f, names[2], box=w.box())
    if p:
        click_at(*p, wait=2)
        shot("nogpu-plate-picked")
    w.p.stop()


if __name__ == "__main__":
    main()

"""A Windows computer without a graphics card, as virtual machines and servers are: does the visitor see the other computer's screen, how many pictures a second, at what load, and where do clicks land?
The released 0.1.2 and this version, one after the other. The host is in a second person's session on the same machine, so its screen isn't the visitor's own."""
import urllib.request
import live
import win_two as T
from win32 import *

live.PARTS.clear()
there, TWO = T.there, T.TWO
H = {}
MINE = pathlib.Path(os.environ["LOCALAPPDATA"]) / "Programs" / "Orbitdesk" / "orbitdesk.exe"
MARK, AT = (255, 0, 255), (500, 500)
# Some 60 changes a second in grey, and a square to aim at.
BUSY = f"""
import tkinter as t
r = t.Tk(); r.overrideredirect(True); r.geometry("480x320+640+120"); r.attributes("-topmost", True)
c = t.Canvas(r, width=480, height=320, highlightthickness=0); c.pack()
b = [c.create_rectangle(i * 16, 0, i * 16 + 16, 320, width=0) for i in range(30)]
m = t.Toplevel(r); m.overrideredirect(True); m.geometry("40x40+{AT[0] - 20}+{AT[1] - 20}"); m.attributes("-topmost", True); m.configure(bg="#ff00ff")
n = 0
def go():
    global n
    n += 1
    for i, x in enumerate(b): c.itemconfig(x, fill="#" + "%02x" % ((n * 7 + i * 9) % 256) * 3)
    r.after(15, go)
go(); r.mainloop()
"""


def guid(s):
    import uuid
    return (C.c_byte * 16).from_buffer_copy(uuid.UUID(s).bytes_le)


@part
def begin():
    T.begin()
    tesseract()
    ps("Get-CimInstance Win32_VideoController | Format-List Name, VideoProcessor, DriverVersion, Status")
    d, r = C.c_void_p(), {}
    try:
        d12, d11 = C.WinDLL("d3d12"), C.WinDLL("d3d11")
        r["Direct3D 12, first adapter"] = hex(d12.D3D12CreateDevice(None, 0xB000, C.byref(guid("189819f1-1db6-4b57-be54-1821339b85f7")), C.byref(d)) & 0xFFFFFFFF)
        for n, t in (("hardware", 1), ("software (WARP)", 5)):
            r[f"Direct3D 11, {n}"] = hex(d11.D3D11CreateDevice(None, t, None, 0, None, 0, 7, C.byref(d), None, None) & 0xFFFFFFFF)
    except Exception as e:
        r["error"] = repr(e)
    note("what Windows can do on this machine (0x0 is yes)", r)
    d = TWO / "host"
    quiet_config("two")
    shutil.copytree(WORK / "two", d, dirs_exist_ok=True)
    (TWO / "prog").mkdir(exist_ok=True)
    shutil.copy(app(), TWO / "prog" / "orbitdesk.exe")
    (TWO / "busy.py").write_text(BUSY)
    sh(["icacls", str(TWO), "/grant", "Everyone:(OI)(CI)F", "/T"], quiet=True)
    there(f"$env:ORBITDESK_CONFIG_DIR='{d}'; $env:ORBITDESK_SERVER='ws://{SERVER}'; $env:RUST_LOG='info,wgpu=warn,wgpu_core=warn,wgpu_hal=warn,naga=warn'; $env:ORBITDESK_TEST_NO_REBOOT='1'; "
          "Start-Process C:\\two\\prog\\orbitdesk.exe host -WindowStyle Hidden -RedirectStandardOutput C:\\two\\host.log -RedirectStandardError C:\\two\\host.err; "
          f"Start-Process '{sys.executable}' C:\\two\\busy.py -WindowStyle Hidden -RedirectStandardError C:\\two\\busy.err")
    H["id"] = until(lambda: json.loads((d / "config.json").read_text(encoding="utf-8")).get("last_id"), 30, 0.5)
    v = visitor("v", H["id"], "--wait", "1", "--snapshot", OUT / "nogpu-truth.png")
    v.done(40)
    check(find_mark(OUT / "nogpu-truth.png", (0, 0, *image(OUT / "nogpu-truth.png").size)), "the picture that is sent has the square in it", (mostly(OUT / "nogpu-truth.png"), there("Get-Content C:\\two\\busy.err")))
    S = WORK / "released-0.1.2-setup.exe"
    urllib.request.urlretrieve("https://github.com/FablePeak/orbitdesk/releases/download/v0.1.2/orbitdesk-0.1.2-windows-x86_64-setup.exe", S)
    subprocess.run([str(S), "/S", "/CURRENTUSER", "/NORUN"])


def rate(x, y, secs=6.0):
    """How often a small piece of the screen changes in a second."""
    dc, mem = u.GetDC(None), g.CreateCompatibleDC(None)
    bm = g.CreateCompatibleBitmap(W.HDC(dc), 24, 24)
    g.SelectObject(W.HDC(mem), W.HGDIOBJ(bm))
    buf = C.create_string_buffer(24 * 24 * 4)
    n, looks, last, end = 0, 0, None, time.time() + secs
    while time.time() < end:
        g.BitBlt(W.HDC(mem), 0, 0, 24, 24, W.HDC(dc), int(x) - 12, int(y) - 12, 0xCC0020)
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


host_cpu = lambda: float((there("[string](Get-Process orbitdesk -ErrorAction SilentlyContinue | Where SessionId -eq (Get-Process -Id $PID).SessionId | Measure CPU -Sum).Sum") or "0").replace(",", "."))


def find_mark(f, box):
    """The middle of the square: where such pixels lie thickest."""
    im = image(f).crop(tuple(map(int, box)))
    px = im.load()
    pts = [(x, y) for y in range(0, im.height, 2) for x in range(0, im.width, 2) if all(abs(a - b) < 60 for a, b in zip(px[x, y], MARK))]
    if len(pts) < 6:
        return None
    near = lambda p, r: [q for q in pts if abs(q[0] - p[0]) <= r and abs(q[1] - p[1]) <= r]
    best = near(max(pts[:: max(1, len(pts) // 400)], key=lambda p: len(near(p, 8))), 24)
    return box[0] + sum(p[0] for p in best) / len(best), box[1] + sum(p[1] for p in best) / len(best)


def moving_spot(box):
    """What changes comes round again after some seconds: looked at after different times."""
    return next((s for s in (changed_after(box, t) for t in (2.5, 1.7, 0.9)) if s), None)


def changed_after(box, t):
    """The middle of what changes in the window."""
    a = image(shot("look")).crop(box).convert("L")
    time.sleep(t)
    b = image(shot("look")).crop(box).convert("L")
    pa, pb = a.load(), b.load()
    pts = [(x, y) for y in range(0, a.height, 4) for x in range(0, a.width, 4) if abs(pa[x, y] - pb[x, y]) > 12]
    if len(pts) < 20:
        return None
    xs, ys = sorted(p[0] for p in pts), sorted(p[1] for p in pts)
    return box[0] + xs[len(xs) // 2], box[1] + ys[len(ys) // 2]


def press_text(t):
    """Letters as keys, for a program that takes no others."""
    for c in t:
        v = u.VkKeyScanW(ord(c))
        down = ([0x10] if v & 0x100 else []) + [v & 0xFF]
        for x in down:
            send(key_event(x))
        for x in reversed(down):
            send(key_event(x, flags=2))
        time.sleep(0.03)
    time.sleep(0.3)


def session(exe, name, **more):
    """A session in the program's window. Gives the program, its window and where the window is."""
    quiet_config(name, default_password=PW, **more)
    p = Proc([exe], name, dict(env_of(name), RUST_LOG="info,nsh_engine=debug,wgpu_core=info,wgpu_hal=info,naga=warn"))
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

    def box_of(h):
        u.GetWindowRect(h, C.byref(r))
        return max(r.left, 0), max(r.top, 0), r.right, r.bottom

    box = box_of(w[0])
    a = until(lambda: where(shot("look"), "Remote ID", box=box), 15, 0.5)
    shot(f"{name}-home")
    if not a:
        check(False, f"{name}: the box for the ID", text_of(shot("look"), box=box)[:300])
        return None
    click_at(*a)
    press_text(H["id"])
    shot(f"{name}-typed")
    since = len(p.text())
    keys("enter", 1.5)
    if until(lambda: where(shot("look"), "Password", box=box), 5, 0.5) and not re.search("connected to", p.text()[since:]):
        press_text(PW)
        keys("enter", 1)
    ok = until(lambda: re.search(r"connected to", p.text()[since:]), 20)
    check(ok, f"{name}: connected", p.text()[since:][-300:])
    time.sleep(3)
    h = w[0]
    # 0.1.2 opens a window of its own for the session.
    own = next((x for x in windows(p.pid) if x[0] != w[0] and x[3] and x[4][2] > 400), None)
    if own:
        say("the session's own window:", own)
        h = own[0]
        u.SetWindowPos(h, W.HWND(0), 0, 0, 1136, 759, 0)
        box = box_of(h)
    time.sleep(3)
    f = shot(f"{name}-session")
    say("\n".join(l for l in p.text().splitlines() if re.search(r"adapter|GPU|dx12|d3d|gles|Direct", l))[:4000])
    return p, h, box, f


def shown(s, what):
    """Whether the other screen is there: its square and its changes, not only some colours."""
    p, h, box, f = s
    inner = (box[0] + 76, box[1] + 90, box[2] - 10, box[3] - 10)
    m = find_mark(f, inner)
    return check(m, f"{what} shows the other computer's screen", mostly(f, inner))


def measure(s, what, styles=()):
    p, h, box, f = s
    inner = (box[0] + 76, box[1] + 90, box[2] - 10, box[3] - 10)
    spot = moving_spot(inner)
    if check(spot, f"{what}: the changes on the other screen are seen"):
        a, b, t = cpu(p.pid), host_cpu(), time.time()
        r = rate(*spot)
        t = time.time() - t
        note(f"{what}: pictures a second (looks a second), processor in per cent of one core: visitor, host", (r, round(100 * (cpu(p.pid) - a) / t), round(100 * (host_cpu() - b) / t)))
    if not styles:
        return
    w = Win.__new__(Win)
    w.name, w.p, w.h = what, p, h
    for s_ in styles:
        w.front()
        w.tool("picture")
        if not w.click_text(s_, must=False, wait=1.5):
            check(False, f"{what}: the menu has {s_}")
            keys("esc")
            continue
        f = shot("nogpu-" + re.sub(r"[^a-z]+", "-", (what + " " + s_).lower()))
        q = find_mark(f, inner)
        if check(q, f"{what}, {s_}: the picture shows its square"):
            # Larger than the window, the picture goes along with the pointer: the click comes once the square is under it.
            for _ in range(8):
                u.SetCursorPos(int(q[0]), int(q[1]))
                time.sleep(1)
                q2 = find_mark(shot("look"), inner)
                if not q2 or abs(q2[0] - q[0]) < 3 and abs(q2[1] - q[1]) < 3:
                    break
                q = q2
            click_at(*q, wait=1)
            c = there('$p = [Windows.Forms.Cursor]::Position; "$($p.X),$($p.Y)"') or "0,0"
            x, y = map(int, c.split(","))
            check(abs(x - AT[0]) < 5 and abs(y - AT[1]) < 5, f"{what}, {s_}: a click lands where it was aimed", f"wanted {AT}, got {(x, y)}")


def one(exe, name, what, styles=(), **more):
    t = time.time()
    s = session(exe, name, **more)
    if s:
        if shown(s, what):
            measure(s, what)
            if exe != MINE:
                # Slow drawing makes it look for a card again after a while, and then the processor draws.
                time.sleep(max(0, 45 - (time.time() - t)))
                measure(s, what + ", 45 s after the start", styles)
                say("\n".join(l for l in s[0].text().splitlines() if "drawing with" in l or "no graphics" in l))
        s[0].kill()


@part
def the_released_one():
    one(MINE, "nogpu-012", "0.1.2")


@part
def this_one():
    one(app(), "nogpu-new", "this version", ("Original size", "Stretch to fit", "Shrink to fit"))


looks = lambda p: len(re.findall(r"drawing with|no graphics adapter", p.text()))


@part
def away_and_back():
    """Home for a while with the session open and its screen changing, then the session again. And what Settings say."""
    s = session(app(), "nogpu-away")
    if not s:
        return
    p, h, box, f = s
    w = Win.__new__(Win)
    w.name, w.p, w.h = "nogpu-away", p, h
    inner = (box[0] + 76, box[1] + 90, box[2] - 10, box[3] - 10)
    spot = moving_spot(inner)
    r0 = rate(*spot) if spot else None
    a = looks(p)
    w.click(36, 96, wait=1)
    shot("nogpu-away-0")
    time.sleep(8)
    shot("nogpu-away-1")
    b = looks(p)
    w.click(36, 159, wait=3)
    shot("nogpu-away-back")
    r1 = rate(*spot) if spot else None
    check(r0 and r1 and r1[0] > r0[0] * 0.7, "back in the session it is as quick as before", (r0, r1, "looked for a card", a, b, looks(p)))
    u.ShowWindow(h, 6)
    time.sleep(8)
    u.ShowWindow(h, 9)
    time.sleep(3)
    shot("nogpu-minimised-back")
    r2 = rate(*spot) if spot else None
    check(r0 and r2 and r2[0] > r0[0] * 0.7, "minimised for a while and shown again it is as quick as before", (r0, r2, "looked for a card", looks(p)))
    w.click(36, w.size()[1] - 101, wait=1.5)
    f = shot("nogpu-settings")
    check(where(f, "graphics card", box=box), "Settings say why there is no plate", text_of(f, box=box)[:400])
    say("\n".join(l for l in p.text().splitlines() if "drawing with" in l or "no graphics" in l))
    p.kill()
    quiet_config("nogpu-vi", language="vi")
    v = Win("nogpu-vi")
    time.sleep(2)
    shot("nogpu-vi-home")
    v.click(36, v.size()[1] - 101, wait=1.5)
    shot("nogpu-vi-settings")
    v.p.kill()


@part
def this_one_without_the_plate():
    """Is it the plate's own drawing that takes the software adapter away from the session's?"""
    for x in ("off", "still"):
        one(app(), f"nogpu-{x}", f"this version, 3D scene {x}", ("Original size", "Stretch to fit", "Shrink to fit") if x == "off" else (), scene=x)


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


def display_driver_restarts():
    """The display adapter is switched off and on while the program runs, as at a driver's update: 0.1.2 and this version at the same moment."""
    ps_, hs = {}, {}
    for n, exe, more in (("012", MINE, {}), ("new", app(), {}), ("off", app(), dict(scene="off"))):
        quiet_config(f"drv-{n}", **more)
        ps_[n] = Proc([exe], f"drv-{n}", dict(env_of(f"drv-{n}"), RUST_LOG="info,wgpu=warn,wgpu_core=warn,wgpu_hal=warn,naga=warn"))
        w = until(lambda: next((w for w in windows(ps_[n].pid) if w[3].startswith("Orbitdesk") and w[4][2] > 400), None), 30)
        hs[n] = w and w[0]
        time.sleep(3)

    def look(when):
        out = {}
        for n, h in hs.items():
            if not h:
                continue
            u.ShowWindow(h, 9)
            u.SetWindowPos(h, W.HWND(-1), 0, 0, 0, 0, 0x1)
            time.sleep(2)
            f = shot(f"drv-{n}-{when}")
            r = W.RECT()
            u.GetWindowRect(h, C.byref(r))
            b = (max(r.left, 0), max(r.top, 0) + 40, r.right - 10, r.bottom - 10)
            out[n] = (mostly(f, b), bool(where(f, "Remote ID", box=b)))
            u.SetWindowPos(h, W.HWND(1), 0, 0, 0, 0, 0x3)
        return out

    a = look("before")
    say(a)
    i = ps("(Get-PnpDevice -Class Display -PresentOnly | Select -First 1).InstanceId", quiet=True)[1].strip()
    sh(["pnputil", "/disable-device", i])
    time.sleep(4)
    sh(["pnputil", "/enable-device", i])
    time.sleep(15)
    set_resolution(1920, 1080)
    names = {"012": "0.1.2", "new": "this version", "off": "this version, 3D scene off"}
    b = look("after")
    for n, v in b.items():
        check(a[n][1] and v[1], f"the display driver went and came back: {names[n]} can still be seen", dict(before=a[n], after=v, alive=ps_[n].alive()))
    for n, h in hs.items():
        u.ShowWindow(h, 6)
    time.sleep(2)
    c = look("minimised-and-back")
    for n, h in hs.items():
        u.SetWindowPos(h, W.HWND(0), 0, 0, 1000, 640, 0)
    time.sleep(2)
    d = look("resized")
    # A window that isn't drawn any more keeps its last picture: what is typed must show.
    for n, h in hs.items():
        u.ShowWindow(h, 9)
        u.SetWindowPos(h, W.HWND(-1), 0, 0, 1100, 700, 0)
        time.sleep(1)
        u.SetForegroundWindow(h)
        r = W.RECT()
        u.GetWindowRect(h, C.byref(r))
        b = (max(r.left, 0), max(r.top, 0) + 40, r.right - 10, r.bottom - 10)
        p = where(shot("look"), "Remote ID", box=b)
        seen = False
        if p:
            click_at(*p, wait=0.5)
            press_text("123456789")
            time.sleep(1.5)
            seen = "123456789" in re.sub(r"\s", "", text_of(shot(f"drv-{n}-typed"), box=b))
        check(seen, f"the display driver went and came back: {names[n]} shows what is typed into it", p)
        u.SetWindowPos(h, W.HWND(1), 0, 0, 0, 0, 0x3)
    for n in names:
        note(f"{names[n]}: after minimising and showing it again, after resizing it", (c.get(n), d.get(n)))
        say("\n".join(l for l in ps_[n].text().splitlines() if re.search(r"lost|removed|swap|suspend", l))[-1200:])
        ps_[n].kill()


if __name__ == "__main__":
    main()

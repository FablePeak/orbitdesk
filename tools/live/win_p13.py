"""The display adapter goes and comes back while the program runs, as when its driver is updated: for about 10 s, then for more than a minute.
Four copies at once: one with its window open, one in the tray, and a host's and a visitor's window with a session between them.
Counted: how often windows were made anew, whether the program started again, how many boxes came up, and whether the session went on."""
import threading
import win_nogpu as N
from win32 import *
import live

live.PARTS.clear()
H = {}
LOGS = "info,wgpu=warn,wgpu_core=warn,wgpu_hal=warn,naga=warn"


def image_of(pid):
    h = k.OpenProcess(0x1000, False, pid)
    if not h:
        return ""
    b, n = C.create_unicode_buffer(500), W.DWORD(500)
    k.QueryFullProcessImageNameW(W.HANDLE(h), 0, b, C.byref(n))
    k.CloseHandle(W.HANDLE(h))
    return b.value


class Look(threading.Thread):
    """Twice a second: the windows and boxes of each program of ours."""

    def __init__(self):
        super().__init__(daemon=True)
        self.boxes, self.most, self.wins, self.going, self.names = {}, 0, {}, True, {}

    def run(self):
        while self.going:
            now_ = 0
            for h, pid, cls, title, at, _ in windows(every=True):
                if cls not in ("#32770", "NshWindow"):
                    continue
                if self.names.setdefault(pid, image_of(pid)) and not self.names[pid].lower().endswith("orbitdesk.exe"):
                    continue
                if cls == "#32770" and u.IsWindowVisible(h):
                    now_ += 1
                    self.boxes.setdefault(h, (pid, title, time.strftime("%H:%M:%S")))
                elif cls == "NshWindow" and title:
                    self.wins.setdefault(pid, {}).setdefault(h, (title, time.strftime("%H:%M:%S")))
            self.most = max(self.most, now_)
            time.sleep(0.5)


def programs():
    o = ps("Get-CimInstance Win32_Process -Filter \"Name='orbitdesk.exe'\" | % { \"$($_.ProcessId) $($_.ParentProcessId) $($_.CommandLine)\" }", quiet=True)[1]
    return [(int(l.split()[0]), int(l.split()[1]), l.split(None, 2)[2] if len(l.split(None, 2)) > 2 else "") for l in o.splitlines() if l[:1].isdigit()]


def big(pid):
    return next((w for w in windows(pid) if w[2] == "NshWindow" and w[3].startswith("Orbitdesk") and "Connection" not in w[3] and w[4][2] > 400), None)


def typed_shows(pid, name):
    """A window that isn't drawn any more keeps its last picture: what is typed must show."""
    w = big(pid)
    if not w:
        shot(f"{name}-no-window")
        return None
    h = w[0]
    u.ShowWindow(h, 9)
    u.SetWindowPos(h, W.HWND(-1), 0, 0, 1100, 700, 0)
    send(key_event(0x87), key_event(0x87, flags=2))
    u.SetForegroundWindow(h)
    time.sleep(1.5)
    click_at(36, 130, wait=1)
    f = shot("look")
    p = where(f, "Remote ID", box=(0, 40, 1100, 700))
    if not p:
        # Something is in the box already: it is above its button.
        b = where(f, "Connect", box=(60, 150, 460, 330))
        p = (b[0], b[1] - 58) if b else None
    if p:
        click_at(*p, wait=0.5)
        keys("ctrl+a")
        type_text("123456789")
        time.sleep(1.5)
    f = shot(f"{name}-typed")
    u.SetWindowPos(h, W.HWND(1), 0, 0, 0, 0, 0x3)
    return "123456789" in re.sub(r"\s", "", text_of(f, box=(0, 40, 1100, 700)))


class ICON(C.Structure):
    _fields_ = [("cb", W.DWORD), ("hwnd", W.HWND), ("id", W.UINT), ("guid", C.c_byte * 16)]


def icons(pid):
    """The windows of a program that have an icon in the tray (nsh puts it on the window, as number 1)."""
    r = []
    for w in windows(pid, every=True):
        i, at = ICON(C.sizeof(ICON), w[0], 1), W.RECT()
        if C.windll.shell32.Shell_NotifyIconGetRect(C.byref(i), C.byref(at)) >= 0:
            r.append(w[0])
    return r


def icon_clicked(pid):
    """What Windows tells the program when its icon is clicked: NIN_SELECT."""
    i = icons(pid)
    for h in i[:1]:
        u.PostMessageW(W.HWND(h), 0x8006, 0, 0x10400)
    return i


def copy(name, *args, **more):
    shutil.rmtree(WORK / name, ignore_errors=True)
    quiet_config(name, default_password=PW, **more)
    return Proc([app(), *args], name, dict(env_of(name), RUST_LOG=LOGS))


def round_(secs, n):
    """One go: everything set up, the adapter off for `secs`, on again, what there is a minute and a half later."""
    what = f"adapter off for {secs} s"
    for p in programs():
        sh(["taskkill", "/F", "/PID", str(p[0])], quiet=True)
    set_resolution(1920, 1080)
    P = {"open": copy(f"{n}-open"), "tray": copy(f"{n}-tray", "--tray"), "host": copy(f"{n}-host")}
    check(until(lambda: big(P["open"].pid) and big(P["host"].pid), 30), f"{what}: the windows are there")
    hid = until(lambda: config(f"{n}-host").get("last_id"), 30, 0.5)
    busy = Proc([sys.executable, H["busy"]], f"{n}-busy")
    for p, x in (("open", 820), ("host", 820)):
        u.SetWindowPos(big(P[p].pid)[0], W.HWND(1), x, 300, 0, 0, 0x1)
    vis = Win(f"{n}-vis")
    P["vis"] = vis.p
    ok = vis.connect(hid)
    check(ok, f"{what}: a session from window to window")
    time.sleep(4)
    shot(f"{n}-0-before")
    spot = N.moving_spot((90, 100, vis.size()[0] - 10, vis.size()[1] - 10))
    r0 = N.rate(*spot) if spot else None
    look = Look()
    look.start()
    marks = {a: len(p.text()) for a, p in P.items()}
    pids = {a: p.pid for a, p in P.items()}
    i = ps("(Get-PnpDevice -Class Display -PresentOnly | Select -First 1).InstanceId", quiet=True)[1].strip()
    t0 = time.time()
    sh(["pnputil", "/disable-device", i])
    time.sleep(max(0, secs - (time.time() - t0)))
    shot(f"{n}-1-off")
    sh(["pnputil", "/enable-device", i])
    say("the adapter was off for", round(time.time() - t0, 1), "s")
    time.sleep(8)
    set_resolution(1920, 1080)
    shot(f"{n}-2-on-again")
    time.sleep(75)
    shot(f"{n}-3-later")
    said = lambda a: P[a].text()[marks[a]:]
    for a in P:
        t = said(a)
        note(f"{what}: {a}", dict(new_windows=t.count("making new ones"), starts_again=t.count("starting again"), same_process=P[a].alive(), refused=t.count("cannot create a window's swap chain"),
                                  windows=list(look.wins.get(pids[a], {}).values())))
        say(a, "\n".join(t.splitlines()[-25:])[-3000:])
    note(f"{what}: boxes in all, most at once", (len(look.boxes), look.most, list(look.boxes.values())))
    check(look.most <= 1, f"{what}: never more than one box at once", list(look.boxes.values()))
    say("programs", programs())
    gone = {a: bool(re.search(r"session.*ended|the other side closed|disconnected|connection.*lost", said(a))) for a in ("host", "vis")}
    check(not any(gone.values()) and P["host"].alive() and P["vis"].alive(), f"{what}: the session goes on, at the host and at the visitor", gone)
    w = big(P["vis"].pid)
    r1 = None
    if w:
        u.ShowWindow(w[0], 9)
        u.SetWindowPos(w[0], W.HWND(-1), 0, 0, 0, 0, 0x1)
        time.sleep(2)
        shot(f"{n}-4-visitor")
        spot = N.moving_spot((90, 100, w[4][2] - 10, w[4][3] - 10))
        r1 = N.rate(*spot) if spot else None
        u.SetWindowPos(w[0], W.HWND(-2), 0, 0, 0, 0, 0x3)
    check(r0 and r1 and r1[0] > r0[0] * 0.5, f"{what}: the visitor sees the other screen change as before", (r0, r1))
    # What was asked in a box is answered with yes: the program starts again.
    for h, (pid, title, _) in look.boxes.items():
        if u.IsWindow(W.HWND(h)):
            before = [p[0] for p in programs()]
            u.PostMessageW(W.HWND(h), 0x111, 1, 0)
            new = until(lambda: [p for p in programs() if p[0] not in before], 15, 1)
            check(new, f"{what}: OK in the box starts the program again", new)
    look.going = False
    # The one in the tray: its window is asked for, as by the icon.
    now_ = {a: P[a].pid if P[a].alive() else next((p[0] for p in programs() if p[1] == P[a].pid), None) for a in P}
    had = icon_clicked(now_["tray"] or 0)
    opened = until(lambda: big(now_["tray"] or 0), 15, 0.5)
    check(opened and len(had) == 1, f"{what}: one click on its icon opens the window of the one in the tray", (had, opened))
    time.sleep(6)
    shot(f"{n}-tray-opened")
    for a in ("open", "tray", "host", "vis"):
        check(now_[a] and typed_shows(now_[a], f"{n}-{a}"), f"{what}: {a} shows what is typed into it", dict(pid=now_[a], was=pids[a], new_windows=P[a].text()[marks[a]:].count("making new ones")))
    # The one whose windows were made anew: closed to the tray, and back.
    o = now_["open"]
    check(len(icons(o)) == 1, f"{what}: open still has one icon in the tray", icons(o))
    w = big(o)
    if w:
        u.PostMessageW(W.HWND(w[0]), 0x10, 0, 0)
        hidden = until(lambda: not big(o), 10, 0.5)
        icon_clicked(o)
        check(hidden and until(lambda: big(o), 15, 0.5) and typed_shows(o, f"{n}-open-again"), f"{what}: open, closed to the tray and opened from it, shows what is typed into it", (hidden, big(o)))
    busy.kill()
    for p in programs():
        sh(["taskkill", "/F", "/PID", str(p[0])], quiet=True)
    time.sleep(2)


@part
def begin():
    tesseract()
    server()
    # Beside the visitor's window, not over it.
    (WORK / "busy.py").write_text(re.sub(r"40x40\+\d+\+\d+", "40x40+1800+80", N.BUSY.replace("480x320+640+120", "480x320+1300+700")))
    H["busy"] = WORK / "busy.py"


@part
def ten_seconds():
    round_(10, "p13s")


@part
def more_than_a_minute():
    round_(75, "p13l")


if __name__ == "__main__":
    main()

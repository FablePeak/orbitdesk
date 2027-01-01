"""On Windows: screenshot (62), voice call without a microphone (64), reduced motion (115), RDP with mstsc and waking a computer (22), and every page in light and dark."""
import socket
from win32 import *
from PIL import ImageChops

H = {}


@part
def begin():
    set_resolution(1920, 1080)
    tesseract()
    server()
    quiet_config("visitor", default_password=PW)
    quiet_config("host")
    H["A"] = Win("host", x=780, y=300)
    until(lambda: config("host").get("last_id"), 20)
    H["id"] = config("host")["last_id"]
    H["B"] = Win("visitor", x=0, y=0)


def pictures():
    return pathlib.Path(ps("[Environment]::GetFolderPath('MyPictures')", quiet=True)[1].strip()) / "Orbitdesk"


@part
def screenshot():
    B = H["B"]
    B.front()
    B.connect(H["id"])
    time.sleep(2)
    shot("misc-session")
    d = pictures()
    before = set(d.glob("*")) if d.exists() else set()
    B.menu("actions", "Take screenshot", wait=0.7)
    f = shot("misc-shot-message")
    new = [p for p in (d.glob("*") if d.exists() else []) if p not in before]
    if check(new, "a file in Pictures\\Orbitdesk", [p.name for p in new]):
        shutil.copy(new[0], OUT / "shot-file.png")
        check(image(new[0]).size == (1920, 1080) and mostly(new[0])[1] > 3, "as large as the other screen, and not black", (image(new[0]).size, mostly(new[0])))
    check("creenshot" in text_of(f, box=B.box()), "the window says where it is", text_of(f, box=B.box())[:400])


@part
def voice_without_devices():
    A, B = H["A"], H["B"]
    sh("powershell -Command \"Get-CimInstance Win32_SoundDevice | Select Name, Status | Format-List\"")
    B.front()
    B.tool("call", wait=1.5)
    f = shot("misc-call")
    note("the visitor's window after Voice call, with no microphone", text_of(f, box=B.box())[:500])
    time.sleep(2)
    w = next((x for x in windows(A.p.pid) if x[2] == "NshWindow" and x[3] != "Orbitdesk"), None)
    note("the host's connection window", w)
    if w:
        u.SetWindowPos(w[0], W.HWND(0), 1300, 20, 0, 0, 0x1)
        u.SetForegroundWindow(w[0])
        time.sleep(0.6)
        box = (1300, 20, 1900, 900)
        f = shot("misc-call-asked")
        t = text_of(f, box=box)
        check("call" in t.lower(), "the host is asked", t[:400])
        p = where(f, "Answer", box=box)
        if p:
            click_at(*p, wait=2)
            f = shot("misc-call-answered")
            note("answered without a microphone: the host's window", text_of(f, box=box)[:500])
            B.front()
            f = shot("misc-call-visitor")
            note("and the visitor's", text_of(f, box=B.box())[:500])
    check(A.p.alive() and B.p.alive(), "both programs are still there")
    B.front()
    B.tool("disconnect", wait=2)


def rate(w, name, n=10):
    """How much of the window is still moving after going to another page."""
    w.click(36, 155, wait=1.5)
    x, y = w.origin()
    u.SetCursorPos(x + 36, y + 96)
    time.sleep(0.5)
    send(mouse_event(2))
    send(mouse_event(4))
    from PIL import ImageGrab
    fs = []
    for _ in range(n):
        fs.append(ImageGrab.grab(bbox=w.box()))
        time.sleep(0.03)
    time.sleep(1.5)
    last = ImageGrab.grab(bbox=w.box())
    last.save(OUT / f"{name}-end.png")
    out = []
    for i, f in enumerate(fs):
        if i in (1, 3):
            f.save(OUT / f"{name}-{i}.png")
        d = ImageChops.difference(f.convert("L"), last.convert("L")).resize((300, 200))
        out.append(round(sum(1 for p in d.getdata() if p > 20) / 60000, 4))
    return out


def animations(on_):
    """The switch "Show animations in Windows"."""
    u.SystemParametersInfoW(0x1043, 0, C.c_void_p(1 if on_ else 0), 3)
    v = W.BOOL()
    u.SystemParametersInfoW(0x1042, 0, C.byref(v), 0)
    say("animations", bool(v.value))
    time.sleep(1.5)


@part
def reduced_motion():
    for n in ("A", "B"):
        H[n].p.stop()
    known = next(iter(config("visitor").get("peers", {}).values()), {})
    quiet_config("motion")
    change_config("motion", peers={f"10000000{i}": dict(known, alias=f"Computer {i}") for i in range(1, 7)})
    animations(True)
    w = Win("motion", x=300, y=100)
    a = rate(w, "motion-on")
    animations(False)
    b = rate(w, "motion-off-live")
    for n, (x, y) in {"sessions": (36, 155), "files": (36, 215), "incoming": (36, 275), "settings": (36, w.size()[1] - 100), "account": (36, w.size()[1] - 40)}.items():
        w.click(x, y, wait=0.6)
        shot(f"motion-off-{n}")
    w.home()
    f = shot("motion-off-home")
    p = where(f, "Computer 4", box=w.box()) or where(f, "Computer 3", box=w.box())
    if p:
        click_at(*p, wait=0.05)
        x = shot("motion-off-front1")
        time.sleep(1.5)
        y = shot("motion-off-front2")
        d = ImageChops.difference(image(x).crop(w.box()).convert("L"), image(y).crop(w.box()).convert("L")).resize((300, 200))
        n = sum(1 for q in d.getdata() if q > 20) / 60000
        check(n < 0.01, "another computer comes to the front at once, without flying", n)
    w.p.stop()
    w = Win("motion", x=300, y=100)
    c = rate(w, "motion-off-start")
    animations(True)
    e = rate(w, "motion-on-again")
    note("part still moving, picture by picture", dict(on=a, off_while_running=b, off_at_start=c, on_again=e))
    check(sum(a[1:]) > 0.01, "with animations on, it moves", a)
    check(sum(b[1:]) < 0.01, "switched off while it runs: nothing moves", b)
    check(sum(c[1:]) < 0.01, "off at the start: nothing moves", c)
    check(sum(e[1:]) > 0.01, "on again while it runs: it moves again", e)
    w.p.stop()


@part
def pages():
    for theme in ("light", "dark"):
        quiet_config(f"page-{theme}", theme=theme)
        w = Win(f"page-{theme}", x=300, y=100)
        for n, (x, y) in {"home": (36, 96), "sessions": (36, 155), "files": (36, 215), "incoming": (36, 275), "settings": (36, w.size()[1] - 100), "account": (36, w.size()[1] - 40)}.items():
            w.click(x, y, wait=1.2)
            image(shot("look")).crop(w.box()).save(OUT / f"page-{theme}-{n}.png")
        w.p.stop()


@part
def folder_of_recordings():
    """Settings, General: Open folder."""
    w = Win("folder")
    w.click(36, w.size()[1] - 101, wait=1.5)
    if not w.click_text("Open folder", must=False, t=3):
        u.SetCursorPos(w.origin()[0] + 700, w.origin()[1] + 400)
        for _ in range(8):
            u.mouse_event(0x800, 0, 0, C.c_ulong(-360 & 0xFFFFFFFF), 0)
            time.sleep(0.3)
        w.click_text("Open folder", must=False, t=3)
    got = until(lambda: [x for x in windows() if x[2] == "CabinetWClass"], 15, 0.5)
    shot("misc-folder")
    check(got and "rec-folder" in got[0][3], "Open folder shows the folder of the recordings", got)
    for x in got or []:
        u.PostMessageW(x[0], 0x10, 0, 0)
    w.p.kill()


@part
def wake():
    s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    s.setsockopt(socket.SOL_SOCKET, socket.SO_BROADCAST, 1)
    s.bind(("", 9))
    s.settimeout(5)
    mac = "02:11:22:33:44:55"
    c, out = cli("visitor", "wake", mac)
    try:
        d, who = s.recvfrom(2000)
    except TimeoutError:
        d, who = b"", None
    check(c == 0 and d == b"\xff" * 6 + bytes.fromhex(mac.replace(":", "")) * 16, "the magic packet with the card's address, caught on UDP 9", (who, len(d), out))
    s.close()


def answers(port):
    try:
        socket.create_connection(("127.0.0.1", port), 2).close()
        return True
    except OSError:
        return False


@part
def rdp():
    """More ways to connect, RDP: mstsc on a tunnel to the host's own port 3389."""
    sh(r'reg add "HKLM\SYSTEM\CurrentControlSet\Control\Terminal Server" /v fDenyTSConnections /t REG_DWORD /d 0 /f & net start TermService', quiet=True)
    note("the host's Remote Desktop answers", bool(until(lambda: answers(3389), 20, 1)))
    p, i = host("rhost")
    w = H["B"] = Win("visitor", x=0, y=0)
    w.home()
    w.enter(i)
    w.more_ways()
    f = shot("rdp-menu")
    if not check(where(f, "RDP", box=w.box()), "More ways to connect has RDP", text_of(f, box=w.box())[:300]):
        return
    since = len(w.p.text())
    w.click_text("RDP", wait=1)
    w.password(since)
    time.sleep(6)
    cmd = ps("Get-CimInstance Win32_Process -Filter \"Name='mstsc.exe'\" | % CommandLine", quiet=True)[1].strip()
    m = re.search(r"/v:127\.0\.0\.1:(\d+)", cmd)
    check(m, "mstsc is started on the tunnel's address", cmd)
    time.sleep(6)
    f = shot("rdp-mstsc")
    t = text_of(f)
    check(re.search(r"credential|password|certificate|identity", t, re.I), "and it reached the host's Remote Desktop: it asks who you are", t[:500])
    check("opens a tunnel" in p.text(), "through the tunnel of the session", p.text()[-300:])
    sh("taskkill /F /IM mstsc.exe", quiet=True)
    time.sleep(6)
    f = shot("rdp-closed")
    note("after mstsc was closed: the session", (text_of(f, box=w.box())[:300], "ended on the host: " + str("ended" in p.text()[-300:])))
    w.p.stop()
    time.sleep(1)
    if m:
        check(not answers(int(m.group(1))), "the tunnel is closed with the program")
    check(until(lambda: re.search("session from .* ended", p.text()), 10), "and the session on the host")


if __name__ == "__main__":
    main()

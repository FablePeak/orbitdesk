"""What the visitor's own menus do, seen at the other computer or in the picture and not taken from the answer: follow the window in front, the other computer's sound off and on, the saved password for its sign-in screen, Ctrl+Alt+Del, Refresh, Restart with the wait for it to come back, Switch sides."""
import lin_voice as V
import lin_screens as L
import live
from live import *
import x11
from x11 import *

live.PARTS.clear()
H = {}
VIS = ("vis", "spk.monitor")


@part
def begin():
    check(install_app(), "installed")
    server()
    check(V.sound_server("host") and V.sound_server("vis"), "each side has sound of its own")
    H["ps"] = {s: f"unix:{WORK}/pulse-{s}/native" for s in ("host", "vis")}
    d = H["d"] = L.H["d"] = xorg(50)
    plug(d, *L.LAYOUT)
    L.H["layout"], L.H["spots"] = L.LAYOUT, L.paint(L.LAYOUT)
    b = WORK / "stubs"
    b.mkdir(exist_ok=True)
    (b / "systemctl").write_text(f"#!/bin/sh\necho systemctl \"$@\" >> {WORK}/asked.txt\n")
    (b / "systemctl").chmod(0o755)
    (WORK / "asked.txt").write_text("")
    H["env"] = dict(DISPLAY=d, PULSE_SERVER=H["ps"]["host"], PATH=f"{b}:{os.environ['PATH']}", ORBITDESK_TEST_NO_REBOOT="")
    H["p"], H["id"] = host("host", **H["env"])
    quiet_config("visitor", default_password=PW)
    v = H["v"] = Win("visitor", xvfb(60), PULSE_SERVER=H["ps"]["vis"])
    check(v.connect(H["id"]), "connected", v.p.text()[-400:])
    time.sleep(3)
    v.shot("seen-first")
    check(L.shown(v) == 0, "the first display is shown", L.shown(v))


def window_on(i, name):
    """A small window on a display, in front."""
    x, y, w, h = L.rects(L.LAYOUT)[i]
    Proc(["xterm", "-geometry", f"50x8+{x + 60}+{y + 60}", "-T", name, "-e", f"stty -echo -icanon; cat > {WORK}/{name}.txt"], name, dict(os.environ, DISPLAY=H["d"]))
    return until(lambda: (on(H["d"], ["xdotool", "search", "--name", f"^{name}$"])[1].split() or [None])[-1], 10)


def further_down(entry):
    """An entry of the picture's menu that is below its edge: the wheel over the menu brings it up."""
    v = H["v"]
    v.tool("picture")
    gx, gy, gw, gh = v.geo()
    on(v.d, ["xdotool", "mousemove", str(gx + int(v.bar_middle(gw)) - 190), str(gy + 400)])
    time.sleep(0.2)
    on(v.d, ["xdotool", "click", "--repeat", "12", "--delay", "40", "5"])
    time.sleep(0.8)
    v.click_text(entry, wait=0.4)


def front(w):
    on(H["d"], ["xdotool", "windowactivate", "--sync", w])


@part
def follow_the_window_in_front():
    v = H["v"]
    a, b = H["one"], H["two"] = window_on(0, "onone"), window_on(1, "ontwo")
    c = window_on(2, "onthree")
    front(a)
    time.sleep(1)
    front(b)
    time.sleep(3)
    check(L.shown(v) == 0, "not followed yet: the shown display stays", L.shown(v))
    further_down("Follow remote window focus")
    v.key("Escape")
    note("switched on while the window in front is on the second display: shown is", L.shown(v))
    for w, i, where_ in ((a, 0, "the first display"), (b, 1, "the display at the left edge"), (c, 2, "the display right of the others"), (b, 1, "the display at the left edge"), (c, 2, "the display right of the others, again"), (a, 0, "the first display")):
        front(w)
        ok = until(lambda: L.shown(v) == i, 8)
        v.shot(f"seen-follow-{i}")
        check(ok, f"follow the window in front: it is on {where_}, which is shown", (L.shown(v), on(H["d"], "xprop -root _NET_ACTIVE_WINDOW; xwininfo -id " + w + " | grep -i 'upper-left\\|width'")[1]))
    further_down("Follow remote window focus")
    v.key("Escape")
    front(b)
    time.sleep(4)
    check(L.shown(v) == 0, "switched off: it stays again", L.shown(v))
    further_down("Follow remote cursor")
    v.key("Escape")
    x, y, w, h = L.rects(L.LAYOUT)[2]
    on(H["d"], ["xdotool", "mousemove", str(x + w // 2), str(y + h // 2)])
    ok = until(lambda: L.shown(v) == 2, 8)
    check(ok, "follow the cursor: the display it is on is shown", L.shown(v))
    further_down("Follow remote cursor")
    v.key("Escape")
    front(a)
    time.sleep(1)


@part
def follow_side_by_side():
    """The usual desk: two displays beside each other, the same height at the top."""
    v, a, b = H["v"], H["one"], H["two"]
    two = [(0, "1920x1080", "0x0"), (1, "1280x1024", "1920x0")]
    unplug(H["d"], 2)
    plug(H["d"], *two)
    L.H["layout"], L.H["spots"] = two, L.paint(two)
    for w, x in ((a, 200), (b, 2100)):
        on(H["d"], ["xdotool", "windowmove", w, str(x), "150"])
    front(a)
    time.sleep(4)
    further_down("Follow remote window focus")
    v.key("Escape")
    time.sleep(1)
    for w, i, where_ in ((b, 1, "right"), (a, 0, "left"), (b, 1, "right"), (a, 0, "left")):
        front(w)
        ok = until(lambda: L.shown(v) == i, 8)
        check(ok, f"two displays side by side: the window in front is on the {where_} one, which is shown", (L.shown(v), on(H["d"], "xwininfo -id " + w + " | grep -i 'upper-left\\|width'")[1]))
    v.shot("seen-follow-side")
    further_down("Follow remote window focus")
    v.key("Escape")


@part
def follow_one_above_the_other():
    v, a, b = H["v"], H["one"], H["two"]
    two = [(0, "1920x1080", "0x0"), (1, "1280x1024", "0x1080")]
    plug(H["d"], *two)
    L.H["layout"], L.H["spots"] = two, L.paint(two)
    for w, y in ((a, 150), (b, 1300)):
        on(H["d"], ["xdotool", "windowmove", w, "200", str(y)])
    front(a)
    time.sleep(4)
    further_down("Follow remote window focus")
    v.key("Escape")
    time.sleep(1)
    for w, i, where_ in ((b, 1, "lower"), (a, 0, "upper"), (b, 1, "lower"), (a, 0, "upper")):
        front(w)
        ok = until(lambda: L.shown(v) == i, 8)
        check(ok, f"two displays one above the other: the window in front is on the {where_} one, which is shown", (L.shown(v), on(H["d"], "xwininfo -id " + w + " | grep -i 'upper-left\\|width'")[1]))
    further_down("Follow remote window focus")
    v.key("Escape")


@part
def a_desktop_scaled_to_twice():
    """Displays side by side and everything drawn at twice the size (Xft.dpi 192, as GNOME and others set it)."""
    v, a, b = H["v"], H["one"], H["two"]
    two = [(0, "1920x1080", "0x0"), (1, "1280x1024", "1920x0")]
    plug(H["d"], *two)
    for w, x in ((a, 200), (b, 2100)):
        on(H["d"], ["xdotool", "windowmove", w, str(x), "150"])
    L.H["layout"], L.H["spots"] = two, L.paint(two)
    home = lambda: on(H["d"], ["xdotool", "mousemove", "500", "500"])
    for dpi in (96, 144, 192):
        on(H["d"], f"printf 'Xft.dpi:\\t{dpi}\\n' | xrdb -load; xrdb -query")
        what = f"at {dpi * 100 // 96} %"
        H["p"].stop()
        H["p"], H["id"] = host("host", **H["env"])
        v.p.kill()
        v = H["v"] = Win("visitor", v.d, PULSE_SERVER=H["ps"]["vis"])
        home()
        front(a)
        v.connect(H["id"])
        time.sleep(3)
        v.shot(f"seen-scaled-{dpi}")
        c = visitor("w", H["id"], "--move", "800,600", "--wait", "2", "--snapshot", OUT / f"seen-scaled-{dpi}-snap.png", log=f"w-{dpi}")
        c.wait_for("connected;", 15)
        time.sleep(2)
        at = on(H["d"], "xdotool getmouselocation")[1]
        c.done(20)
        f = OUT / f"seen-scaled-{dpi}-snap.png"
        note(f"{what}: the picture's size", image(f).size if f.exists() else None)
        check("x:800 y:600" in at, f"{what}: the visitor's pointer lands where it points", at)
        home()
        time.sleep(1)
        further_down("Follow remote cursor")
        v.key("Escape")
        time.sleep(1.5)
        for x, i, where_ in ((2500, 1, "right"), (700, 0, "left"), (1700, 0, "left, near its right edge"), (2000, 1, "right, near its left edge"), (300, 0, "left")):
            on(H["d"], ["xdotool", "mousemove", str(x), "400"])
            ok = until(lambda: L.shown(v) == i, 6)
            check(ok, f"{what}, follow the cursor: it is on the {where_} display, which is shown", L.shown(v))
        further_down("Follow remote cursor")
        v.key("Escape")
        further_down("Follow remote window focus")
        v.key("Escape")
        time.sleep(1.5)
        for w, i, where_ in ((b, 1, "right"), (a, 0, "left"), (b, 1, "right"), (a, 0, "left")):
            front(w)
            ok = until(lambda: L.shown(v) == i, 6)
            check(ok, f"{what}, follow the window in front: it is on the {where_} display, which is shown", L.shown(v))
        further_down("Follow remote window focus")
        v.key("Escape")
    on(H["d"], "printf 'Xft.dpi:\\t96\\n' | xrdb -load")
    H["p"].stop()
    H["p"], H["id"] = host("host", **H["env"])
    v.p.kill()
    v = H["v"] = Win("visitor", v.d, PULSE_SERVER=H["ps"]["vis"])
    v.connect(H["id"])


@part
def the_other_computers_sound_off():
    v = H["v"]
    V.tone("host", 440).stop()
    Proc(["pacat", "-d", "spk", "--latency-msec=100", "--format=s16le", "--rate=48000", "--channels=1", "--raw", WORK / "tone440.raw"], "tone-own", dict(os.environ, PULSE_SERVER=H["ps"]["host"]))
    ok = until(lambda: V.level(VIS, 440, 0.5)[0] > 0.03, 12)
    check(ok, "the visitor hears what the other computer plays", V.level(VIS, 440))
    v.tool("sound")
    ok = until(lambda: V.level(VIS, 440, 0.5)[0] < 0.005, 6)
    v.shot("seen-muted")
    check(ok, "the button: it is quiet", V.level(VIS, 440))
    v.tool("sound")
    ok = until(lambda: V.level(VIS, 440, 0.5)[0] > 0.03, 8)
    check(ok, "again: it is back", V.level(VIS, 440))


@part
def password_for_the_sign_in_screen():
    v = H["v"]
    f = WORK / "onone.txt"
    front(H["one"])
    time.sleep(1)
    n = len(f.read_text(errors="replace"))
    v.menu("actions", "OS password")
    time.sleep(0.8)
    v.shot("seen-os-password")
    w = "made-Up_word 7"
    v.type(w)
    v.key("Return", wait=2)
    t = f.read_text(errors="replace")[n:]
    check(w in t, "the OS password is typed at the other computer", repr(t))
    note("and Enter after it", "\n" in t or "\r" in t)


@part
def ctrl_alt_del():
    v = H["v"]
    f = OUT / "keys-seen.txt"
    Proc(["sh", "-c", f"exec stdbuf -oL xinput test-xi2 --root > {f}"], "xi2", dict(os.environ, DISPLAY=H["d"]))
    time.sleep(1)
    v.menu("actions", "Insert Ctrl + Alt + Del")
    time.sleep(1.5)
    ev = re.findall(r"EVENT type \d+ \(Raw(KeyPress|KeyRelease)\)[\s\S]*?detail: (\d+)", f.read_text())
    down = [int(c) for k, c in ev if k == "KeyPress"]
    up = [int(c) for k, c in ev if k == "KeyRelease"]
    check({37, 64, 119} <= set(down) and set(down) <= set(up) and down.index(119) > max(down.index(37), down.index(64)), "Ctrl, Alt and Delete go down together at the other computer and come up again", ev)


@part
def refresh():
    """Nothing moves on the other screen, so nothing is sent; Refresh brings a whole picture."""
    v = H["v"]
    rx = lambda: int(re.search(r"lo: *(\d+)", open("/proc/net/dev").read()).group(1))
    sh("pkill -x pacat", quiet=True)
    # A still screen that is heavy to send: a page of letters without an order.
    i = L.shown(v)
    x, y, w, h = L.rects(L.H["layout"])[i]
    Proc(["xterm", "-geometry", f"110x40+{x + 40}+{y + 40}", "-T", "page", "-e", "head -c 9000 /dev/urandom | base64 -w 108; sleep 9999"], "page", dict(os.environ, DISPLAY=H["d"]))
    v.tool("sound")
    time.sleep(6)

    def weigh(do):
        """What comes over the line while the menu is used in the same way, with and without the last press."""
        a, t0 = rx(), time.time()
        do()
        while time.time() - t0 < 14:
            time.sleep(0.1)
        return rx() - a

    def only_open():
        v.tool("picture")
        gx, gy, gw, gh = v.geo()
        on(v.d, ["xdotool", "mousemove", str(gx + int(v.bar_middle(gw)) - 190), str(gy + 400)])
        on(v.d, ["xdotool", "click", "--repeat", "12", "--delay", "40", "5"])
        v.shot("look")
        v.key("Escape")
    got = [(weigh(only_open), weigh(lambda: further_down("Refresh"))) for _ in range(3)]
    v.shot("seen-refreshed")
    v.tool("sound")
    check(min(b for _, b in got) > max(a for a, _ in got) * 1.3 + 5000, "Refresh: the whole picture comes again", dict(bytes_without_and_with=got))


@part
def restart_and_wait():
    """The menu's Restart with its question; the host goes as in a restart and comes back half a minute later."""
    v = H["v"]
    v.menu("actions", "Restart remote device")
    time.sleep(1)
    f = v.shot("seen-restart-question")
    ws = [w for w in words(f) if w[0].strip() == "Restart"]
    note("the question", text_of(f)[:400])
    check((WORK / "asked.txt").read_text() == "", "nothing is asked of the system before the answer")
    if not ws:
        return check(False, "a button Restart")
    w = max(ws, key=lambda w: w[2])
    v.at(w[1] + w[3] // 2, w[2] + w[4] // 2, wait=1)
    ok = until(lambda: "reboot" in (WORK / "asked.txt").read_text(), 8)
    check(ok, "the other computer's system is asked to restart", (WORK / "asked.txt").read_text())
    H["p"].stop()
    since = len(v.p.text())
    time.sleep(3)
    v.shot("seen-restart-waiting")
    check(until(lambda: re.search(r"Waiting|come back|comp?ute\w* (to )?come|Restarting", text_of(v.shot("look"))), 8), "the visitor's window waits for it", text_of(v.shot("look"))[:400])
    time.sleep(22)
    H["p"], i = host("host", **H["env"])
    ok = until(lambda: re.search(r"connected to", v.p.text()[since:]), 60)
    time.sleep(3)
    v.shot("seen-restart-back")
    check(ok and L.shown(v) is not None, "it is back: the session is there again by itself, with a picture", (bool(ok), L.shown(v), text_of(v.shot("look"))[:300]))


@part
def camera():
    """A made-up camera with a moving, colourful picture, seen in the window; then one that another program holds, or that can't be opened: is the visitor told?"""
    sh("sudo DEBIAN_FRONTEND=noninteractive apt-get install -y -qq --no-install-recommends v4l2loopback-dkms ffmpeg 2>&1 | tail -1; sudo modprobe v4l2loopback exclusive_caps=1 card_label=made-up; sudo udevadm settle; sleep 2; sudo chmod 666 /dev/video*; ls -l /dev/video*", 400)
    ff = Proc(["ffmpeg", "-re", "-f", "lavfi", "-i", "testsrc2=size=1280x720:rate=30", "-pix_fmt", "yuyv422", "-f", "v4l2", "/dev/video0"], "camera")
    time.sleep(3)
    v = H["v"]
    n_cams = sh("ls /dev/video*", quiet=True)[1].split()
    note("cameras here", n_cams)

    def colours(f):
        x, y, w, h = v.geo()
        im = image(f).crop((x + 80, y + 130, x + w - 8, y + h - 8)).resize((64, 36))
        return len({tuple(c // 64 for c in p) for p in im.getdata()})

    def view(name):
        v.home()
        v.enter(H["id"])
        v.more_ways()
        since = len(v.p.text())
        v.shot(f"{name}-menu")
        v.click_text("View camera", wait=1)
        v.password(since)
        time.sleep(7)
        return v.shot(name)
    f = view("seen-camera")
    check(colours(f) > 14, "View camera: the camera's picture is in the window", (colours(f), text_of(f)[:200], H["p"].text()[-300:]))
    a = image(f)
    time.sleep(1.5)
    from PIL import ImageChops
    check(ImageChops.difference(a, image(v.shot("seen-camera-2"))).getbbox() is not None, "and it moves")
    for what, name, todo in (("a camera this program may not open", "shut", lambda: sh("sudo chmod 600 /dev/video*", quiet=True)), ("a camera that gives no picture", "still", lambda: (sh("sudo chmod 666 /dev/video*", quiet=True), ff.stop()))):
        v.p.kill()
        todo()
        time.sleep(2)
        v = H["v"] = Win("visitor", v.d, PULSE_SERVER=H["ps"]["vis"])
        since = len(H["p"].text())
        view(f"seen-camera-{name}")
        time.sleep(12)
        t = text_of(v.shot(f"seen-camera-{name}-later"))
        check(re.search(r"camera|picture", t, re.I), f"{what}: the visitor is told within 20 seconds", (t[:300], H["p"].text()[since:][-500:]))


@part
def switch_sides():
    """Each has a window and a screen in a colour of its own; afterwards the host looks at the visitor's."""
    v = H["v"]
    v.tool("disconnect", wait=2)
    d2 = xvfb(64)
    on(d2, "xsetroot -solid '#b02080'")
    on(v.d, "xsetroot -solid '#20b0c0'")
    h = Win("other", d2)
    until(lambda: config("other").get("last_id"), 20)
    i = config("other")["last_id"]
    check(v.connect(i), "connected to a computer with a window", v.p.text()[-300:])
    time.sleep(2)

    def has(w, c):
        im = image(w.shot("look")).resize((160, 100))
        return sum(L.near(p, c, 30) for p in im.getdata())
    a = has(v, (176, 32, 128))
    since = len(h.p.text())
    v.menu("actions", "Switch sides")
    ok = until(lambda: re.search("connected to", h.p.text()[since:]), 25)
    time.sleep(4)
    h.shot("seen-switched-other")
    v.shot("seen-switched-visitor")
    n = has(h, (32, 176, 192))
    check(a > 20 and ok and n > 20, "Switch sides: the other one now looks at the visitor's screen", dict(before=a, connected=bool(ok), now=n))


if __name__ == "__main__":
    main()

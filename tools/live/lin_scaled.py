"""P25: a Linux desktop drawn larger (Xft.dpi, as desktops write it), at 100, 125, 150 and 200 %, with two displays side by side, one above the other, and the second left of the first: the whole picture of each, the pointer in its four corners, privacy mode, another resolution, both ways of following."""
import lin_seen as Z
import lin_screens as L
import live
from live import *
import x11
from x11 import *
from scaled import *

live.PARTS.clear()
packages("python3-tk")
H = {}
LAYOUTS = {
    "beside": [(0, "1920x1080", "0x0"), (1, "1280x1024", "1920x0")],
    "above": [(0, "1920x1080", "0x1024"), (1, "1280x1024", "0x0")],
    "left": [(0, "1920x1080", "1280x0"), (1, "1280x1024", "0x0")],
}
SCALES = (96, 120, 144, 192)


@part
def begin():
    check(install_app(), "installed")
    server()
    d = H["d"] = L.H["d"] = Z.H["d"] = xorg(50)
    plug(d, *LAYOUTS["beside"])
    H["vd"] = xvfb(61)
    quiet_config("v")


def paint(layout):
    """Each display in its colour with a bright square near each corner; the same in a window, as desktops draw theirs."""
    from PIL import Image, ImageDraw
    r = L.rects(layout)
    im = Image.new("RGB", (max(x + w for x, y, w, h in r.values()), max(y + h for x, y, w, h in r.values())), (0, 0, 0))
    g = ImageDraw.Draw(im)
    spots = {}
    for i, (x, y, w, h) in r.items():
        g.rectangle((x, y, x + w - 1, y + h - 1), fill=L.COLOURS[i])
        spots[i] = [(x + a, y + b) for a in (50, w - 50) for b in (50, h - 50)]
        for a, b in spots[i]:
            g.rectangle((a - 18, b - 18, a + 18, b + 18), fill=L.MARK)
    im.save(WORK / "scaled.png")
    im.save(WORK / "root.png")
    on(H["d"], f"feh --no-fehbg --no-xinerama --bg-tile {WORK}/root.png")
    return spots


def at():
    m = re.search(r"x:(-?\d+) y:(-?\d+)", on(H["d"], "xdotool getmouselocation")[1])
    return tuple(map(int, m.groups())) if m else None


def level(f, layout):
    """Of each display in a picture of the real screen: its brightest place at the edges, and how bright nine tenths of it are at most."""
    im = image(f).convert("L")
    # The black's one line of words, in the middle of all displays together, which may be near the edge of one.
    a, b = im.size[0] // 2, im.size[1] // 2
    im.paste(0, (a - 130, b - 16, a + 130, b + 16))
    out = []
    for x, y, w, h in L.rects(layout).values():
        p = list(im.crop((x, y, x + w, y + h)).resize((64, 64)).getdata())
        # The black has one line of words in its middle; its edges have none.
        edge = [v for n, v in enumerate(p) if n // 64 in (0, 1, 62, 63) or n % 64 in (0, 1, 62, 63)]
        out.append((max(edge), sorted(p)[len(p) * 9 // 10]))
    return out


def pick(v, i, layout):
    """A display in the visitor's menu, by its size there or by its number."""
    if L.shown(v) == i:
        return True
    w, h = {n: m for n, m, _ in layout}[i].split("x")
    v.tool("displays")
    ws = words(v.shot("look"))
    t = [x for x in ws if w in x[0] and h in x[0] and "(" in x[0]] or [x for x in ws if "(" in x[0]][i:i + 1]
    if t:
        v.at(t[0][1] + 10, t[0][2] + 5, wait=2)
    else:
        v.key("Escape")
    return until(lambda: L.shown(v) == i, 6)


def corners(v, i, spots):
    """Each bright square of the picture clicked in the visitor's window: where the real pointer is then."""
    from PIL import Image
    x, y, w, h = v.geo()
    f = v.shot("look")
    box = (x + 74, y + 64, x + w, y + h)
    im = image(f)
    px = im.load()
    pts = [(a, b) for b in range(box[1], min(box[3], im.height), 2) for a in range(box[0], min(box[2], im.width), 2) if L.near(px[a, b], L.MARK, 70)]
    if len(pts) < 8:
        return {"no squares in the picture": len(pts)}
    cx, cy = (min(p[0] for p in pts) + max(p[0] for p in pts)) / 2, (min(p[1] for p in pts) + max(p[1] for p in pts)) / 2
    out = {}
    for n, (left, top) in enumerate(((True, True), (True, False), (False, True), (False, False))):
        q = [p for p in pts if (p[0] < cx) == left and (p[1] < cy) == top]
        want = spots[i][n]
        if not q:
            out[want] = "its square isn't in the picture"
            continue
        v.at(sum(p[0] for p in q) / len(q), sum(p[1] for p in q) / len(q), wait=0.6)
        got = at()
        if not got or abs(got[0] - want[0]) > 5 or abs(got[1] - want[1]) > 5:
            out[want] = got
    return out


def one(name, layout, dpi):
    what = f"{name}, {dpi * 100 // 96} %"
    spots = paint(layout)
    p, i = host("host", DISPLAY=H["d"], ORBITDESK_TEST_NO_REBOOT="1")
    r = L.rects(layout)
    x, y, w, h = r[0]
    on(H["d"], ["xdotool", "mousemove", str(x + 960), str(y + 700)])
    seen_whole(what, i, lambda n: shot(n, H["d"]), (w, h), (x, y, x + w, y + h))
    v = Z.H["v"] = Win(f"w-{name}-{dpi}", H["vd"])
    v.connect(i)
    time.sleep(1)
    for n in (1, 0):
        ok = pick(v, n, layout)
        bad = corners(v, n, spots) if ok else None
        check(ok and not bad, f"{what}, display {n + 1}: shown whole, and a click on each of its four corners lands there", bad if ok else "not shown: " + text_of(v.shot("look"))[:200])
        v.shot(f"scaled-{name}-{dpi}-display-{n + 1}")
    # Following, by windows and by the pointer.
    a, b = H["ones"]
    for win, n in ((a, 0), (b, 1)):
        on(H["d"], ["xdotool", "windowmove", win, str(r[n][0] + 300), str(r[n][1] + 300)])
    Z.front(a)
    for entry, move in (("Follow remote cursor", lambda n: on(H["d"], ["xdotool", "mousemove", str(r[n][0] + r[n][2] - 200), str(r[n][1] + r[n][3] - 200)])), ("Follow remote window focus", lambda n: Z.front((a, b)[n]))):
        try:
            Z.further_down(entry)
            v.key("Escape")
            time.sleep(1.5)
            got = []
            for n in (1, 0, 1, 0):
                move(n)
                until(lambda: L.shown(v) == n, 6)
                got.append((n, L.shown(v)))
            check(all(k == z for k, z in got), f"{what}, {entry.lower()}: the display it is on is shown, 4 of 4", got)
            Z.further_down(entry)
            v.key("Escape")
        except RuntimeError as e:
            check(False, f"{what}, {entry.lower()}", str(e)[:200])
    v.p.kill()
    # Privacy mode, with the picture in a window that covers it all.
    size = image(WORK / "scaled.png").size
    bg = Proc(["python3", "-c", f"import tkinter as t\nr=t.Tk();r.overrideredirect(1);r.geometry('{size[0]}x{size[1]}+0+0')\ni=t.PhotoImage(file='{WORK}/scaled.png');t.Label(r,image=i,bd=0,highlightthickness=0).pack()\nr.mainloop()"], "bg", dict(os.environ, DISPLAY=H["d"]))
    time.sleep(1.5)
    f = OUT / f"scaled-{name}-{dpi}-privacy.png"
    v = visitor("v", i, "--privacy", "--wait", "6", "--snapshot", f, log=f"v-privacy-{name}-{dpi}")
    real = f"scaled-{name}-{dpi}-privacy-real"
    seen = []

    def black():
        seen.append(level(shot(real, H["d"]), layout))
        return max(map(max, seen[-1])) < 12
    dark = until(black, 5, 0.3)
    check(dark, f"{what}, privacy mode: both displays are black from edge to edge", seen[-3:])
    v.done(30)
    until(lambda: min(map(min, level(shot("scaled-after", H["d"]), layout))) > 40, 10, 0.5)
    d = near(f, shot("scaled-after", H["d"]), (x, y, x + w, y + h)) if f.exists() else None
    check((d or 0) > 24, f"{what}, privacy mode: the visitor sees the whole display", dict(picture=image(f).size if f.exists() else None, dB=d))
    bg.kill()
    v = visitor("v", i, "--resolution", "1280x720", "--wait", "5", "--snapshot", OUT / f"scaled-{name}-{dpi}-size.png", log=f"v-size-{name}-{dpi}")
    ok = until(lambda: re.search(r"DUMMY0 connected.* 1280x720\+", on(H["d"], "xrandr")[1]), 10, 0.3)
    v.done(30)
    back = until(lambda: re.search(r"DUMMY0 connected.* 1920x1080\+", on(H["d"], "xrandr")[1]), 10, 0.3)
    f = OUT / f"scaled-{name}-{dpi}-size.png"
    got = image(f).size if f.exists() else None
    check(ok and back and got == (1280, 720), f"{what}: another resolution, seen in that size, and back at the end", (bool(ok), bool(back), got))
    plug(H["d"], *layout)
    p.stop()


@part
def as_in_012():
    """The released 0.1.2 on a desktop at 200 %: is it new?"""
    if "+beside" not in live.WAYS:
        return
    import urllib.request
    (WORK / "012").mkdir()
    urllib.request.urlretrieve("https://github.com/FablePeak/orbitdesk/releases/download/v0.1.2/orbitdesk-0.1.2-linux-x86_64.tar.gz", WORK / "012/old.tar.gz")
    sh(f"tar xzf {WORK}/012/old.tar.gz -C {WORK}/012", quiet=True)
    new, old = live.APP or app(), str(next(p for p in (WORK / "012").rglob("orbitdesk") if p.is_file()))
    paint(LAYOUTS["beside"])
    for dpi in (96, 192):
        on(H["d"], f"printf 'Xft.dpi:\\t{dpi}\\n' | xrdb -load")
        live.APP = old
        p, i = host(f"old-{dpi}", DISPLAY=H["d"])
        live.APP = new
        f = OUT / f"scaled-012-{dpi}.png"
        v = visitor("v", i, "--wait", "2", "--snapshot", f, log=f"v-012-{dpi}")
        v.done(30)
        d = near(f, shot("scaled-012-real", H["d"]), (0, 0, 1920, 1080)) if f.exists() else None
        v = visitor("v", i, "--move", "1900,1060", "--wait", "3", log="v-012-move")
        v.wait_for("connected;", 15)
        time.sleep(1.5)
        note(f"0.1.2 at {dpi * 100 // 96} %: the picture of a display of 1920x1080, how near to the real one, where the pointer lands for 1900,1060", (image(f).size if f.exists() else v.text()[-200:], d, at()))
        v.done(20)
        p.stop()


@part
def each_layout_and_scale():
    only = [a[1:] for a in live.WAYS] if getattr(live, "WAYS", None) else list(LAYOUTS)
    for name in only:
        layout = LAYOUTS[name]
        plug(H["d"], *layout)
        H["ones"] = H.get("ones") or (Z.window_on(0, "onone"), Z.window_on(1, "ontwo"))
        for dpi in SCALES:
            on(H["d"], f"printf 'Xft.dpi:\\t{dpi}\\n' | xrdb -load")
            one(name, layout, dpi)


if __name__ == "__main__":
    live.WAYS = [a for a in sys.argv[1:] if a.startswith("+")]
    sys.argv = sys.argv[:1]
    main()

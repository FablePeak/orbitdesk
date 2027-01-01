"""Rows 41 and 56: several displays of different sizes and places, their resolution, one unplugged, another go on the second one."""
from live import *
import x11
from x11 import *

packages(*BASE, "feh", "xserver-xorg-core", "xserver-xorg-video-dummy", "xserver-xorg-input-libinput")
H = {}
# Three displays, none of the same size, one to the left and lower than the first.
LAYOUT = [(0, "1920x1080", "1280x300"), (1, "1280x720", "0x500"), (2, "1024x768", "3200x0")]
COLOURS = {0: (40, 90, 160), 1: (30, 130, 70), 2: (150, 70, 40)}
MARK = (255, 0, 255)


def rects(layout):
    out = {}
    for i, m, p in layout:
        w, h = map(int, m.split("x"))
        x, y = map(int, p.split("x"))
        out[i] = (x, y, w, h)
    return out


def paint(layout, at=(0.25, 0.4)):
    """Each display in its own colour with one bright square; gives where the squares are."""
    from PIL import Image, ImageDraw
    r = rects(layout)
    im = Image.new("RGB", (max(x + w for x, y, w, h in r.values()), max(y + h for x, y, w, h in r.values())), (0, 0, 0))
    d = ImageDraw.Draw(im)
    spots = {}
    for i, (x, y, w, h) in r.items():
        d.rectangle((x, y, x + w - 1, y + h - 1), fill=COLOURS[i])
        sx, sy = x + int(w * at[0]), y + int(h * at[1])
        d.rectangle((sx - 15, sy - 15, sx + 15, sy + 15), fill=MARK)
        spots[i] = (sx, sy)
    im.save(WORK / "root.png")
    # Dot for dot: nothing that fits the picture to the screen.
    on(H["d"], f"feh --no-fehbg --no-xinerama --bg-tile {WORK}/root.png")
    return spots


def near(a, b, t=40):
    return all(abs(x - y) < t for x, y in zip(a, b))


def find_mark(f, box=None):
    """The middle of the bright square in a picture."""
    im = image(f)
    if box:
        im = im.crop(box)
    px = im.load()
    pts = [(x, y) for y in range(0, im.height, 2) for x in range(0, im.width, 2) if near(px[x, y], MARK, 70)]
    if len(pts) < 4:
        return None
    ox, oy = (box[0], box[1]) if box else (0, 0)
    return ox + sum(p[0] for p in pts) / len(pts), oy + sum(p[1] for p in pts) / len(pts)


def shown(w, box=None):
    """Which display a window of the visitor shows, by its colour."""
    f = w.shot("look")
    im = image(f)
    x, y, ww, h = box or w.geo()
    n = {}
    for px in im.crop((x + 80, y + 130, x + ww - 8, y + h - 8)).resize((60, 40)).getdata():
        for i, c in COLOURS.items():
            if near(px, c, 30):
                n[i] = n.get(i, 0) + 1
    return max(n, key=n.get) if n else None


def pointer():
    m = re.search(r"x:(\d+) y:(\d+)", on(H["d"], "xdotool getmouselocation")[1])
    return tuple(map(int, m.groups()))


def lands(w, i, what, box=None):
    """A click on the bright square in the visitor's window puts the pointer there on the host."""
    x, y, ww, h = box or w.geo()
    f = w.shot("look")
    p = find_mark(f, (x, y, x + ww, y + h))
    if not check(p, f"{what}: the picture shows its square"):
        w.shot("no-mark")
        return
    w.at(*p, wait=0.8)
    got, want = pointer(), H["spots"][i]
    scale = rects(H["layout"])[i][2] / ww
    check(abs(got[0] - want[0]) <= 3 + scale and abs(got[1] - want[1]) <= 3 + scale, f"{what}: a click lands where it was aimed", f"wanted {want}, got {got}")


@part
def begin():
    check(install_app(), "installed")
    server()
    H["d"] = xorg(50)
    plug(H["d"], *LAYOUT)
    H["layout"] = LAYOUT
    H["spots"] = paint(LAYOUT)
    on(H["d"], "xrandr --listmonitors", quiet=False)
    shot("screens-host", H["d"])
    H["p"], H["id"] = host("host", DISPLAY=H["d"])
    quiet_config("visitor", default_password=PW)
    H["v"] = Win("visitor", xvfb(60))
    check(H["v"].connect(H["id"]), "connected", H["v"].p.text()[-400:])
    time.sleep(3)
    H["v"].shot("screens-first")
    check(shown(H["v"]) == 0, "the first display is shown at the start", shown(H["v"]))
    lands(H["v"], 0, "display 1")


def order():
    """The program's own numbers: as the monitors are listed."""
    out = on(H["d"], "xrandr --listmonitors")[1]
    return [int(m) for m in re.findall(r"DUMMY(\d+)$", out, re.M)]


@part
def each_display():
    v = H["v"]
    v.tool("displays")
    f = v.shot("screens-menu")
    note("the menu of displays", [" ".join(t)[:200] for t in [text_of(f).split()]])
    v.key("Escape")
    sizes = {i: m for i, m, _ in LAYOUT}
    for i in (1, 2, 0):
        w, h = sizes[i].split("x")
        v.tool("displays")
        f = v.shot("look")
        # "Display 2  (1280×720)": by its size, which no other has.
        ws = [x for x in words(f) if w in x[0] and h in x[0] and "(" in x[0]]
        if not check(ws, f"the menu has the display of {sizes[i]}", text_of(f)[:500]):
            v.key("Escape")
            continue
        v.at(ws[0][1] + 10, ws[0][2] + 5, wait=2)
        check(until(lambda: shown(v) == i, 6), f"choosing the display of {sizes[i]} shows it", shown(v))
        v.shot(f"screens-{i}")
        lands(v, i, f"the display of {sizes[i]}")


def size_of(i):
    m = re.search(rf"DUMMY{i} connected (?:primary )?(\d+x\d+)\+(\d+)\+(\d+)", on(H["d"], "xrandr")[1])
    return m.group(1) if m else None


@part
def resolution_from_the_menu():
    """The visitor picks another size for the second display; the session's end puts it back."""
    v = H["v"]
    pick(v, 1)
    v.tool("displays")
    f = v.shot("screens-sizes")
    p = where(f, "Resolution 1024×576") or where(f, "Resolution 1024x576")
    ws = [x for x in words(f) if re.match(r"\d{3,4}.\d{3,4}$", x[0])]
    note("sizes offered for the second display", [x[0] for x in ws])
    t = next((x for x in ws if "960" in x[0] or "1024" in x[0] or "864" in x[0]), ws[-1] if ws else None)
    if not check(t, "the menu offers other sizes", text_of(f)[:600]):
        v.key("Escape")
        return
    v.at(t[1] + 10, t[2] + 5, wait=3)
    now = size_of(1)
    check(now and now != "1280x720", "choosing a size changes that display", now)
    check(size_of(0) == "1920x1080" and size_of(2) == "1024x768", "and no other", (size_of(0), size_of(2)))
    v.shot("screens-resized")
    lay = [LAYOUT[0], (1, now, "0x500"), LAYOUT[2]]
    H["layout"], H["spots"] = lay, paint(lay)
    time.sleep(2)
    check(shown(v) == 1, "the picture goes on in the new size", shown(v))
    lands(v, 1, "after the change")
    v.tool("disconnect", wait=3)
    check(until(lambda: size_of(1) == "1280x720", 8), "the end of the session puts the size back", size_of(1))
    H["layout"], H["spots"] = LAYOUT, paint(LAYOUT)


def pick(v, i):
    w, h = {i: m for i, m, _ in LAYOUT}[i].split("x")
    v.tool("displays")
    ws = [x for x in words(v.shot("look")) if w in x[0] and h in x[0] and "(" in x[0]]
    if ws:
        v.at(ws[0][1] + 10, ws[0][2] + 5, wait=2)
    else:
        v.key("Escape")
    return until(lambda: shown(v) == i, 5)


@part
def another_go_keeps_the_display():
    """Row 56: the host goes away while the second display is shown, and comes back."""
    v = H["v"]
    n = len(v.p.text())
    check(v.connect(H["id"]), "connected once more")
    time.sleep(2)
    check(pick(v, 2), "the third display is shown", shown(v))
    H["p"].kill()
    time.sleep(3)
    v.shot("screens-gone")
    H["p"], _ = host("host", DISPLAY=H["d"])
    # The last picture stays behind the question, so its colour says nothing: the button does.
    note("what the window offers", text_of(v.shot("look"))[:300])
    n = len(v.p.text())
    v.click_text("Reconnect", must=False, t=6)
    v.password(n)
    check(until(lambda: re.search(r"connected to", v.p.text()[n:]), 25), "Reconnect brings the session back", v.p.text()[n:][-300:])
    time.sleep(4)
    ok = until(lambda: shown(v) == 2, 30, 1)
    v.shot("screens-again")
    check(ok, "after another go the same display is shown", shown(v))
    lands(v, 2, "after another go")


@part
def one_unplugged():
    """The display that is being shown is pulled out."""
    v = H["v"]
    if shown(v) != 2:
        pick(v, 2)
    unplug(H["d"], 2)
    lay = LAYOUT[:2]
    H["layout"], H["spots"] = lay, paint(lay)
    time.sleep(6)
    f = v.shot("screens-unplugged")
    i = shown(v)
    check(i in (0, 1), "the shown display unplugged: another one is shown", (i, text_of(f)[:300]))
    if i is not None:
        lands(v, i, "after it was unplugged")
    v.tool("displays")
    f = v.shot("screens-unplugged-menu")
    # Resolution 1024x768 may still be there; the display in brackets may not.
    check(not [x for x in words(f) if "(1024" in x[0]], "the menu no longer has it", text_of(f)[:400])
    v.key("Escape")
    say(H["p"].text()[-1500:])
    plug(H["d"], *LAYOUT)
    H["layout"], H["spots"] = LAYOUT, paint(LAYOUT)
    time.sleep(5)
    v.tool("displays")
    f = v.shot("screens-plugged-menu")
    check([x for x in words(f) if "(1024" in x[0]], "plugged in again: the menu has it again", text_of(f)[:400])
    v.key("Escape")
    v.tool("disconnect", wait=2)


@part
def every_display_in_a_window():
    v = H["v"]
    v.p.stop()
    plug(H["d"], *LAYOUT)
    H["layout"], H["spots"] = LAYOUT, paint(LAYOUT)
    change_config("visitor", displays_in_windows=True)
    v = H["v"] = Win("visitor", v.d)
    check(v.connect(H["id"]), "connected")
    time.sleep(7)
    ids = [w for w in on(v.d, ["xdotool", "search", "--onlyvisible", "--class", "."])[1].split() if w.isdigit()]
    wins = {}
    for w in ids:
        g = v.geo(w)
        if g[2] > 300:
            wins[w] = (on(v.d, ["xdotool", "getwindowname", w])[1].strip(), g)
    note("windows", wins)
    v.shot("screens-windows")
    seen = {}
    for w, (name, g) in wins.items():
        on(v.d, ["xdotool", "windowactivate", "--sync", w])
        time.sleep(0.7)
        g = v.geo(w)
        f = v.shot(f"screens-window-{w}")
        i = None
        im = image(f).crop((max(g[0], 0), max(g[1], 0), g[0] + g[2], g[1] + g[3])).resize((60, 40))
        n = {}
        for px in im.getdata():
            for c in COLOURS:
                if near(px, COLOURS[c], 30):
                    n[c] = n.get(c, 0) + 1
        i = max(n, key=n.get) if n else None
        if i is not None and i not in seen:
            seen[i] = w
            lands(v, i, f"window of display {i + 1}", g)
    check(set(seen) == {0, 1, 2}, "each display has a window of its own", seen)


if __name__ == "__main__":
    main()

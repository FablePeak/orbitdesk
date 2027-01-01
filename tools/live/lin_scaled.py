"""P25: a Linux desktop drawn larger (Xft.dpi, as desktops write it): the whole picture, the pointer, privacy mode, a new resolution, following, each at 100, 125, 150 and 200 %, two displays side by side."""
import lin_seen as Z
import lin_screens as L
import live
from live import *
import x11
from x11 import *
from scaled import *

live.PARTS.clear()
H = {}
TWO = [(0, "1920x1080", "0x0"), (1, "1280x1024", "1920x0")]


@part
def begin():
    check(install_app(), "installed")
    server()
    d = H["d"] = L.H["d"] = xorg(50)
    plug(d, *TWO)
    L.H["layout"], L.H["spots"] = TWO, L.paint(TWO)
    # Something at every corner and edge, so that a part can't pass for the whole.
    for i, (x, y) in enumerate(((20, 20), (1500, 30), (30, 850), (1500, 850), (2000, 40), (2900, 750))):
        Proc(["xterm", "-geometry", f"40x10+{x}+{y}", "-T", f"corner{i}", "-e", f"echo corner {i}; echo {'#' * (i + 3)}; sleep 9999"], f"corner{i}", dict(os.environ, DISPLAY=d))
    time.sleep(2)
    quiet_config("v")


def at():
    m = re.search(r"x:(-?\d+) y:(-?\d+)", on(H["d"], "xdotool getmouselocation")[1])
    return tuple(map(int, m.groups())) if m else None


def level(f):
    """How bright a picture of the real screen is, for each display."""
    im = image(f).convert("L")
    out = []
    for x, y, w, h in L.rects(TWO).values():
        p = list(im.crop((x, y, x + w, y + h)).resize((64, 64)).getdata())
        # The black has one line of words in its middle; its edges have none.
        edge = [v for n, v in enumerate(p) if n // 64 in (0, 1, 62, 63) or n % 64 in (0, 1, 62, 63)]
        out.append((max(edge), sorted(p)[len(p) * 9 // 10]))
    return out


@part
def each_scale():
    for dpi in (96, 120, 144, 192):
        what = f"{dpi * 100 // 96} %"
        on(H["d"], f"printf 'Xft.dpi:\\t{dpi}\\n' | xrdb -load")
        p, i = host("host", DISPLAY=H["d"], ORBITDESK_TEST_NO_REBOOT="1")
        on(H["d"], ["xdotool", "mousemove", "960", "700"])
        seen_whole(what, i, lambda n: shot(n, H["d"]), (1920, 1080), (0, 0, 1920, 1080))
        pointer_lands(what, i, [(100, 100), (1900, 60), (60, 1060), (1900, 1060)], at)
        # Privacy mode: both displays black, and the visitor still sees all of it.
        f = OUT / f"scaled-privacy-{dpi}.png"
        v = visitor("v", i, "--privacy", "--wait", "6", "--snapshot", f, log=f"v-privacy-{dpi}")
        dark = until(lambda: max(map(max, level(shot(f"scaled-privacy-{dpi}-real", H["d"])))) < 12, 10, 0.5)
        check(dark, f"{what}, privacy mode: both displays are black from edge to edge", level(shot(f"scaled-privacy-{dpi}-real", H["d"])))
        v.done(30)
        until(lambda: min(map(min, level(shot("scaled-after", H["d"])))) > 60, 10, 0.5)
        d = near(f, shot("scaled-after", H["d"]), (0, 0, 1920, 1080)) if f.exists() else None
        check((d or 0) > 24, f"{what}, privacy mode: the visitor sees the whole display", dict(picture=image(f).size if f.exists() else None, dB=d))
        # Another resolution.
        v = visitor("v", i, "--resolution", "1280x720", "--wait", "5", "--snapshot", OUT / f"scaled-size-{dpi}.png", log=f"v-size-{dpi}")
        ok = until(lambda: re.search(r"DUMMY0 connected.* 1280x720\+", on(H["d"], "xrandr")[1]), 10, 0.3)
        v.done(30)
        back = until(lambda: re.search(r"DUMMY0 connected.* 1920x1080\+", on(H["d"], "xrandr")[1]), 10, 0.3)
        check(ok and back, f"{what}: another resolution, and back at the end", (bool(ok), bool(back)))
        plug(H["d"], *TWO)
        p.stop()


@part
def following():
    Z.H.update(d=H["d"])
    a, b = Z.window_on(0, "onone"), Z.window_on(1, "ontwo")
    for w, x in ((a, 300), (b, 2300)):
        on(H["d"], ["xdotool", "windowmove", w, str(x), "300"])
    L.H["layout"], L.H["spots"] = TWO, L.paint(TWO)
    d = xvfb(61)
    for dpi in (96, 120, 144, 192):
        what = f"{dpi * 100 // 96} %"
        on(H["d"], f"printf 'Xft.dpi:\\t{dpi}\\n' | xrdb -load")
        p, i = host("host", DISPLAY=H["d"])
        on(H["d"], ["xdotool", "mousemove", "500", "600"])
        Z.front(a)
        v = Z.H["v"] = Win(f"w{dpi}", d)
        v.connect(i)
        time.sleep(2)
        for entry, move in (("Follow remote cursor", lambda n: on(H["d"], ["xdotool", "mousemove", str((700, 2500)[n]), "600"])), ("Follow remote window focus", lambda n: Z.front((a, b)[n]))):
            try:
                Z.further_down(entry)
                v.key("Escape")
                time.sleep(1.5)
                got = []
                for n in (1, 0, 1, 0):
                    move(n)
                    until(lambda: L.shown(v) == n, 6)
                    got.append((n, L.shown(v)))
                check(all(x == y for x, y in got), f"{what}, {entry.lower()}: the display it is on is shown, 4 of 4", got)
                Z.further_down(entry)
                v.key("Escape")
            except RuntimeError as e:
                check(False, f"{what}, {entry.lower()}", str(e)[:200])
        v.shot(f"scaled-follow-{dpi}")
        v.p.kill()
        p.stop()


if __name__ == "__main__":
    main()

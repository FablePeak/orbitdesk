"""A Mac with a display of twice the density (Retina), a made-up one: the whole picture, the pointer, privacy mode, each on the dense display and on the one beside it."""
from mac import *
from scaled import *
import mac_cover as M
import live

live.PARTS.clear()
H = M.H


def displays():
    """[(number, x, y, w, h, pixels wide)] as macOS gives them, the main one first."""
    js = "ObjC.import('CoreGraphics'); ObjC.import('Cocoa'); var s=$.NSScreen.screens, o=[], H=s.objectAtIndex(0).frame.size.height; for (var i=0;i<s.count;i++){var q=s.objectAtIndex(i), f=q.frame; o.push([i, f.origin.x, H-f.origin.y-f.size.height, f.size.width, f.size.height, f.size.width*q.backingScaleFactor])} JSON.stringify(o)"
    return [tuple(int(v) for v in s) for s in json.loads(sh(["osascript", "-l", "JavaScript", "-e", js], quiet=True)[1].strip().splitlines()[-1])]


def truth(n):
    """A picture of each display by macOS' own program; gives the one asked for."""
    def take(name):
        fs = [OUT / f"{name}-{i}.png" for i in range(1, 3)]
        sh(["screencapture", "-x", *map(str, fs)], quiet=True)
        return fs[n]
    return take


@part
def begin():
    tools()
    check(install_app(), "installed")
    allow("ScreenCapture", "Accessibility", "PostEvent", "ListenEvent")
    c, out = sh(f"clang -fobjc-arc -framework Cocoa {ROOT}/tools/live/virtual_display.m -o {WORK}/vd")
    check(c == 0, "the helper for a second display is built", out[-300:])
    log = open(OUT / "virtual.log", "w+b")
    H["vd"] = subprocess.Popen([str(WORK / "vd"), "1280", "720", "dense"], stdin=subprocess.PIPE, stdout=log, stderr=log)
    time.sleep(6)
    say((OUT / "virtual.log").read_text())
    d = H["d"] = displays()
    check(len(d) == 2 and any(x[5] == 2 * x[3] for x in d), "a display of twice the density is there (the check itself works)", d)
    for i, x in enumerate(d):
        sh(["osascript", "-e", f'tell application "TextEdit" to activate', "-e", f'tell application "TextEdit" to make new document with properties {{text:"display {i} " & return & "near its corner"}}', "-e", f'tell application "TextEdit" to set bounds of front window to {{{x[1] + 60}, {x[2] + 60}, {x[1] + 560}, {x[2] + 360}}}'], 40, quiet=True)
    time.sleep(2)
    server()
    H["p"], H["id"] = host("host", ORBITDESK_TEST_NO_REBOOT="1")
    v = visitor("v", H["id"], "--wait", "2", log="v-first")
    v.done(40)
    say(v.text()[-1500:])


def compare(f, g):
    """How near, in dB, also when the picture is sent in the display's own, coarser units."""
    if not f.exists() or not g.exists():
        return None
    got = image(f).size
    image(g).convert("RGB").resize(got).save(OUT / "smaller.png")
    return near(f, OUT / "smaller.png")


def one(what):
    """A session sees the main display: whole, and the pointer, and privacy mode."""
    i, x, y, w, h, px = displays()[0]
    what = f"{what} ({w}x{h}, {px} pixels wide)"
    sh(["cliclick", f"m:{x + w // 2},{y + h // 2}"], quiet=True)
    n = re.sub("[^a-z]+", "-", what.split(" (")[0])
    f = OUT / f"mac-scaled-{n}.png"
    v = visitor("v", H["id"], "--wait", "5", "--snapshot", f, log=f"v-see-{n}")
    v.wait_for("frame 1:", 20)
    g = truth(0)(f"mac-scaled-{n}-real")
    v.done(30)
    got = image(f).size if f.exists() else None
    d = compare(f, g)
    check((d or 0) > 22, f"{what}: the visitor sees the whole of it", dict(picture=got, real=image(g).size if g.exists() else None, dB=d))
    if not got:
        return
    check(got[0] == px, f"{what}: the picture is as sharp as the display", (got[0], px))
    out, k = {}, got[0] / w
    for a, b in ((0.05, 0.1), (0.97, 0.06), (0.04, 0.95), (0.97, 0.95)):
        p = int(got[0] * a), int(got[1] * b)
        v = visitor("v", H["id"], "--move", f"{p[0]},{p[1]}", "--wait", "3", log="v-pointer")
        v.wait_for("connected;", 15)
        want = x + p[0] / k, y + p[1] / k
        hit = lambda q: q and abs(q[0] - want[0]) <= 3 and abs(q[1] - want[1]) <= 3
        r = until(lambda: (lambda q: q if hit(q) else None)(pointer()), 7, 0.2)
        out[p] = (r or pointer(), tuple(map(round, want)), bool(r))
        v.done(20)
    check(all(o[2] for o in out.values()), f"{what}: the pointer lands where the visitor points, also near the corners", out)
    f = OUT / f"mac-scaled-{n}-privacy.png"
    v = visitor("v", H["id"], "--privacy", "--wait", "9", "--snapshot", f, log=f"v-privacy-{n}")
    if check(until(M.covers, 20, 0.5), f"{what}: privacy mode on", v.text()[-300:]):
        M.black(f"{what}: both displays are black from edge to edge")
    v.done(40)
    until(lambda: not M.covers(), 20, 0.5)
    d = compare(f, truth(0)(f"mac-scaled-{n}-after"))
    check((d or 0) > 20, f"{what}, privacy mode: the visitor sees the whole of it", dict(picture=image(f).size if f.exists() else None, dB=d))


@part
def beside_a_dense_one():
    one("an ordinary display with a dense one beside it")


@part
def the_dense_one():
    H["vd"].stdin.write(b"0 0\n")
    H["vd"].stdin.flush()
    time.sleep(4)
    say((OUT / "virtual.log").read_text())
    d = displays()
    if check(d[0][5] == 2 * d[0][3], "the dense display is the main one now", d):
        one("the dense display")
    H["vd"].stdin.close()


if __name__ == "__main__":
    main()

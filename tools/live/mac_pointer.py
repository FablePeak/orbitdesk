"""Where a visitor's click lands on a Mac, where it sees the remote pointer, and which display it follows, before and after the displays changed: another resolution, another main display, the main display gone.
+command, +window, or +old: who shares this Mac. +buttons: what else a mouse does."""
from mac import *
import live

live.PARTS.clear()
WAY, sys.argv = (sys.argv[1:] or ["+command"])[0].lstrip("+"), sys.argv[:1]
OLD = WAY == "old"
PORT = 21801
H = {}
SIZE = re.compile(r"^picture (\d+) (\d+) (\d+)", re.M)


def displays():
    """[(x, y, w, h, pixels per point)] as macOS gives them, the main one first."""
    js = "ObjC.import('Cocoa'); var s=$.NSScreen.screens, o=[], H=s.objectAtIndex(0).frame.size.height; for (var i=0;i<s.count;i++){var q=s.objectAtIndex(i), f=q.frame; o.push([f.origin.x, H-f.origin.y-f.size.height, f.size.width, f.size.height, q.backingScaleFactor])} JSON.stringify(o)"
    return [tuple(int(v) for v in s) for s in json.loads(sh(["osascript", "-l", "JavaScript", "-e", js], quiet=True)[1].strip().splitlines()[-1])]


def helper(*args, log):
    f = open(OUT / f"{log}.log", "w+b")
    return subprocess.Popen([str(WORK / args[0]), *map(str, args[1:])], stdin=subprocess.PIPE, stdout=f, stderr=f)


class Hands:
    """A visitor by address, led line by line."""
    n = 0

    def __init__(self):
        Hands.n += 1
        self.f = OUT / f"hands-{Hands.n}.log"
        self.p = subprocess.Popen([str(ROOT / "tools/live/hands/target/release/hands"), f"127.0.0.1:{PORT}", PW], stdin=subprocess.PIPE, stdout=open(self.f, "wb"), stderr=subprocess.STDOUT)
        if not until(lambda: SIZE.search(self.text()), 30, 0.2):
            raise RuntimeError("no picture: " + self.text()[-500:])
        time.sleep(1)

    def text(self):
        return self.f.read_text(errors="replace")

    def do(self, *lines, wait=0.3):
        self.p.stdin.write("".join(l + "\n" for l in lines).encode())
        self.p.stdin.flush()
        time.sleep(wait)

    def shown(self):
        """The display in the picture: its number, its size in pixels, and its place as macOS has it."""
        i, w, h = map(int, SIZE.findall(self.text())[-1])
        d = next((d for d in displays() if (d[2] * d[4], d[3] * d[4]) == (w, h)), None)
        return i, w, h, d

    def bye(self, how="bye"):
        if self.p.poll() is None:
            self.do(how, wait=1)
        self.p.kill()


@part
def begin():
    tools()
    check(install_app(), "installed")
    allow("ScreenCapture", "Accessibility", "PostEvent", "ListenEvent", "Microphone", "AudioCapture")
    a = sh(f"clang -fobjc-arc -framework Cocoa {ROOT}/tools/live/virtual_display.m -o {WORK}/vd", 90)
    b = sh(f"clang -fobjc-arc -framework Cocoa {ROOT}/tools/live/mac_target.m -o {WORK}/target", 90)
    c = sh(f"cargo build --release --manifest-path {ROOT}/tools/live/hands/Cargo.toml 2>&1 | tail -3", 400)
    check(a[0] == b[0] == 0 and "Finished" in c[1], "the helpers are built", (a[1][-300:], b[1][-300:], c[1][-300:]))
    server()
    H["target"] = helper("target", "target", log="target")
    time.sleep(2)
    fresh()
    v = visitor("v", H["id"], "--wait", "1", log="v-first")
    v.done(60)
    m = re.search(r"can switch to ([^\n]+)", v.text())
    H["sizes"] = [tuple(map(int, s.split("x"))) for s in re.findall(r"\d+x\d+", m.group(1) if m else "")]
    note("the display, and the sizes it offers", (displays(), H["sizes"]))
    dismiss(3)


def fresh():
    """The host anew: what it knew of the displays is gone."""
    if H.get("p"):
        H["p"].kill()
        until(lambda: sh(f"nc -z 127.0.0.1 {PORT}", quiet=True)[0] != 0, 10, 0.5)
    name = f"host-{WAY}"
    if not (WORK / name / "config.json").exists():
        quiet_config(name, direct_access=True, direct_port=PORT)
    if WAY == "window":
        H["p"] = Win(name, ORBITDESK_TEST_NO_REBOOT="1").p
        H["id"] = until(lambda: config(name).get("last_id"), 30, 0.5)
    else:
        if OLD:
            o = pathlib.Path(old_program()).parents[2]
            sh(f"rm -rf {WORK}/new.app; ditto {APPDIR} {WORK}/new.app; rm -rf {APPDIR}; ditto {o} {APPDIR}", 60)
        H["p"], H["id"] = host(name, ORBITDESK_TEST_NO_REBOOT="1")
        if OLD:
            sh(f"rm -rf {APPDIR}; ditto {WORK}/new.app {APPDIR}", 60)
    if not until(lambda: sh(f"nc -z 127.0.0.1 {PORT}", quiet=True)[0] == 0, 15, 0.5):
        raise RuntimeError("no direct access: " + H["p"].text()[-500:])


def told():
    """What the window on the screen was given: [(what, button, x, y, count, keys)]."""
    return [(m[0], int(m[1]), int(m[2]), int(m[3]), int(m[4]), m[5].split()) for m in re.findall(r"^(down|up|drag) (\d+) (-?\d+) (-?\d+) count=(\d+)([ a-z]*)$", (OUT / "target.log").read_text(), re.M)]


def look(h, what):
    """Clicks at three places of the picture; the person's own move, as the visitor sees it; and with two displays, which one is followed."""
    i, w, hh, d = h.shown()
    if not check(d, f"{what}: the picture is one of the displays (the check itself works)", (h.shown(), displays())):
        return
    k, out = d[4], {}
    for a, b in ((0.3, 0.2), (0.7, 0.5), (0.2, 0.8)):
        p = int(w * a), int(hh * b)
        n = len(told())
        h.do(f"move {p[0]} {p[1]}", wait=0.25)
        h.do("down left", "up left", wait=0.5)
        want = d[0] + p[0] // k, d[1] + p[1] // k
        got = told()[n:]
        out[want] = ([(g[0], g[2], g[3]) for g in got], pointer())
    near = lambda a, b: abs(a[0] - b[0]) <= 2 and abs(a[1] - b[1]) <= 2
    check(all([g[0] for g in o[0]] == ["down", "up"] and all(near(g[1:], w_) for g in o[0]) and near(o[1], w_) for w_, o in out.items()), f"{what}: clicks land where the visitor points", f"wanted: (given to the window there, the pointer afterwards) {out}")
    out = {}
    for a, b in ((0.25, 0.3), (0.6, 0.75)):
        at = d[0] + int(d[2] * a), d[1] + int(d[3] * b)
        sh(["cliclick", f"m:{at[0]},{at[1]}"], quiet=True)
        time.sleep(0.8)
        c = re.findall(r"^cursor (-?\d+) (-?\d+) (\w+)", h.text(), re.M)
        out[((at[0] - d[0]) * k, (at[1] - d[1]) * k)] = (int(c[-1][0]), int(c[-1][1]), c[-1][2]) if c else None
    check(all(c and c[2] == "true" and near(c, q) for q, c in out.items()), f"{what}: the visitor sees the pointer where it is", f"wanted: seen {out}")
    ds = displays()
    if len(ds) < 2:
        return
    other = next(x for x in ds if x != d)
    h.do(f"show {1 - i}", wait=2.5)
    j, *_, e = h.shown()
    check(e == other, f"{what}: the other display can be picked", h.shown())
    num = {d: i, other: j}
    h.do("follow on", wait=1)
    out = []
    for to in (other, d, other):
        n = len(h.text())
        sh(["cliclick", f"m:{to[0] + to[2] // 2},{to[1] + int(to[3] * 0.8)}"], quiet=True)
        time.sleep(1.5)
        out.append((num[to], [int(x) for x in re.findall(r"^follow (\d+)", h.text()[n:], re.M)]))
    h.do("follow off")
    # The first may be no news: the pointer was there before.
    check(all(o[1] == [o[0]] for o in out[1:]), f"{what}: the pointer is followed to the display it is on", f"(wanted, told) {out}")
    h.do(f"show {i}", wait=2)


def case(what, change, back, before=None):
    """Before the change, in the same session after it, in a new session, and with the host started anew: what was wrong only for the old ones is right there."""
    if before:
        before()
    fresh()
    try:
        h = Hands()
        look(h, f"{what}: before")
        n = displays()
        change(h)
        until(lambda: displays() != n, 12, 0.5)
        time.sleep(3)
        say("displays:", n, "->", displays())
        check(displays() != n, f"{what}: the displays changed (the check itself works)", (n, displays()))
        look(h, f"{what}: afterwards, the same session")
        g = Hands()
        look(g, f"{what}: afterwards, a new session")
        g.bye()
        if what.startswith("another main"):
            fresh()
            g = Hands()
            look(g, f"{what}: afterwards, the host started anew")
            g.bye()
        h.bye()
    finally:
        back()
        time.sleep(3)


def other_size():
    """A size of another height than now."""
    now = displays()[0][2:4]
    return next((s for s in H["sizes"] if s[1] != now[1] and s[0] >= 1000), None) or next((s for s in H["sizes"] if s[1] != now[1]), None)


@part
def a_resolution():
    if WAY == "buttons":
        return
    s = other_size()
    if not s:
        return skip("another resolution", "this machine's display offers one size only")
    case("1. the visitor picks another resolution", lambda h: h.do(f"res {h.shown()[0]} {s[0]} {s[1]}"), lambda: None)
    x = {}

    def person(h):
        x["p"] = helper("target", "mode", *s, log="mode")

    def back():
        if x:
            x["p"].stdin.close()
            x["p"].wait(10)
    case("1. the person at the Mac picks another resolution", person, back)


def plug(dense=False):
    H["vd"] = helper("vd", 1280, 720, *(["dense"] if dense else []), log="virtual")
    until(lambda: len(displays()) > 1, 12, 0.5)
    time.sleep(3)


def main_one():
    H["vd"].stdin.write(b"0 0\n")
    H["vd"].stdin.flush()
    time.sleep(3)


def unplug():
    if H.get("vd"):
        H["vd"].stdin.close()
        H["vd"].wait(10)
        H["vd"] = None
        until(lambda: len(displays()) == 1, 12, 0.5)


@part
def another_main_display():
    if WAY != "buttons":
        case("2. another main display", lambda h: main_one(), unplug, plug)


@part
def the_main_display_gone():
    if WAY != "buttons":
        case("3. the main display is taken away", lambda h: unplug(), unplug, lambda: (plug(), main_one()))


@part
def a_dense_one():
    """Twice the pixels (Retina), there and the main one from the start."""
    if WAY == "buttons":
        return
    plug(True)
    main_one()
    try:
        fresh()
        d = displays()
        if check(d[0][4] == 2, "the main display is a dense one (the check itself works)", d):
            h = Hands()
            look(h, "4. a dense main display")
            h.bye()
    finally:
        unplug()


@part
def buttons():
    """What else a mouse does, as the program in front is told it."""
    if WAY != "buttons":
        return
    h = Hands()
    i, w, hh, d = h.shown()
    P, Q = (w * 3 // 10, hh * 3 // 10), (w * 6 // 10, hh * 6 // 10)
    near = lambda g, p: abs(g[2] - d[0] - p[0] // d[4]) <= 2 and abs(g[3] - d[1] - p[1] // d[4]) <= 2

    def given(*lines, wait=0.6, first=True):
        if first:
            time.sleep(0.9)
            h.do(f"move {P[0]} {P[1]}")
        n = len(told())
        h.do(*lines, wait=wait)
        return told()[n:]
    short = lambda g: [(x[0], x[1], x[4], *x[5]) for x in g]
    one = ["down left", "up left"]
    for what, lines, want in (
            ("a click", one, [("down", 0, 1), ("up", 0, 1)]),
            ("a double click", one * 2, [("down", 0, 1), ("up", 0, 1), ("down", 0, 2), ("up", 0, 2)]),
            ("three clicks", one * 3, [("down", 0, 1), ("up", 0, 1), ("down", 0, 2), ("up", 0, 2), ("down", 0, 3), ("up", 0, 3)]),
            ("the right button", ["down right", "up right"], [("down", 1, 1), ("up", 1, 1)]),
            ("the middle button", ["down middle", "up middle"], [("down", 2, 1), ("up", 2, 1)]),
            ("Command and a click", ["key cmd down", *one, "key cmd up"], [("down", 0, 1, "cmd"), ("up", 0, 1, "cmd")]),
            ("Shift and a click", ["key shift down", *one, "key shift up"], [("down", 0, 1, "shift"), ("up", 0, 1, "shift")]),
            ("a click after the keys were let go", one, [("down", 0, 1), ("up", 0, 1)])):
        g = given(*lines)
        check(short(g) == want and all(near(x, P) for x in g), what, g)
    g = given(*one, f"move {Q[0]} {Q[1]}", *one)
    check(short(g) == [("down", 0, 1), ("up", 0, 1)] * 2 and near(g[0], P) and near(g[2], Q), "two quick clicks at two places are not a double click", g)
    for b, n in (("left", 0), ("right", 1)):
        steps = [f"move {P[0] + (Q[0] - P[0]) * k // 5} {P[1] + (Q[1] - P[1]) * k // 5}" for k in range(1, 6)]
        g = given(f"down {b}", *steps, f"up {b}")
        check(g and g[0][:2] == ("down", n) and near(g[0], P) and g[-1][:2] == ("up", n) and near(g[-1], Q) and len([x for x in g if x[:2] == ("drag", n)]) >= 3, f"a drag with the {b} button: pressed, dragged, let go at its end", g)
    for how, what in (("bye", "ends"), ("gone", "is cut off")):
        g = given("down left", f"move {Q[0]} {Q[1]}", how, wait=1)
        up = until(lambda: [x for x in told()[-4:] if x[0] == "up" and near(x, Q)], 20, 0.5)
        check(g and g[0][0] == "down" and up, f"a button is held and the session {what}: it is let go, where it was", (g, told()[-3:]))
        h.bye()
        h = Hands()
    time.sleep(1)
    h.do("block on", wait=3)
    n = len(told())
    sh(["cliclick", f"c:{d[0] + 300},{d[1] + 300}"], quiet=True)
    time.sleep(1)
    check("error: None" in h.text()[-600:] and not told()[n:], "input blocked: the person's own click does nothing", (h.text()[-300:], told()[n:]))
    g = given(*one)
    check(short(g) == [("down", 0, 1), ("up", 0, 1)] and all(near(x, P) for x in g), "input blocked: the visitor's click arrives", g)
    g = given(*one * 2)
    check([x[4] for x in g] == [1, 1, 2, 2], "input blocked: and its double click", g)
    h.do("block off", wait=2)
    n = len(told())
    sh(["cliclick", f"c:{d[0] + 300},{d[1] + 300}"], quiet=True)
    time.sleep(1)
    check(len(told()[n:]) == 2, "no longer blocked: the person's click is there again", told()[n:])
    h.bye()


@part
def end():
    for p in ("target",):
        H[p].kill()


if __name__ == "__main__":
    main()

"""Where a visitor's click lands on a Mac, where it sees the remote pointer, and which display it follows, before and after the displays changed: another resolution, another main display, the main display gone.
+command, +window, or +old: who shares this Mac. +buttons: what else a mouse does."""
from mac import *
import live

live.PARTS.clear()
WAY, sys.argv = (sys.argv[1:] or ["+command"])[0].lstrip("+"), sys.argv[:1] + sys.argv[2:]
OLD = WAY == "old"
# What shares this Mac, and whether the mouse's other doings are looked at.
WINDOW, BUTTONS = WAY.endswith("window"), WAY.startswith("buttons")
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
    if WINDOW:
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
    return [(m[0], int(m[1]), int(m[2]), int(m[3]), int(m[4]), m[5].split()) for m in re.findall(r"^(down|up|drag|scroll) (\d+) (-?\d+) (-?\d+) count=(-?\d+)([ a-z]*)$", (OUT / "target.log").read_text(), re.M)]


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
    if BUTTONS:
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
    if not BUTTONS:
        case("2. another main display", lambda h: main_one(), unplug, plug)


@part
def one_above_the_other():
    """A wrong height picks the wrong display only where they stand one above the other."""
    if BUTTONS:
        return

    def below():
        plug()
        d = next(x for x in displays() if x[2:4] != (1280, 720))
        H["vd"].stdin.write(f"0 {d[3]}\n".encode())
        H["vd"].stdin.flush()
        time.sleep(3)
        check([x[:2] for x in displays()] == [(0, 0), (0, d[3])], "2b. they stand one above the other (the check itself works)", displays())
    s = other_size()
    if s:
        case("2b. displays one above the other, and the visitor picks another resolution for the main one", lambda h: h.do(f"res {h.shown()[0]} {s[0]} {s[1]}"), unplug, below)


@part
def the_main_display_gone():
    if not BUTTONS:
        case("3. the main display is taken away", lambda h: unplug(), unplug, lambda: (plug(), main_one()))


@part
def a_dense_one():
    """Twice the pixels (Retina), there and the main one from the start."""
    if BUTTONS:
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
    if not BUTTONS:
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
            ("the back button", ["down back", "up back"], [("down", 3, 1), ("up", 3, 1)]),
            ("the forward button", ["down forward", "up forward"], [("down", 4, 1), ("up", 4, 1)]),
            ("Command and a click", ["key cmd down", *one, "key cmd up"], [("down", 0, 1, "cmd"), ("up", 0, 1, "cmd")]),
            ("Shift and a click", ["key shift down", *one, "key shift up"], [("down", 0, 1, "shift"), ("up", 0, 1, "shift")]),
            ("a click after the keys were let go", one, [("down", 0, 1), ("up", 0, 1)])):
        g = given(*lines)
        check(short(g) == want and all(near(x, P) for x in g), what, g)
    # A move and a press sent together, many times, far apart: each has to be at the new place.
    spots = [(w * a // 100, hh * b // 100) for a, b in ((15, 15), (85, 70), (20, 75), (80, 20), (50, 45))]
    wrong, all_ = [], 0
    for r in range(12):
        p = spots[r % 5]
        n = len(told())
        h.do(f"move {p[0]} {p[1]}", *one, wait=0.7)
        g = [x for x in told()[n:] if x[0] in ("down", "up")]
        all_ += 1
        if [x[0] for x in g] != ["down", "up"] or not all(near(x, p) for x in g):
            wrong.append((p, g))
    check(not wrong, f"a move and a click sent together, {all_} times: each lands at the new place", wrong[:4])
    n = len(told())
    h.do(*[l for r in range(20) for l in (f"move {spots[r % 5][0]} {spots[r % 5][1]}", *one)], wait=2)
    g = [x for x in told()[n:] if x[0] == "down"]
    bad = [(k, x) for k, x in enumerate(g) if not near(x, spots[k % 5])]
    check(len(g) == 20 and not bad, "twenty of them without a pause: each at its own place", (len(g), bad[:4]))
    time.sleep(1)
    g = given(*one, f"move {Q[0]} {Q[1]}", *one)
    d2 = [x for x in g if x[0] == "down"]
    check([x[4] for x in d2] == [1, 1] and near(d2[1], Q), "two quick clicks on two things far apart are two single clicks", g)
    off = lambda x, y: (P[0] + x * d[4], P[1] + y * d[4])
    for x, y, want in ((20, 0, 1), (0, 20, 1), (-20, -20, 1), (3, 0, 2), (4, 4, 2), (-6, 5, 2)):
        q = off(x, y)
        g = [e for e in given(*one, f"move {q[0]} {q[1]}", *one) if e[0] == "down"]
        check([e[4] for e in g] == [1, want] and near(g[0], P) and near(g[1], q), f"a quick second click {x}, {y} points from the first is " + ("another single click" if want == 1 else "a double click"), g)
    g = given("down left", "up left", "down right", "up right", *one)
    check([(e[1], e[4]) for e in g if e[0] == "down"] == [(0, 1), (1, 1), (0, 1)], "left, right, left, quickly: none of them is a double click", g)
    # The person moves the mouse; the visitor presses without moving.
    for pause in (0.5, 2):
        h.do(f"move {P[0]} {P[1]}", wait=0.4)
        their = (d[0] + 400, d[1] + 350)
        sh(["cliclick", f"m:{their[0]},{their[1]}"], quiet=True)
        time.sleep(pause)
        n0 = len(told())
        h.do(*one, wait=0.6)
        g = [e for e in told()[n0:] if e[0] in ("down", "up")]
        check([e[0] for e in g] == ["down", "up"] and all(abs(e[2] - their[0]) <= 1 and abs(e[3] - their[1]) <= 1 for e in g), f"the person moved the mouse {pause} s ago and the visitor presses without moving: the click is where the person left it", (their, g))
    # A scroll right behind its move.
    late = []
    for r in range(10):
        p = spots[r % 5]
        n0 = len(told())
        h.do(f"move {p[0]} {p[1]}", "scroll -3", wait=0.5)
        g = [e for e in told()[n0:] if e[0] == "scroll"]
        if not g or not all(near(e, p) for e in g):
            late.append((p, g))
    check(not late, "a move and a scroll sent together, 10 times: turned at the new place", late[:4])
    for b, n in (("left", 0), ("right", 1)):
        steps = [f"move {P[0] + (Q[0] - P[0]) * k // 5} {P[1] + (Q[1] - P[1]) * k // 5}" for k in range(1, 6)]
        for how in ("with pauses", "all at once"):
            if how == "all at once":
                g = given(f"down {b}", *steps, f"up {b}")
            else:
                g = given(f"down {b}")
                n0 = len(told())
                for l in steps:
                    h.do(l, wait=0.1)
                h.do(f"up {b}", wait=0.5)
                g += told()[n0:]
            check(g and g[0][:2] == ("down", n) and near(g[0], P) and g[-1][:2] == ("up", n) and near(g[-1], Q) and len([x for x in g if x[:2] == ("drag", n)]) >= (1 if how == "all at once" else 4), f"a drag with the {b} button, {how}: pressed, dragged, let go at its end", g)
    for b, n in (("left", 0), ("right", 1), ("middle", 2)):
        for how, what in (("bye", "the visitor disconnects"), ("gone", "the visitor is cut off"), ("quit", "the host is told to quit")):
            time.sleep(0.9)
            h.do(f"move {P[0]} {P[1]}", wait=0.4)
            k = len(told())
            h.do(f"down {b}", f"move {Q[0]} {Q[1]}", wait=0.8)
            if how == "quit":
                os.kill(H["p"].pid, 15)
            else:
                h.do(how, wait=0.5)
            up = until(lambda: [x for x in told()[k:] if x[:2] == ("up", n)], 20, 0.3)
            g = told()[k:]
            check(g and g[0][:2] == ("down", n) and up and near(up[0], Q), f"the {b} button is held and {what}: it is let go, where it was", g)
            note("  buttons macOS holds for pressed afterwards", sh(["osascript", "-l", "JavaScript", "-e", "ObjC.import('Cocoa'); $.NSEvent.pressedMouseButtons"], quiet=True)[1].strip())
            h.bye()
            if how == "quit":
                until(lambda: not H["p"].alive(), 15, 0.5)
                fresh()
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
def in_a_real_program():
    """TextEdit: a word and a line marked by two and three clicks, text marked by dragging, more of it with Shift, and its window moved."""
    if not BUTTONS:
        return
    H["target"].kill()
    time.sleep(1)
    line = "alpha bravo charlie delta echo foxtrot golf hotel india"
    (WORK / "words.txt").write_text("\n".join([line] * 6))
    sh(["open", "-a", "TextEdit", str(WORK / "words.txt")])

    def put():
        # By System Events: TextEdit itself may only be told after another of macOS' questions.
        sh(["osascript", "-e", 'tell application "System Events" to tell process "TextEdit"', "-e", "set frontmost to true", "-e", "set position of window 1 to {120, 120}", "-e", "set size of window 1 to {700, 400}", "-e", "end tell"], quiet=True)
    time.sleep(3)
    put()
    time.sleep(1.5)
    marked = lambda: sh(["osascript", "-e", 'tell application "System Events" to tell process "TextEdit" to get value of attribute "AXSelectedText" of text area 1 of scroll area 1 of window 1'], quiet=True)[1].rstrip("\n")
    place = lambda: sh(["osascript", "-e", 'tell application "System Events" to tell process "TextEdit" to get position of window 1'], quiet=True)[1].strip()
    f = shot("textedit")
    a, b = where(f, "bravo"), where(f, "foxtrot")
    if not check(a and b, "TextEdit shows the words", text_of(f)[:300]):
        return
    h = Hands()
    one = ["down left", "up left"]
    # The same burst without Orbitdesk, while other text is marked: whether TextEdit itself takes it.
    sh(f"clang -framework ApplicationServices {ROOT}/tools/live/burst.c -o {WORK}/burst", 60)
    for clicks, want in ((2, "bravo"), (3, line)):
        for gap in (0, 20, 60):
            h.do(f"move {a[0]} {a[1]}", "down left", wait=0.1)
            h.do(f"move {(a[0] + b[0]) // 2} {a[1]}", f"move {b[0]} {b[1]}", wait=0.1)
            h.do("up left", wait=1.2)
            before = marked()
            say(sh([str(WORK / "burst"), str(a[0]), str(a[1]), str(clicks), str(gap)], quiet=True)[1])
            time.sleep(1)
            note(f"without Orbitdesk, {clicks} clicks {gap} ms apart while text is marked: marked before, marked then", (before[:40], marked()[:60], marked().strip() == want))
    for how in ("one after the other", "sent together"):
        def go(*lines):
            if how == "sent together":
                h.do(*lines, wait=0.8)
            else:
                for l in lines:
                    h.do(l, wait=0.08)
                time.sleep(0.8)
        go(f"move {a[0]} {a[1]}", *one * 2)
        check(marked().strip() == "bravo", f"{how}: a double click marks a word", marked()[:80])
        time.sleep(1)
        go(f"move {a[0]} {a[1]}", *one * 3)
        check(marked().strip() == line, f"{how}: three clicks mark the line", marked()[:80])
        time.sleep(1)
        go(f"move {a[0]} {a[1]}", *one)
        time.sleep(1)
        go(f"move {b[0]} {b[1]}", "key shift down", *one, "key shift up")
        check("charlie delta echo" in marked(), f"{how}: a click and a click with Shift mark what is between", marked()[:80])
        time.sleep(1)
        mid = (a[0] + b[0]) // 2
        go(f"move {a[0]} {a[1]}", "down left", f"move {mid} {a[1]}", f"move {b[0]} {b[1]}", "up left")
        check("charlie delta echo" in marked(), f"{how}: dragging marks the text", marked()[:80])
        time.sleep(1)
        was = place()
        go("move 520 128", "down left", "move 540 150", "move 580 190", "move 620 228", "up left")
        now = place()
        d = [int(y) - int(x) for x, y in zip(was.split(", "), now.split(", "))] if was and now else None
        check(d and abs(d[0] - 100) <= 12 and abs(d[1] - 100) <= 12, f"{how}: the window is dragged by its title", (was, now, d))
        put()
        time.sleep(1)
    h.bye()


@part
def end():
    for p in ("target",):
        H[p].kill()


if __name__ == "__main__":
    main()

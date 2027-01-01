"""An ordinary round of a visitor's input on each system: keys, a long text with Vietnamese in it, one whose visitor goes in the middle and one whose host quits in the middle, clicks, the wheel, and control taken away by the person at the host and given back. On a Mac the clicks and the wheel are mac_pointer.py's."""
import live
import held as HE
from held import *
live.PARTS.clear()
VN = "Tiếng Việt đủ dấu: ắ ằ ẳ ẵ ặ ấ ầ ẩ ẫ ậ ế ề ể ễ ệ ố ồ ổ ỗ ộ ớ ờ ở ỡ ợ ứ ừ ử ữ ự ý ỳ ỷ ỹ ỵ, Đường Nguyễn Huệ 12/3 @home #1 $5 {x} [y]. "
T = WORK / "typed.txt"
LOG = WORK / "typed.log"
# Over the lower middle of Orbitdesk's window: the connection's own window is at the right.
AT = (430, 440, 560, 270)


def box():
    time.sleep(0.4)
    return T.read_text(encoding="utf-8") if T.exists() else ""


def target():
    if H.get("t"):
        H["t"].kill()
        time.sleep(1)
    T.unlink(missing_ok=True)
    if MAC:
        sh(f"clang -fobjc-arc -framework Cocoa {ROOT}/tools/live/typed.m -o {WORK}/typed")
        H["t"] = Proc([WORK / "typed", T], "typed")
    else:
        x, y, w, h = AT
        H["t"] = Proc([sys.executable, ROOT / "tools/live/target_tk.py", f"{w}x{h}+{x}+{y}", T, LOG], "typed", dict(os.environ) if WIN else dict(os.environ, DISPLAY=HE.H["d"], LC_ALL="C.UTF-8"))
    time.sleep(4)


def front():
    """The text box in front, by the person's click."""
    if MAC:
        sh(["osascript", "-e", 'tell application "System Events" to set frontmost of process "typed" to true'], 20, quiet=True)
        time.sleep(1)
    elif WIN:
        click_at(AT[0] + 300, AT[1] + 150)
    else:
        on(HE.H["d"], f"xdotool mousemove {AT[0] + 300} {AT[1] + 150} click 1")
        time.sleep(0.5)


def empty():
    if MAC:
        target()
    else:
        pathlib.Path(str(T) + ".empty").write_text("")
        time.sleep(0.5)
    front()


def key_(h, *names):
    for n in names:
        h.do(f"key {n} down", f"key {n} up", wait=0.05)


def still(t=60):
    """Until nothing more comes into the box: what is in it then."""
    last, since = box(), time.time()
    end = time.time() + t
    while time.time() < end:
        now = box()
        if now != last:
            last, since = now, time.time()
        elif time.time() - since > 2:
            break
    return last


def start():
    window()
    if MAC:
        # macOS asks once somebody looks at the screen, and its question takes the keys.
        h = Hands()
        dismiss(6)
        h.do("bye", wait=2)
        h.p.kill()


@part
def begin_round():
    if not WIN and not MAC:
        packages("python3-tk")
    HE.begin()
    start()
    target()


def xkb():
    """The modifiers as the X server counts them for what is typed next: effective, base, latched, locked; and the keycodes its map gives Shift."""
    code = "import ctypes as C\nx=C.CDLL('libX11.so.6');x.XOpenDisplay.restype=C.c_void_p;d=C.c_void_p(x.XOpenDisplay(None));b=(C.c_ubyte*32)();x.XkbGetState(d,0x100,b);print([b[i] for i in (9,10,11,12)])"
    d = HE.H["d"]
    return on(d, f'python3 -c "{code}"', quiet=True)[1].strip(), [l.strip() for l in on(d, "xmodmap -pm", quiet=True)[1].splitlines() if l.startswith("shift")]


def pointer_goes(h, when):
    """Where the pointer is after the visitor's moves, for as long as it takes."""
    at = lambda: tuple(int(v) for v in re.findall(r"[xy]:(\d+)", on(HE.H["d"], "xdotool getmouselocation", quiet=True)[1])[:2])
    got = []
    for to in ((680, 580), (500, 520)):
        t0 = time.time()
        h.do(f"move {to[0]} {to[1]}", wait=0)
        ok = until(lambda: at() == to, 6, 0.05)
        got.append((to, at(), round(time.time() - t0, 2)))
    say("modifiers:", xkb())
    check(all(a == b for a, b, t in got), f"{when}: the pointer goes where the visitor moves it", got)


@part
def the_pointer_first():
    if WIN or MAC:
        return
    H["xi"] = Proc(["sh", "-c", f"DISPLAY={HE.H['d']} stdbuf -oL xinput test-xi2 --root | stdbuf -oL grep -E 'EVENT|detail|modifiers|root:' | while read -r l; do echo \"$(date +%H:%M:%S.%3N) $l\"; done"], "xi2")
    h = H["h"] = Hands()
    pointer_goes(h, "before anything is typed")
    h.do("bye", wait=1)
    h.p.kill()


@part
def keys_and_text():
    h = H["h"] = Hands()
    front()
    shot("input-round") if WIN or MAC else shot("input-round", HE.H["d"])
    key_(h, *"hello")
    h.do("key shift down", wait=0.05)
    key_(h, "a")
    h.do("key shift up", wait=0.05)
    key_(h, "enter", *"xyz", "backspace", "left", "b")
    got = still(8)
    check(got in ("helloA\nxby", "helloa\nxby"), "keys: letters, Shift, Enter, Backspace and an arrow arrive in their order", repr(got))
    note("a letter with Shift held", got[5:6])


@part
def clicks_and_wheel():
    if MAC:
        return skip("clicks and wheel", "mac-pointer-buttons does them")
    h = H["h"]
    empty()
    LOG_AT = lambda: LOG.read_text(encoding="utf-8").splitlines()
    n = len(LOG_AT())
    if not WIN:
        pointer_goes(h, "before the clicks")
    note("the person's own click was written down (the check itself works)", LOG_AT()[-4:])
    x, y = AT[0] + 250, AT[1] + 140
    h.do(f"move {x} {y}", wait=0.3)
    if not WIN:
        note("the pointer, and where it was sent", (on(HE.H["d"], "xdotool getmouselocation")[1].strip(), x, y))
    for b in ("left", "right", "middle"):
        h.do(f"down {b}", f"up {b}", wait=0.5)
    h.do("down left", "up left", "down left", "up left", wait=0.5)
    h.do("down left", f"move {x + 60} {y + 30}", "up left", wait=0.6)
    h.do(f"move {x} {y}", "scroll 3", wait=0.6)
    h.do("scroll -2", wait=0.6)
    got = LOG_AT()[n:]
    say(got)
    near = lambda l, a, b: abs(int(l.split()[2]) - a) <= 2 and abs(int(l.split()[3]) - b) <= 2
    press = [l for l in got if l[:2] in ("do", "up")]
    want = [f"{d} {b}" for b in (1, 3, 2) for d in ("down", "up")] + ["down 1", "up 1"] * 3
    # Tk's own text box keeps the middle button's up for itself.
    want.remove("up 2")
    check([" ".join(l.split()[:2]) for l in press if not l.startswith("up 2")] == want, "clicks: left, right, middle, a double one and a drag, each down and up", press)
    check(press and all(near(l, x, y) for l in press[:-1]) and near(press[-1], x + 60, y + 30), "each where the pointer was, the drag let go at its end", press[-2:])
    w = [int(l.split()[1]) for l in got if l.startswith("wheel")]
    check(sum(1 for v in w if v) and abs(sum(v for v in w if v < 0)) == 360 and sum(v for v in w if v > 0) == 240 or abs(sum(w)) == 120 and len(w) >= 2, "the wheel: three one way, two the other", w)
    check(not held(), "nothing is held then", sorted(held()))


def switch():
    """The person's click on the permission in the window of Orbitdesk."""
    w = HE.H["w"]
    look = lambda: shot("input-incoming") if WIN or MAC else shot("input-incoming", HE.H["d"])
    there = lambda f: where(f, "Keyboard & mouse") or where(f, "mouse") or where(f, "Keyboard")
    f = look()
    p = there(f)
    if not p:
        # The same as in the connection's window is on the page Incoming.
        w.front()
        if MAC:
            w.click_text("Incoming")
        else:
            w.click(36, 274, wait=1)
        f = look()
        p = there(f)
    say("the switch is at", p, text_of(f)[:500] if not p else "")
    if not p:
        raise RuntimeError("no switch for keyboard and mouse: " + text_of(f)[:500])
    click_at(*p) if WIN or MAC else w.at(*p)
    shot("input-incoming-after") if WIN or MAC else shot("input-incoming-after", HE.H["d"])


@part
def control_taken_and_given_back():
    h = H["h"]
    empty()
    key_(h, *"one")
    check(still(6) == "one", "before: what the visitor types arrives", repr(box()))
    # Not a button as well: on Linux it would hold the pointer, and the person's click with it.
    h.do("key shift down", wait=0.6)
    a = held()
    check({"shift"} <= a, "the visitor holds Shift (the check itself works)", sorted(a))
    switch()
    check(until(lambda: "shift" not in held(), 4, 0.3), "control taken away: what the visitor held is let go", sorted(held()))
    front()
    h.do("key shift up", wait=0.2)
    key_(h, *"two")
    h.do("text three")
    check(still(6) == "one", "and nothing of theirs arrives any more", repr(box()))
    switch()
    front()
    key_(h, *"four")
    h.do("text năm")
    check(still(8) == "onefournăm", "given back: keys and text arrive again", repr(box()))
    check(not held(), "nothing is held then", sorted(held()))


@part
def a_long_text():
    h = H["h"]
    empty()
    text = VN * 8
    t0 = time.time()
    h.do("text " + text)
    got = still(90)
    check(got == text, f"a text of {len(text)} letters with Vietnamese in it arrives letter by letter the same", (len(got), round(time.time() - t0), next(((i, got[max(0, i - 8):i + 12], text[max(0, i - 8):i + 12]) for i in range(len(text)) if got[i:i + 1] != text[i]), None)))
    if not (WIN or MAC):
        pointer_goes(h, "after the text")
    empty()
    key_(h, *"after")
    check(still(6) == "after", "and keys after it", repr(box()))
    check(not held(), "nothing is held then", sorted(held()))


@part
def after_a_long_text():
    """Linux: how long the mouse stands still for everybody after one, if it does."""
    if WIN or MAC:
        return
    h = H["h"]
    empty()
    h.do("text " + VN * 8, wait=0)
    time.sleep(1)
    still(30)
    front()
    t0 = time.time()
    h.do("move 640 560", wait=0)
    ok = until(lambda: "x:640 y:560" in on(HE.H["d"], "xdotool getmouselocation", quiet=True)[1], 60, 0.1)
    note("a click of the person's right after a long text: the pointer follows the visitor again after", (bool(ok), round(time.time() - t0, 1)))
    time.sleep(1)


def wrong(got, text):
    """Where a text differs from what was sent: how many letters are missing, and the first place."""
    import difflib
    m = difflib.SequenceMatcher(None, text, got, autojunk=False)
    bad = [(a, text[a:b], got[c:d]) for tag, a, b, c, d in m.get_opcodes() if tag != "equal"]
    return bad


def busy():
    """The processors' time so far, all and idle, and each program's own."""
    a = [int(v) for v in open("/proc/stat").readline().split()[1:]]
    each = {}
    for d in pathlib.Path("/proc").glob("[0-9]*"):
        try:
            f = (d / "stat").read_text()
            r = f.rsplit(")", 1)[1].split()
            each[(d.name, f[f.find("(") + 1:f.rfind(")")])] = int(r[11]) + int(r[12])
        except (OSError, IndexError):
            pass
    return sum(a), a[3] + a[4], each


def many_long_texts():
    """Linux: the same long text again and again, for comparing two versions: with the host's window and without one, the visitor staying and the visitor leaving while it is typed. The text box is Tk's."""
    h = H["h"]
    h.do("bye", wait=1)
    h.p.kill()
    text = VN * 25
    note("the processors, and the program that gets the text", (os.cpu_count(), "a text box of Tk " + str(__import__("tkinter").TkVersion) + " under openbox on Xvfb"))
    for kind in ("window", "command"):
        if kind == "command":
            HE.kill()
            HE.command()
            until(listening, 40, 0.5)
            time.sleep(2)
        for leaves in (False, True):
            what = f"{kind}, the visitor {'leaves' if leaves else 'stays'}"
            rows, n0 = [], os.cpu_count()
            h = None if leaves else Hands()
            target()
            front()
            for k in range(6):
                if leaves:
                    h = Hands()
                empty()
                b0 = busy()
                h.do("text " + text, wait=0)
                until(lambda: len(box()) > 60, 20, 0.1)
                if leaves:
                    h.do("bye", wait=0)
                got = still(90)
                b1 = busy()
                w = wrong(got, text)
                top = sorted(((b1[2][x] - b0[2].get(x, 0), x[1]) for x in b1[2]), reverse=True)[:4]
                rows.append((len(got), sum(len(x[1]) for x in w), round(100 * (1 - (b1[1] - b0[1]) / max(1, b1[0] - b0[0]))), w[:2], top))
                if leaves:
                    h.p.kill()
            check(all(r[0] > 1000 for r in rows), f"{what}: the texts arrive (the check itself works)", [r[0] for r in rows])
            note(f"{what}: whole, of six", sum(1 for r in rows if not r[1] and r[0] == len(text)))
            note(f"{what}: letters that came, letters lost or wrong, processors busy in %, where, the busiest programs", rows)
            if not leaves:
                h.do("bye", wait=1)
                h.p.kill()


@part
def a_text_cut_off():
    """A text takes a while: the visitor goes, and then the host quits, in the middle of one."""
    h = H["h"]
    long = VN * 25
    empty()
    say("in the box before:", repr(box()))
    h.do("text " + long, wait=0)
    if not check(until(lambda: len(box()) > 60, 20, 0.1), "a text is being typed (the check itself works)", len(box())):
        return
    h.do("gone", wait=0)
    time.sleep(1.5)
    a = len(still(90))
    note("the visitor goes in the middle of a text: letters typed of those sent", (a, len(long)))
    b = box()
    i = next((i for i in range(len(b)) if b[i] != long[i:i + 1]), None)
    check(i is None, "what was typed is the beginning of the text, nothing mixed up", (i, b[max(0, (i or 0) - 12):(i or 0) + 12], long[max(0, (i or 0) - 12):(i or 0) + 12]) if i is not None else repr(b[-30:]))
    if WIN:
        check(a < len(long), "and the rest isn't typed once the visitor has gone", a)
    check(not held(), "nothing is held then", sorted(held()))
    h.p.kill()
    time.sleep(2)
    if WIN:
        # The icon's menu would get the letters. The service's host, then, stopped with it.
        HE.kill()
        stop = HE.service_begin()
        if not stop:
            return
        HE.by_service()
        HE.H["alive"] = service_runs
        until(listening, 40, 0.5)
    h = H["h"] = Hands()
    empty()
    h.do("key shift down", wait=0.4)
    h.do("text " + long, wait=0)
    until(lambda: len(box()) > 60, 20, 0.1)
    n = len(box())
    t0 = time.time()
    if WIN:
        sh(stop, 60)
    else:
        os.kill(HE.H["pid"], signal.SIGTERM)
    gone = until(lambda: not HE.H["alive"](), 15, 0.1)
    check(gone, "told to quit in the middle of a text: the host quits", round(time.time() - t0, 1))
    b = len(still(20))
    note("letters typed when it was told, at the end, and sent", (n, b, len(long)))
    check(until(lambda: not held(), 4, 0.3), "and nothing stays pressed", sorted(held()))
    shot("input-quit") if WIN or MAC else shot("input-quit", HE.H["d"])
    # A letter left down would repeat itself.
    time.sleep(3)
    check(len(box()) == b, "no letter goes on by itself", (b, len(box()), repr(box()[-20:])))
    h.p.kill()


if os.environ.get("LIVE_TEXTS"):
    live.PARTS[:] = [x for x in live.PARTS if x.__name__ in ("begin_round", "keys_and_text")]
    part(many_long_texts)


if __name__ == "__main__":
    main()

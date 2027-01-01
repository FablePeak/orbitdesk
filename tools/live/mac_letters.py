"""Keys into a Mac whose Orbitdesk has its window open: small and large letters, signs, Command's and Control's shortcuts, Vietnamese letters by key and as text, with other keyboard layouts chosen on that Mac during the session, and the same from the web client. The program has to live through all of it."""
import live
import input_round as R
import held as HE
from held import *
from mac_letter import reports, told_by
live.PARTS.clear()
SMALL, DIGITS = "abcdefghijklmnopqrstuvwxyz", "0123456789"
PLAIN, SHIFTED = "`-=[]\\;',./", "~!@#$%^&*()_+{}|:\"<>?"
VIET = "ăâđêôơưếệắộựỳ"
L = WORK / "layout"


@part
def begin_letters():
    note("macOS", sh(["sw_vers"], quiet=True)[1].split())
    os.environ["ORBITDESK_WEB_DIR"] = str(ROOT / "web")
    HE.begin()
    c, out = sh(f"clang -fobjc-arc -framework Carbon -framework Foundation {ROOT}/tools/live/layout.m -o {L}")
    check(c == 0, "the layout's own program is built", out[-300:])
    H["layout"] = sh([str(L)], quiet=True)[1].strip()
    note("the layout at the start", H["layout"])
    R.start()
    until(listening, 40, 0.5)
    H["before"] = reports()
    H["h"] = Hands()


def lives(what):
    """Whether the program still runs; a dead one is started again, so that the rest is seen too."""
    new = reports() - H["before"]
    ok = HE.H["alive"]() and not new
    check(ok, f"{what}: the program lives, and macOS has no crash report", [f.name for f in new])
    for f in new:
        note(f"{what}: the crash report", json.dumps(told_by(f), ensure_ascii=False)[:2500])
    H["before"] |= new
    if not HE.H["alive"]():
        R.start()
        until(listening, 40, 0.5)
        H["h"] = Hands()
    return ok


def chars(h, s):
    """As the web client and the app's Map mode send them: a small letter or a sign, with Shift held where a person holds it."""
    for c in s:
        up = c.isupper() or c in SHIFTED
        if up:
            h.do("key shift down", wait=0.03)
        h.do(f"key {c.lower()} down", f"key {c.lower()} up", wait=0.04)
        if up:
            h.do("key shift up", wait=0.03)


def slowly(h, s):
    """At a person's pace."""
    for c in s:
        h.do(f"key {c} down", wait=0.07)
        h.do(f"key {c} up", wait=0.2)


def plain(h, s):
    """Each without Shift, as from a keyboard that has the sign without it, or a keypad."""
    for c in s:
        h.do(f"key {c} down", f"key {c} up", wait=0.04)


SENTENCE = "Tôi gõ tiếng Việt: Ế Ộ Đ, rất tốt."


def sentence(h, s=SENTENCE, pace=0.15):
    """As the web client and the app's Map mode send it: every letter by key, Shift held for a capital."""
    for c in s:
        if c == " ":
            h.do("key space down", "key space up", wait=pace)
            continue
        if c.isupper():
            h.do("key shift down", wait=0.05)
        h.do(f"key {c.lower()} down", wait=0.05)
        h.do(f"key {c.lower()} up", wait=pace)
        if c.isupper():
            h.do("key shift up", wait=0.05)


def by_text(h, s=SENTENCE, pace=0.1):
    """As the app sends it in its default mode: letters as text, one at a time; Return, Backspace and Space by key."""
    for c in s:
        if c == " ":
            h.do("key space down", "key space up", wait=pace)
        else:
            h.do(f"text {c}", wait=pace)


def default_mode(h):
    by_text(h)
    h.do("key enter down", "key enter up", wait=0.1)
    by_text(h, "hai bax")
    h.do("key backspace down", "key backspace up", wait=0.1)
    by_text(h, " ở")


def with_all(h, mods, c, wait=0.6):
    for m in mods:
        h.do(f"key {m} down", wait=0.05)
    h.do(f"key {c} down", f"key {c} up", wait=0.05)
    for m in reversed(mods):
        h.do(f"key {m} up", wait=0.05)
    time.sleep(wait)


def chord(h, mod, c):
    h.do(f"key {mod} down", f"key {c} down", f"key {c} up", f"key {mod} up", wait=0.5)


def typed(what, want, do, must=True):
    R.empty()
    R.front()
    do(H["h"])
    time.sleep(0.6)
    got = R.box()
    (check if must else lambda ok, w, d: note(w, (ok, d)))(got == want, what, (got, want) if got != want else repr(got))
    lives(what)


def shortcuts(h):
    R.copied = None
    sh("printf nothing | pbcopy", quiet=True)
    h.do("text one", wait=0.5)
    chord(h, "cmd", "a")
    chord(h, "cmd", "c")
    R.copied = sh("pbpaste", quiet=True)[1]
    h.do("key right down", "key right up", wait=0.3)
    chord(h, "cmd", "v")


def by_sign(h):
    chord(h, "cmd", "/")
    with_all(h, ["cmd", "shift"], "+")
    chord(h, "cmd", "1")


DESK = pathlib.Path.home() / "Desktop"
shots = lambda: {f.name for f in DESK.glob("*.png")} | {f.name for f in DESK.glob(".*.png")}


def pictures(where):
    """Command+Shift+3: macOS' own shortcut, which it knows by the key's code. First by a key of this Mac itself."""
    for what, do in (("by this Mac's own key (the check itself works)", lambda: sh([str(WORK / "press"), "20+shift+cmd"], quiet=True)), ("sent as 3", lambda: with_all(H["h"], ["cmd", "shift"], "3")), ("sent as #", lambda: with_all(H["h"], ["cmd", "shift"], "#"))):
        was = shots()
        do()
        new = until(lambda: shots() - was, 12, 0.5)
        note(f"{where}: Command+Shift+3 {what}: a screenshot on the desktop", sorted(new or []))
        time.sleep(1)
    lives(f"{where}: Command+Shift+3")


def round_(where, us=True, control=True):
    typed(f"{where}: small letters and digits by key", SMALL + DIGITS, lambda h: chars(h, SMALL + DIGITS))
    typed(f"{where}: large letters, with Shift", SMALL.upper(), lambda h: chars(h, SMALL.upper()))
    # Under another layout a sign may need Shift where the visitor's keyboard doesn't, and the other way round.
    typed(f"{where}: signs without Shift", PLAIN, lambda h: chars(h, PLAIN))
    typed(f"{where}: signs with Shift", SHIFTED, lambda h: chars(h, SHIFTED))
    typed(f"{where}: signs sent without Shift that need it on a US keyboard", "/+@*.?:", lambda h: plain(h, "/+@*.?:"))
    typed(f"{where}: Command+/, Command+Shift+plus, Command+1", "[slash][plus][one]", by_sign, us)
    typed(f"{where}: Option+letter gives what that key gives with Option here", "å", lambda h: with_all(h, ["alt"], "a"), us)
    typed(f"{where}: Vietnamese letters by key", VIET, lambda h: chars(h, VIET))
    typed(f"{where}: Vietnamese letters by key at a person's pace", "ưếaệbđộ", lambda h: slowly(h, "ưếaệbđộ"))
    typed(f"{where}: large Vietnamese letters by key, with Shift", VIET.upper(), lambda h: chars(h, VIET.upper()))
    typed(f"{where}: Vietnamese as text", "Tiếng Việt: Ắ ộ Đ", lambda h: h.do("text Tiếng Việt: Ắ ộ Đ"))
    typed(f"{where}: Command+A, Command+C, Command+V", "oneone", shortcuts)
    check(R.copied == "one", f"{where}: Command+C copied it", R.copied)

    def by_control(h):
        h.do("text one", wait=0.4)
        chord(h, "ctrl", "a")
        chars(h, "x")
        chord(h, "ctrl", "e")
        chars(h, "y")
    # Under the Vietnamese and the Russian layout macOS itself does something else with these (probe-layouts).
    typed(f"{where}: Control+A to the start, Control+E to the end", "xoney", by_control, control)
    typed(f"{where}: a Vietnamese sentence by key at a person's pace", SENTENCE, sentence)
    typed(f"{where}: the same as the app's default mode sends it, with Return and Backspace", SENTENCE + "\nhai ba ở", default_mode)
    typed(f"{where}: signs that are dead keys on many layouts, each before a letter", "^a`a~a^e", lambda h: plain(h, "^a`a~a^e"))


@part
def us():
    round_("US layout")
    c, out = sh(f"clang -fobjc-arc -framework Carbon -framework Cocoa {ROOT}/tools/live/press.m -o {WORK}/press")
    check(c == 0, "the check's own keys are built", out[-300:])
    pictures("US layout")
    typed("US layout: a letter held for a while, then let go", "k", lambda h: h.do("key k down", wait=0.2) or h.do("key k up"))


@part
def another_layout():
    """Chosen by the person at the Mac while the session goes on, and back."""
    for name, i in (("French", "com.apple.keylayout.French"), ("Vietnamese", "com.apple.keylayout.Vietnamese"), ("Russian", "com.apple.keylayout.Russian"), ("US again", H["layout"])):
        out = sh([str(L), i], quiet=True)[1].strip()
        now = sh([str(L)], quiet=True)[1].strip()
        if not check(now == i, f"{name}: the layout is chosen (the check itself works)", (out, now)):
            continue
        round_(f"{name} layout", name.startswith("US"), name not in ("Vietnamese", "Russian"))
        pictures(f"{name} layout")
    sh([str(L), H["layout"]], quiet=True)


@part
def a_layout_changed_while_a_key_is_down():
    def held_over(h):
        h.do("key q down", wait=0.3)
        sh([str(L), "com.apple.keylayout.French"], quiet=True)
        time.sleep(1)
        h.do("key q down", wait=0.3)
        h.do("key q up", wait=0.3)
        H["left"] = sorted(held())
        chars(h, "qa")
    try:
        R.empty()
        R.front()
        held_over(H["h"])
        time.sleep(0.6)
        got = R.box()
        # The repeat is the same key, which the French layout reads as "a".
        check(got.startswith("q") and got.endswith("qa") and not H["left"], "a key held while the layout changes: its repeat and its release are the same key, and letters after it are right", (repr(got), "held after it:", H["left"]))
        lives("a key held while the layout changes")
    finally:
        sh([str(L), H["layout"]], quiet=True)
        time.sleep(1)


@part
def the_window_in_front_is_followed():
    """The follow thread asks macOS which program is in front."""
    h = H["h"]
    h.do("follow window", wait=2)
    for n in range(3):
        sh(["osascript", "-e", 'tell application "Finder" to activate'], 20, quiet=True)
        time.sleep(1.5)
        H_ = HE.H["w"]
        H_.front()
        time.sleep(1.5)
        sh(["osascript", "-e", 'tell application "System Events" to set frontmost of process "typed" to true'], 20, quiet=True)
        time.sleep(1.5)
    lives("follow the window in front, other programs brought to the front nine times")
    h.do("follow off", wait=0.5)


@part
def the_clipboard():
    """Text and a picture, both ways, with the window open."""
    from PIL import Image
    h, log = H["h"], lambda: H["h"].f.read_text(errors="replace")
    words_ = "Tiếng Việt từ xa"
    h.do("clip " + words_, wait=1.5)
    got = subprocess.run(["pbpaste"], capture_output=True, env=dict(os.environ, LC_ALL="en_US.UTF-8")).stdout.decode("utf-8", "replace")
    check(got == words_, "a text copied at the visitor is on this Mac's clipboard", repr(got))
    lives("a text copied at the visitor")
    subprocess.run(["pbcopy"], input="Chữ từ máy Mac".encode(), env=dict(os.environ, LC_ALL="en_US.UTF-8"))
    check(until(lambda: "clipboard Chữ từ máy Mac" in log(), 6, 0.3), "a text copied on this Mac comes to the visitor", log()[-200:])
    lives("a text copied on this Mac")
    a, b = WORK / "a.png", WORK / "b.png"
    Image.new("RGB", (120, 80), (200, 30, 60)).save(a)
    Image.new("RGB", (90, 70), (20, 160, 90)).save(b)
    h.do(f"clip-image {a}", wait=2.5)
    info = sh(["osascript", "-e", "clipboard info"], 20, quiet=True)[1].strip()
    c = WORK / "c.png"
    sh(["osascript", "-e", f'set f to open for access POSIX file "{c}" with write permission', "-e", "write (the clipboard as «class PNGf») to f", "-e", "close access f"], 20, quiet=True)
    size = Image.open(c).size if c.exists() and c.stat().st_size else None
    check(size == (120, 80), "a picture copied at the visitor is on this Mac's clipboard", (size, info[:200]))
    lives("a picture copied at the visitor")
    sh(["osascript", "-e", f'set the clipboard to (read (POSIX file "{b}") as «class PNGf»)'], 20, quiet=True)
    check(until(lambda: "clipboard-image" in log(), 8, 0.3), "a picture copied on this Mac comes to the visitor", log()[-200:])
    lives("a picture copied on this Mac")


@part
def the_web_client():
    from admin import Admin
    from webdriver import Browser
    H["h"].do("bye", wait=1)
    a, b = Admin(), Browser("chrome")
    b.go(a.base + "/login")
    b.type("input[name=username]", "admin")
    b.type("input[name=password]", "live-admin-pass-10" + "\ue007")
    until(lambda: "/login" not in b.js("return location.pathname"), 10)
    b.go(a.base + "/web/")
    if not check(until(lambda: b.js("const e=document.getElementById('w-connect');return e&&!e.hidden"), 30, 0.5), "the web client loads", b.text("#w-msg")):
        return b.end()
    b.type("#w-id", str(config("window").get("last_id")))
    b.type("#w-pw", PW + "\ue007")
    ok = until(lambda: b.js("const c=document.getElementById('w-canvas');return !document.getElementById('w-session').hidden&&c.width>0"), 25, 0.5)
    time.sleep(2)
    b.shot("letters-web")
    if not check(ok, "the web client: a session into this Mac", (b.text("#w-msg"), b.text("#w-status"))):
        return b.end()

    def keys(s):
        b.js("document.getElementById('w-canvas').focus()")
        b.keys(s)

    def held_with(mod, c):
        k = dict(cmd="\ue03d", ctrl="\ue009")[mod]
        b.call("POST", b.s + "/actions", dict(actions=[dict(type="key", id="k", actions=[dict(type="keyDown", value=k), dict(type="keyDown", value=c), dict(type="keyUp", value=c), dict(type="keyUp", value=k)])]))
        time.sleep(0.5)

    def web(what, want, do):
        R.empty()
        R.front()
        do()
        time.sleep(1)
        got = R.box()
        check(got == want, f"the web client: {what}", (got, want) if got != want else repr(got))
        alive = HE.H["alive"]()
        new = reports() - H["before"]
        check(alive and not new, f"the web client: {what}: the program lives", [f.name for f in new])
        return alive

    def copies():
        keys("one")
        for c in "ac":
            held_with("cmd", c)
        keys("\ue014")
        held_with("cmd", "v")
    # A keypad's own keys, which come without Shift.
    pad = lambda: b.call("POST", b.s + "/actions", dict(actions=[dict(type="key", id="k", actions=[dict(type=t, value=v) for v in "\ue029\ue025\ue024\ue01b" for t in ("keyDown", "keyUp")])]))
    for what, want, do in (("the keypad's / + * 1", "/+*1", pad), ("signs with Shift", ">~", lambda: keys(">~")), ("small letters and digits", SMALL + DIGITS, lambda: keys(SMALL + DIGITS)), ("large letters", "ABCXYZ", lambda: keys("ABCXYZ")), ("signs without Shift", PLAIN, lambda: keys(PLAIN)), ("Vietnamese letters", VIET, lambda: keys(VIET)), ("Command+A, C, V", "oneone", copies)):
        if not web(what, want, do):
            break
    # At a person's pace, with the Vietnamese layout chosen on that Mac.
    sh([str(L), "com.apple.keylayout.Vietnamese"], quiet=True)
    time.sleep(1)
    web("Vietnamese letters one by one at a person's pace, Vietnamese layout", "ưếaệbđộếệắộựỳ", lambda: [(keys(c), time.sleep(0.15)) for c in "ưếaệbđộếệắộựỳ"])
    web("a Vietnamese sentence, Vietnamese layout", SENTENCE, lambda: [(keys(c), time.sleep(0.1)) for c in SENTENCE])
    sh([str(L), "com.apple.keylayout.French"], quiet=True)
    time.sleep(1)
    web("signs that are dead keys there, each before a letter, French layout", "^a`e", lambda: [(keys(c), time.sleep(0.1)) for c in "^a`e"])
    sh([str(L), H["layout"]], quiet=True)
    b.shot("letters-web-after")
    b.end()


if __name__ == "__main__":
    main()

"""Row 66 on a Mac: "Lock the computer when the session ends", however it ends. One lock on each machine, as nobody here knows the password to unlock it with; what must not lock comes before it."""
import signal
import live, mac
WAY = next((a[1:] for a in live.sys.argv[1:] if a.startswith("+")), "off")
live.sys.argv = live.sys.argv[:1]
from mac import *
from mac_lock import state, asks
live.PARTS.clear()

H = {}
NEW, OLD = WORK / "new.app", WORK / "old.app"


def locked():
    return "CGSSessionScreenIsLocked" in state()


def cover():
    """The black window of privacy mode."""
    im = [w for w in windows() if w[4][2] >= 1000 and w[4][3] >= 700 and w[5] > 100 and w[2] not in ("Window Server", "loginwindow", "Dock")]
    return im


def use(which):
    """The program in /Applications is this version or 0.1.2."""
    sh(f"rm -rf {APPDIR}; ditto {which} {APPDIR}", 60, quiet=True)


@part
def begin():
    tools()
    check(install_app(), "the packaged program is in /Applications")
    allow("ScreenCapture", "Accessibility", "PostEvent", "ListenEvent", "Microphone", "AudioCapture")
    server()
    if WAY.startswith("old"):
        import urllib.request
        sh(["ditto", APPDIR, NEW], 60)
        z = WORK / "012.zip"
        urllib.request.urlretrieve("https://github.com/FablePeak/orbitdesk/releases/download/v0.1.2/orbitdesk-0.1.2-macos-aarch64.zip", z)
        sh(["ditto", "-x", "-k", z, WORK / "app-012"], 60)
        sh(["ditto", next((WORK / "app-012").glob("*.app")), OLD], 60)


def the_host(kind="window", name="host"):
    if kind == "window":
        h = H["host"] = Win(name, ORBITDESK_TEST_NO_REBOOT="1")
        H["id"] = until(lambda: config(name).get("last_id"), 30, 0.5)
        H["p"] = h.p
    else:
        H["host"] = None
        H["p"], H["id"] = host(name, ORBITDESK_TEST_NO_REBOOT="1")


def find_bar(w):
    """Where the session's bar is: its last button is the only dark red thing in the upper right; 0.1.2's buttons are nearer to each other."""
    for _ in range(10):
        im = image(shot("look")).convert("RGB")
        px = im.load()
        red = [(x, y) for y in range(70, 190) for x in range(im.width // 2, im.width) if px[x, y][0] > 150 and px[x, y][1] < 90 and px[x, y][2] < 90]
        if len(red) > 15:
            top = [(x, y) for x, y in red if y <= red[0][1] + 30]
            right = max(x for x, y in top)
            top = [(x, y) for x, y in top if x > right - 34]
            x, y = (sum(p[i] for p in top) / len(top) for i in (0, 1))
            step = 38 if w.name.startswith("old-v") else 46
            H["last"] = (x, y)
            H["nth"] = lambda i: (x - (11 - i) * step, y)
            return True
        click_at(im.width // 2, 400, 1)
    raise RuntimeError("no bar with a red button: " + w.words()[:300])


def open_menu(w, phrase="when the session ends"):
    """The menu of the session's bar that has this line: the keyboard's is the third button, the actions' the eighth."""
    dismiss(2)
    for turn in range(4):
        w.front()
        find_bar(w)
        click_at(*H["nth"](2 if phrase == "when the session ends" else 7), wait=0.8)
        H["line"] = w.find(phrase, t=1.5 + turn)
        if H["line"]:
            return
        # With its tick the line isn't always read. The menu is a light card below its button, and the line has its place there.
        bx, by = H["nth"](2)
        if phrase == "when the session ends" and not w.name.startswith("old-v"):
            px = image(shot("look")).convert("RGB").load()
            if all(min(px[int(bx + dx), int(by + dy)]) > 235 for dx, dy in ((-10, 335), (-10, 80), (320, 335), (200, 40), (100, 355))):
                H["line"] = (bx + 150, by + 289)
                return
        # No Escape: this Mac looks at itself, and a key sent there comes back here, again and again.
        shot(f"ends-no-menu-{turn}")
    raise RuntimeError(f"no menu with {phrase!r}: {w.words()[:400]}")


def tick(w, on_=True):
    n = len(H["p"].text())
    for _ in range(3):
        open_menu(w)
        shot("ends-menu")
        click_at(*H["line"], 1.2)
        said = re.findall(r"lock at the end (on|off)", H["p"].text()[n:])
        if w.find("when the session ends", t=0.5):
            click_at(*H["nth"](2), wait=0.6)
        if WAY == "oldhost" or said and said[-1] == ("on" if on_ else "off"):
            return
    raise RuntimeError(f"the line can't be set to {on_}: {H['p'].text()[n:][-300:]}")


def visitor_window(name="visitor", ticked=True):
    if not (WORK / name / "config.json").exists():
        quiet_config(name, default_password=PW)
    w = Win(name)
    w.connect(H["id"])
    if ticked is not None:
        tick(w, ticked)
    return w


def hang_up(w):
    w.front()
    find_bar(w)
    n = len(H["p"].text())
    click_at(*H["last"], 0.2)
    if w.name.startswith("old-v") and not until(lambda: "ended" in H["p"].text()[n:], 4, 0.2):
        shot("ends-pressed-once")
        find_bar(w)
        click_at(*H["last"], 0.2)


def case(what, do, t=20, locks=1, line=True):
    a, n = len(lock_lines()), len(H["p"].text())
    if not check(not locked(), f"{what}: not locked before", state()[:200]):
        return False
    t0 = time.time()
    do()
    if locks:
        got = until(locked, t, 0.2)
        took = f"{time.time() - t0:.1f} s"
        time.sleep(5)
    else:
        time.sleep(t)
        got, took = locked(), None
    shot("ends-" + re.sub(r"[^a-z0-9]+", "-", what.lower())[:60])
    said = H["p"].text()[n:]
    check(bool(got) == bool(locks), f"{what}: {'locked' if locks else 'not locked'}", (took, said[-400:]))
    more = lock_lines()[a:]
    if line:
        check(len(more) == locks and (not locks or "locking the screen" not in said or said.count("locking the screen") == 1), f"{what}: the server's log has {'one line of it' if locks else 'no line'}", more)
    if locks:
        check(not asks(), f"{what}: no question of macOS' for it", asks())
    return got


class Going:
    def __init__(self, p):
        import threading
        self.p, self.t0, self.at = p, time.time(), None
        threading.Thread(target=self.watch, daemon=True).start()

    def watch(self):
        while self.p.alive() and time.time() - self.t0 < 200:
            time.sleep(0.05)
        self.at = time.time()

    def said(self, what, t):
        until(lambda: self.at, max(0.1, t + 2 - (time.time() - self.t0)), 0.1)
        took = (self.at or time.time()) - self.t0
        crash = sh("ls -t ~/Library/Logs/DiagnosticReports 2>/dev/null | grep -i orbitdesk", quiet=True)[1].strip()
        check(not self.p.alive() and took <= t and not crash and "panicked" not in self.p.text()[-3000:], f"{what}: it goes within {t} s, without a crash", (f"{took:.1f} s", crash, self.p.text()[-300:]))


def command_q():
    H["host"].front()
    sh(["osascript", "-e", 'tell application "System Events" to keystroke "q" using {command down}'], 20, quiet=True)


def quits(how, kind):
    """The host told to end, first without any session, then with one that is to lock."""
    the_host(kind)
    time.sleep(2)
    do = {"Command+Q": command_q, "SIGTERM": lambda: os.kill(H["p"].pid, signal.SIGTERM), "Ctrl+C": lambda: os.kill(H["p"].pid, signal.SIGINT)}[how]
    g = Going(H["p"])
    do()
    g.said(f"{how} to the host's {kind} without any session", 5)
    H["p"].kill()
    the_host(kind)
    visitor_window()
    g = Going(H["p"])
    case(f"{how} to the host's {kind} with a session that is to lock", do)
    g.said(f"{how} to the host's {kind} with a session that is to lock", 15)


@part
def ends():
    if WAY == "off":
        the_host()
        w = visitor_window()
        tick(w, False)
        case("switched off again, then Disconnect", lambda: hang_up(w), 8, 0)
        # A new window: in this one the box holds the ID from before.
        w.p.kill()
        w = visitor_window(ticked=None)
        case("not ticked, the visitor's program killed", w.p.kill, 15, 0)
        w = visitor_window()
        second = visitor("visitor", H["id"], "--wait", "25", log="second")
        check(second.wait_for("connected;", 20), "a second session of the same visitor", second.text()[-300:])
        case("the window with the line closed while the same visitor's other session goes on", lambda: hang_up(w), 6, 0)
        case("the other one ends too", lambda: second.done(40), 30)
    elif WAY == "disconnect":
        the_host()
        w = visitor_window()
        other = visitor("v", H["id"], "--wait", "60", log="other")
        other.wait_for("connected;", 20)
        case("Disconnect pressed, somebody else still connected", lambda: hang_up(w))
    elif WAY == "killed":
        the_host()
        w = visitor_window()
        case("the visitor's program killed", w.p.kill, 60)
    elif WAY == "told":
        the_host()
        w = visitor_window()
        case("the visitor's program told to end (SIGTERM)", lambda: os.kill(w.p.pid, signal.SIGTERM), 30)
    elif WAY == "hang":
        the_host()
        w = visitor_window()
        os.kill(w.p.pid, signal.SIGSTOP)
        case("the visitor's program hangs, as when the network is gone", lambda: None, 170)
    elif WAY == "there":
        the_host()
        w = visitor_window()
        h = H["host"]
        h.front()
        h.click_text("Incoming", wait=1)
        shot("ends-permissions")
        for word in ("Keyboard & mouse", "Remote restart"):
            h.click_text(word, must=False)
        shot("ends-permissions-taken")
        case("the permission to type and to act taken away, the visitor killed", w.p.kill, 15, 0)
        w = visitor_window(ticked=None)
        h.front()
        h.click_text("Incoming", wait=1, must=False)
        shot("ends-incoming")
        case("disconnected by the person at the host", lambda: h.click_text("Disconnect"))
    elif WAY in ("quit", "term", "termhost", "ctrlc"):
        quits({"quit": "Command+Q", "term": "SIGTERM", "termhost": "SIGTERM", "ctrlc": "Ctrl+C"}[WAY], "window" if WAY in ("quit", "term") else "command")
    elif WAY == "black":
        the_host()
        w = visitor_window()
        w.front()
        for _ in range(3):
            # The first press may only shut a menu that is still open.
            click_at(*H["nth"](6), 3)
            if "privacy mode on" in H["p"].text():
                break
        shot("ends-black")
        if not check(cover(), "privacy mode: black before", (windows()[:4], H["p"].text()[-300:])):
            return
        f = WORK / "watch.js"
        out = OUT / "ends-watch.txt"
        # In one program, as starting one for each look would be too slow.
        f.write_text("""ObjC.import('CoreGraphics'); ObjC.import('Foundation'); ObjC.import('stdlib');
var out = $.NSFileHandle.fileHandleWithStandardOutput, end = Date.now() + 25000;
while (Date.now() < end) {
  var s = ObjC.deepUnwrap(ObjC.castRefToObject($.CGSessionCopyCurrentDictionary())), l = !!s['CGSSessionScreenIsLocked'];
  var ws = ObjC.deepUnwrap(ObjC.castRefToObject($.CGWindowListCopyWindowInfo(1, 0)));
  var c = ws.filter(w => w.kCGWindowLayer > 100 && w.kCGWindowBounds.Width >= 1000 && w.kCGWindowBounds.Height >= 700 && !['Window Server', 'loginwindow', 'Dock'].includes(w.kCGWindowOwnerName)).length;
  var k = ws.filter(w => w.kCGWindowOwnerName == 'loginwindow' && w.kCGWindowBounds.Width >= 1000).length;
  out.writeData($((Date.now() % 1000000) + ' ' + (c ? 'black' : '-') + ' ' + (l ? 'locked' : '-') + ' ' + (k ? 'lockwindow' : '-') + '\\n').dataUsingEncoding(4));
}""")
        p = subprocess.Popen(["osascript", "-l", "JavaScript", str(f)], stdout=open(out, "w"), stderr=subprocess.STDOUT)
        time.sleep(3)
        case("privacy mode on, Disconnect pressed", lambda: hang_up(w))
        p.wait(40)
        ls = [l.split(" ", 1)[1] for l in out.read_text().splitlines() if " " in l]
        import itertools
        runs = [(k, len(list(g))) for k, g in itertools.groupby(ls)]
        check(len(ls) > 50 and ls[0].startswith("black") and "- - -" not in ls, "from black to the lock: at no look was there neither", runs)
    elif WAY == "restart":
        the_host()
        w = visitor_window()
        a = len(lock_lines())
        open_menu(w, "Restart remote device")
        w.click_text("Restart remote device", wait=1)
        shot("ends-restart-question")
        # Return is Cancel here; the red button is at the card's right.
        f = OUT / "ends-restart-question.png"
        ws = [x for x in words(f, box=(302, 440, 722, 528)) if "restart" in x[0].lower()]
        click_at(*((ws[0][1] + ws[0][3] // 2, ws[0][2] + ws[0][4] // 2) if ws else (654, 482)), 1)
        until(lambda: "asks: restart" in H["p"].text(), 5, 0.3)
        if not check("asks: restart" in H["p"].text(), "the visitor asks for a restart", H["p"].text()[-300:]):
            return
        os.kill(H["p"].pid, signal.SIGTERM)
        time.sleep(14)
        check(not locked() and len(lock_lines()) == a, "the computer goes down for the restart: no lock", lock_lines()[a:])
        the_host()
        back = until(lambda: "lock at the end on" in H["p"].text(), 90, 0.5)
        shot("ends-after-restart")
        if check(back, "it is back: the session comes again by itself and brings the wish", H["p"].text()[-500:]):
            case("and that session ends", lambda: hang_up(w))
    elif WAY == "oldvisitor":
        the_host()
        use(OLD)
        w = Win("old-visitor")
        quiet_config("old-visitor", default_password=PW) if not config("old-visitor").get("last_id") else None
        w.connect(H["id"])
        open_menu(w)
        w.click_text("when the session ends", wait=1)
        key("esc", 0.4)
        time.sleep(8)
        check("ended" not in H["p"].text()[-500:] and w.p.alive(), "a 0.1.2 visitor: the session stays up with the line ticked", H["p"].text()[-300:])
        shot("ends-old-visitor")
        case("a 0.1.2 visitor killed (as in 0.1.2)", w.p.kill, 15, 0)
        w = Win("old-visitor")
        w.connect(H["id"])
        open_menu(w)
        key("esc", 0.4)
        case("a 0.1.2 visitor, Disconnect pressed", lambda: hang_up(w))
    elif WAY == "oldhost":
        use(OLD)
        the_host("command", "old-host")
        use(NEW)
        w = visitor_window()
        time.sleep(8)
        check("ended" not in H["p"].text()[-500:] and w.p.alive(), "a 0.1.2 host: the session stays up with the line ticked", H["p"].text()[-300:])
        n = len(H["p"].text())
        hang_up(w)
        time.sleep(8)
        note("a 0.1.2 host, Disconnect pressed: asked to lock, and did it (on macOS 26 0.1.2 doesn't)", (H["p"].text()[n:][-400:], locked()))
        check("asks: lock" in H["p"].text()[n:], "a 0.1.2 host is asked to lock at Disconnect, as by 0.1.2", H["p"].text()[n:][-300:])
    elif WAY == "agent":
        e = dict(os.environ)
        e.pop("ORBITDESK_CONFIG_DIR", None)
        own = lambda *a: sh([app(), *a], 60, e)
        own("set-password", PW)
        d = pathlib.Path(re.search(r"(/[^\n]*orbitdesk[^\n]*)", sh("ls -d ~/Library/Application\\ Support/*rbitdesk* ~/.config/orbitdesk 2>/dev/null", quiet=True)[1]).group(1))
        c = json.loads((d / "config.json").read_text())
        c.update(server=f"ws://{SERVER}", lan_discovery=False, direct_access=False, check_updates=False, language="en")
        (d / "config.json").write_text(json.dumps(c))
        check(own("service", "install")[0] == 0, "service install")
        H["id"] = until(lambda: json.loads((d / "config.json").read_text()).get("last_id"), 30, 1)

        class Agent:
            pid = 0

            def text(self):
                return re.sub(r"\x1b\[[0-9;]*m", "", sh("cat ~/Library/Logs/Orbitdesk/*", quiet=True)[1])
        H["p"] = Agent()
        visitor_window()
        took = []

        def stop():
            t0 = time.time()
            sh(f"launchctl bootout gui/{os.getuid()}/app.orbitdesk.host", 60)
            until(lambda: not sh("pgrep -f 'host --servic[e]'", quiet=True)[1].strip(), 30, 0.1)
            took.append(round(time.time() - t0, 1))
        case("the service stopped", stop, 30)
        check(took and took[0] < 20, "the service's program is gone in time", took)


if __name__ == "__main__":
    main()

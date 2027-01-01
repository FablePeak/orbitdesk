"""The program on a Mac: every page, a session each way, privacy mode, blocked input, service, calls, motion, screenshot, RDP, waking, lock."""
import socket
from mac import *

H = {}


@part
def begin():
    tools()
    check(install_app(), "the packaged program is in /Applications")
    allow("ScreenCapture", "Accessibility", "PostEvent", "ListenEvent", "Microphone", "AudioCapture")
    server()
    say(windows())
    c, out = sh([app(), "--version"])
    note("version", out)


@part
def pages():
    for theme in ("light", "dark"):
        quiet_config(f"page-{theme}", theme=theme)
        w = Win(f"page-{theme}")
        note(f"window, {theme}", w.me())
        shot(f"mac-{theme}-start")
        for n in ("Sessions", "Files", "Incoming", "Settings", "Sign in", "Home"):
            w.click_text(n, wait=1.2, must=False)
            shot(f"mac-{theme}-{n.lower().replace(' ', '-')}")
        check(w.p.alive(), f"every page was opened, {theme}", w.words()[:200])
        w.p.stop()


@part
def opened_as_a_person_does():
    """With `open`, so that macOS asks the program itself for its rights."""
    sh(f"open {APPDIR}; sleep 7; pgrep -lf Orbitdesk.app")
    shot("mac-open")
    sh("pkill -f Orbitdesk.app/Contents/MacOS", quiet=True)
    time.sleep(2)


@part
def session_to_this_mac():
    H["p"], H["id"] = host("host", ORBITDESK_TEST_NO_REBOOT="1")
    say(H["p"].text()[-600:])
    f = OUT / "mac-session.png"
    sh(["cliclick", "m:700,600"], quiet=True)
    v = visitor("v", H["id"], "--wait", "5", "--snapshot", f, "--move", "300,300")
    seen = []
    while v.p.poll() is None and len(seen) < 200:
        p = pointer()
        if p and (not seen or seen[-1] != p):
            seen.append(p)
        time.sleep(0.05)
    v.done(60)
    say(v.text()[-800:])
    check("connected;" in v.text() and f.exists() and mostly(f)[1] > 3, "a visitor sees this Mac", mostly(f) if f.exists() else v.text()[-400:])
    shot("mac-session-truth")
    moved = any(abs(p[0] - 300) < 3 and abs(p[1] - 300) < 3 for p in seen)
    if not moved:
        # The first session of all waits for the person's answer about the screen: once more without that question.
        note("the first session of all moved the pointer", seen)
        dismiss(3)
        v = visitor("v", H["id"], "--wait", "4", "--move", "300,300", log="v-move")
        seen = until(lambda: [p for p in [pointer()] if p and abs(p[0] - 300) < 3 and abs(p[1] - 300) < 3], 15, 0.1) or [pointer()]
        v.done(40)
        moved = seen and abs(seen[0][0] - 300) < 3
    check(moved, "and moves its pointer", seen)


@part
def session_from_this_mac():
    quiet_config("visitor", default_password=PW)
    w = H["w"] = Win("visitor")
    w.connect(H["id"])
    shot("mac-visitor-session")
    check(w.p.alive(), "a session from this Mac's window", w.words()[:300])


@part
def return_key():
    """Return in the box for the ID: several times, sent in two ways, beside a text box of macOS' own."""
    ways = {"cliclick": lambda: key("return", 0.2, True), "System Events": lambda: sh(["osascript", "-e", 'tell application "System Events" to key code 36'], 20)}
    got = WORK / "return.txt"
    sh(["clang", "-fobjc-arc", "-framework", "Cocoa", ROOT / "tools/live/typed.m", "-o", WORK / "typed-return"], 60)
    t = Proc([WORK / "typed-return", got], "typed-return")
    time.sleep(3)
    for n, press in ways.items():
        before = got.read_text() if got.exists() else ""
        for _ in range(5):
            type_text("a", 0.3)
            press()
            time.sleep(0.5)
        note(f"Return by {n} in a text box of macOS' own: new lines of 5", got.read_text()[len(before):].count("\n") if got.exists() else "no file")
    t.stop()
    quiet_config("returns")
    w = Win("returns")
    for n, press in ways.items():
        for pause in (0.8, 2.5):
            r = []
            for k in range(4):
                w.click_text("Home", wait=1)
                b = w.box()
                click_at(b[0] + 210, b[1] + 130, 0.4)
                sh(["cliclick", "kd:cmd", "t:a", "ku:cmd"], 20, quiet=True)
                type_text(H["id"], wait=pause)
                press()
                f = shot(f"return-{n.split()[0].lower()}-{pause}-{k}")
                hit = bool(w.find("Password Required", t=5))
                r.append(hit)
                if hit:
                    w.click_text("Cancel", wait=1.2)
            check(all(r), f"Return in the box for the ID, by {n}, {pause} s after the last letter: it connects, 4 times", r)
    w.p.stop()


@part
def password_window_and_another_program():
    """The password is in another program: it comes to the front while the question is open, then Orbitdesk again."""
    quiet_config("asker")
    w = Win("asker")
    w.click_text("Enter Remote ID")
    type_text(H["id"], wait=0.8)
    key("return", 1)
    if not w.find("Password Required", t=10):
        shot("mac-no-question")
        w.p.stop()
        return check(False, "the question for the password", w.words()[:300])
    sh(["open", "-a", "Finder"], quiet=True)
    time.sleep(1.5)
    w.front()
    f = shot("mac-question-again")
    check(w.find("Password Required", t=2), "another program in front and back: the question is still there", text_of(f)[:300])
    n = len(w.p.text())
    type_text(PW)
    shot("mac-question-typed")
    key("return", 1)
    got = until(lambda: re.search(r"connected to", w.p.text()[n:]), 8)
    if not check(got, "and what is typed goes into its box, as before"):
        p = w.find("Remember password", t=2)
        if p:
            click_at(p[0], p[1] - 40, 0.5)
            type_text(PW)
            shot("mac-question-typed-again")
            key("return", 1)
            check(until(lambda: re.search(r"connected to", w.p.text()[n:]), 8), "after a click into the box it does")
    w.p.stop()


@part
def screenshot():
    w = H["w"]
    d = pathlib.Path.home() / "Pictures" / "Orbitdesk"
    before = set(d.glob("*")) if d.exists() else set()
    w.front()
    b = w.box()
    mid = b[0] + 72 + (b[2] - b[0] - 72) / 2
    # The bar's buttons are 46 apart; the menu of actions is found by its entry.
    y = b[1] + (b[3] - b[1] - 720 if b[3] - b[1] > 720 else 28) + 98
    found = None
    for k in range(-6, 7):
        click_at(mid + k * 23, y, wait=0.8)
        if w.find("Take screenshot", t=0.5):
            found = k
            break
        key("esc", 0.3)
    shot("mac-actions-menu")
    H["bar"] = (mid, y, found)
    if not check(found is not None, "the session's menu has Take screenshot", w.words()[:300]):
        return
    w.click_text("Take screenshot", wait=0.8)
    f = shot("mac-shot-message")
    new = [p for p in (d.glob("*") if d.exists() else []) if p not in before]
    check(new and mostly(new[0])[1] > 3, "a screenshot in Pictures/Orbitdesk, not black", [(p.name, image(p).size) for p in new])
    note("the message", w.words()[:300])


@part
def end_visitor():
    H["w"].p.stop()


def cover():
    """The black window of privacy mode."""
    return [w for w in windows() if w[5] >= 1000 and w[4][2] >= 800 and w[2] == "osascript"]


@part
def privacy():
    f = OUT / "mac-priv-seen.png"
    v = visitor("v", H["id"], "--privacy", "--wait", "8", "--snapshot", f)
    c = until(cover, 15)
    check(c, "privacy mode: a black window above everything", c or v.text()[-400:])
    time.sleep(1)
    shot("mac-priv-screencapture")
    note("a picture taken by macOS while it is black (the window asks to be left out)", mostly(OUT / "mac-priv-screencapture.png"))
    v.done(40)
    check(f.exists() and mostly(f)[1] > 3, "the visitor still sees the desktop", mostly(f) if f.exists() else v.text()[-300:])
    check(until(lambda: not cover(), 8, 0.3), "the session ended: the screen is back")
    v = visitor("v", H["id"], "--privacy", "--wait", "60")
    until(cover, 15)
    v.kill()
    check(until(lambda: not cover(), 30, 0.5), "the visitor's program killed: the screen is back")
    v = visitor("v", H["id"], "--privacy", "--wait", "60")
    if check(until(cover, 15), "black again"):
        H["p"].kill()
        t0 = time.time()
        ok = until(lambda: not cover(), 20, 0.5)
        check(ok, "the host's program killed: the screen is back", f"{round(time.time() - t0, 1)} s" if ok else f"still black after 20 s: {cover()}, {sh('pgrep -lf osascript', quiet=True)[1][:200]}")
        v.kill()
        H["p"], H["id"] = host("host", ORBITDESK_TEST_NO_REBOOT="1")
        ok = until(lambda: not cover(), 15, 0.5)
        check(ok, "and at the latest when the host has started again", cover())
        v = visitor("v", H["id"], "--privacy", "--wait", "6", "--snapshot", OUT / "mac-priv-after-kill.png", log="v-priv-next")
        v.done(40)
        check(until(lambda: not cover(), 10, 0.5), "a whole session with privacy mode after that: the screen is back", cover())
        sh("pkill osascript", quiet=True)
        return
    H["p"], H["id"] = host("host", ORBITDESK_TEST_NO_REBOOT="1")


@part
def block_input():
    """What another program posts counts as the person's own here, so cliclick is the person."""
    sh(f"clang -fobjc-arc -framework Cocoa {ROOT}/tools/live/typed.m -o {WORK}/typed")
    box = Proc([WORK / "typed", WORK / "typed.txt"], "typed")
    time.sleep(2)
    sh(["cliclick", "m:200,200"], quiet=True)
    sh(["cliclick", "m:260,220"], quiet=True)
    check(pointer() == (260, 220), "the person's mouse moves before", pointer())
    typed = lambda: (time.sleep(0.4), (WORK / "typed.txt").read_text() if (WORK / "typed.txt").exists() else "")[1]
    click_at(700, 560)
    type_text("before it all")
    shot("mac-block-before")
    v = visitor("v", H["id"], "--type", "from the visitor", "--wait", "2")
    v.done(40)
    check("from the visitor" in typed(), "what the visitor types arrives", typed())
    if not check("before it all" in typed(), "what the person types arrives before (the check itself works)", typed()):
        return
    v = visitor("v", H["id"], "--action", "block-input", "--wait", "14")
    ok = v.wait_for("BlockInputOn done", 15)
    check(ok, "the visitor blocks the mouse and keyboard", v.text()[-300:])
    time.sleep(0.5)
    a = pointer()
    sh(["cliclick", "m:500,500"], quiet=True)
    note("the person's mouse while blocked", (a, pointer()))
    type_text("person types")
    check("person types" not in typed(), "blocked: what the person types doesn't arrive", typed())
    w = visitor("w", H["id"], "--type", "visitor two", "--wait", "1", log="v-two")
    w.done(20)
    note("blocked: what a visitor types meanwhile", typed())
    v.done(40)
    time.sleep(1)
    type_text("after the session")
    check("after the session" in typed(), "after the session the keyboard works again", typed())
    for who in ("visitor", "host"):
        v = visitor("v", H["id"], "--action", "block-input", "--wait", "60")
        v.wait_for("BlockInputOn done", 15)
        type_text("still blocked?")
        check("still blocked?" not in typed(), f"{who} to be killed: blocked before", typed())
        (v if who == "visitor" else H["p"]).kill()
        ok = until(lambda: (type_text(f"{who} killed"), f"{who} killed" in typed())[1], 30, 1)
        check(ok, f"the {who}'s program killed: the keyboard works again", typed())
        v.kill()
        (WORK / "typed.txt").unlink(missing_ok=True)
    box.stop()
    H["p"], H["id"] = host("host", ORBITDESK_TEST_NO_REBOOT="1")


@part
def actions():
    for a in ("restart", "ctrl-alt-del", "elevate"):
        v = visitor("v", H["id"], "--action", a, "--wait", "1")
        v.done(40)
        note(f"action {a}", v.text()[-250:])

@part
def wake():
    s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEPORT, 1)
    s.setsockopt(socket.SOL_SOCKET, socket.SO_BROADCAST, 1)
    s.bind(("", 9))
    s.settimeout(5)
    mac = "02:11:22:33:44:55"
    c, out = cli("v", "wake", mac)
    try:
        d, who = s.recvfrom(2000)
    except TimeoutError:
        d, who = b"", None
    check(c == 0 and d == b"\xff" * 6 + bytes.fromhex(mac.replace(":", "")) * 16, "the magic packet with the card's address, caught on UDP 9", (who, len(d), out))


@part
def rdp():
    w = H["w"] = Win("visitor")
    w.click_text("Home", wait=1)
    w.click_text("Enter Remote ID", must=False)
    type_text(H["id"])
    b = w.box()
    click_at(b[0] + 354, b[1] + 175, wait=1)
    shot("mac-more-ways")
    if check(w.find("RDP", t=3), "More ways to connect has RDP", w.words()[:300]):
        w.click_text("RDP", wait=2)
        if w.find("Password Required", t=4):
            type_text(PW)
            key("return", 6)
        f = shot("mac-rdp")
        t = text_of(f)
        check("No RDP app found" in w.words() or "no application" in t.lower(), "no such app on this Mac: something says so", t[:500])
    w.p.stop()


def moving(w, name):
    """A film of going to Home: how much of the picture changes from one picture to the next, 30 a second."""
    b = w.box()
    click_at(b[0] + 36, b[1] + 28 + 159, wait=1.5)
    p = (b[0] + 36, b[1] + 28 + 96)
    f = OUT / f"{name}.mov"
    film = subprocess.Popen(["screencapture", "-v", "-V", "4", "-x", str(f)])
    time.sleep(2)
    click_at(*p, wait=0)
    film.wait(30)
    d = WORK / name
    d.mkdir(exist_ok=True)
    sh(f"ffmpeg -v error -i {f} -vf fps=30,scale=400:-1 {d}/%03d.png", quiet=True)
    fs = [image(x).convert("L") for x in sorted(d.glob("*.png"))]
    return [round(sum(1 for a, b in zip(x.getdata(), y.getdata()) if abs(a - b) > 16) / (x.width * x.height), 3) for x, y in zip(fs, fs[1:])]


@part
def reduced_motion():
    sh("brew install -q ffmpeg 2>&1 | tail -1", 600)
    t_ = int(time.time())
    peers = {str(100000001 + i): dict(alias=n, hostname=n, username="", os="macos", favorite=False, last=t_ - 60 * i) for i, n in enumerate(("Office PC", "Studio Mac", "Reception", "Warehouse", "Accounts"))}
    quiet_config("motion", recent=list(peers), peers=peers)
    asks = lambda: sh(["osascript", "-l", "JavaScript", "-e", "ObjC.import('Cocoa'); $.NSWorkspace.sharedWorkspace.accessibilityDisplayShouldReduceMotion"], quiet=True)[1].strip()
    note("these machines come with motion reduced", asks())
    sh("defaults write com.apple.universalaccess reduceMotion -bool false; defaults read com.apple.universalaccess reduceMotion")
    time.sleep(2)
    note("and after switching it off", asks())
    w = Win("motion")
    a = moving(w, "mac-motion-on")
    # In System Settings, as a person does it: only that tells the programs that run.
    sh(["open", "x-apple.systempreferences:com.apple.Accessibility-Settings.extension?Display"], quiet=True)
    time.sleep(6)
    for pane in ("Motion", "Display", "Seeing_Display"):
        p = where(shot("mac-motion-settings"), "Reduce motion")
        if p:
            break
        sh(["open", f"x-apple.systempreferences:com.apple.Accessibility-Settings.extension?{pane}"], quiet=True)
        time.sleep(4)
    s = next((x[4] for x in windows() if x[2] == "System Settings" and x[4][3] > 300), None)
    if p and s:
        for dx in (38, 48, 28, 60):
            click_at(s[0] + s[2] - dx, p[1], 1.5)
            if asks() == "true":
                break
    shot("mac-motion-settings-after")
    by_hand = asks() == "true"
    note("switched on in System Settings", (by_hand, p, s))
    sh("pkill -x 'System Settings'", quiet=True)
    if not by_hand:
        sh("defaults write com.apple.universalaccess reduceMotion -bool true; defaults read com.apple.universalaccess reduceMotion")
    time.sleep(2)
    w.front()
    b = moving(w, "mac-motion-off-live")
    w.p.stop()
    w = Win("motion")
    d = moving(w, "mac-motion-off-start")
    steps = lambda v: sum(1 for x in v if x > 0.004)
    note("changed part from picture to picture", dict(on=[x for x in a if x], off_while_running=[x for x in b if x], off_at_start=[x for x in d if x]))
    check(steps(a) > 4, "with motion, Home comes in over several pictures (the check itself works)", steps(a))
    check(steps(d) <= 3, "the system's setting on before the start: it is there at once", steps(d))
    (check if by_hand else lambda ok, *a: note(*a))(steps(b) <= 3, "switched on while the program runs: at once too" + ("" if by_hand else " (written into the settings' file only, which tells no program)"), steps(b))
    check(w.p.alive() and w.find("Recent sessions"), "everything is there with motion off", w.words()[:200])
    w.p.stop()
    sh("defaults write com.apple.universalaccess reduceMotion -bool false", quiet=True)


@part
def voice():
    A = Win("voice-host")
    until(lambda: config("voice-host").get("last_id"), 20)
    i = config("voice-host")["last_id"]
    quiet_config("voice-visitor", default_password=PW)
    B = Win("voice-visitor")
    B.connect(i)
    shot("mac-voice-session")
    b = B.box()
    mid, y = b[0] + 72 + (b[2] - b[0] - 72) / 2, b[1] + 28 + 98
    n = len(A.p.text())
    for k in (-2.5, -2, -3, -1.5, -1, -3.5):
        click_at(mid + k * 46, y, wait=1.5)
        if re.search(r"call", A.p.text()[n:] + B.p.text()[-300:], re.I) or "Calling" in B.words():
            break
        key("esc", 0.3)
    shot("mac-voice-calling")
    note("words while calling", B.words()[:300])
    w = next((x for x in windows(A.p.pid) if "Connection" in x[3]), None)
    note("the host's connection window", w)
    A.front()
    f = shot("mac-voice-asked")
    if not where(f, "Decline"):
        # The window of the connection is behind the main one: the same is on the page Incoming.
        A.click_text("Incoming")
        f = shot("mac-voice-asked")
    p = where(f, "Decline")
    if check(p, "the host is asked", text_of(f)[:500]):
        # Answer is black on orange, which the reader of words misses: left of Decline.
        click_at(p[0] - 96, p[1], wait=4)
        f = shot("mac-voice-on")
        check("Hang" in text_of(f) or "call" in text_of(f).lower(), "answered: the call is on", text_of(f)[:400])
        say(A.p.text()[-500:])
        p = where(f, "Hang up")
        if p:
            click_at(*p, wait=2)
        shot("mac-voice-off")
    A.p.stop()
    B.p.stop()


@part
def service():
    H["p"].stop()
    e = dict(os.environ)
    e.pop("ORBITDESK_CONFIG_DIR", None)
    own = lambda *a: sh([app(), *a], 60, e)
    own("set-password", PW)
    d = pathlib.Path(re.search(r"(/[^\n]*orbitdesk[^\n]*)", sh(f"ls -d ~/Library/Application\\ Support/*rbitdesk* ~/.config/orbitdesk 2>/dev/null", quiet=True)[1]).group(1))
    c = json.loads((d / "config.json").read_text())
    c.update(server=f"ws://{SERVER}", lan_discovery=False, direct_access=False, check_updates=False, language="en")
    (d / "config.json").write_text(json.dumps(c))
    plist = pathlib.Path.home() / "Library/LaunchAgents/app.orbitdesk.host.plist"
    c, out = own("service", "install")
    check(c == 0 and plist.exists(), "service install", out)
    time.sleep(6)
    st = own("service", "status")[1]
    check("running" in st and "not running" not in st, "it runs", st)
    sh("cat ~/Library/Logs/Orbitdesk/* | tail -15")
    i = until(lambda: json.loads((d / "config.json").read_text()).get("last_id"), 20, 1)

    def reach(what):
        f = OUT / f"mac-service-{re.sub(r'[^a-z]+', '-', what.lower())}.png"
        for _ in range(4):
            v = visitor("v", i or "000", "--wait", "2", "--snapshot", f, log="v-service")
            v.done(40)
            if f.exists():
                return check(mostly(f)[1] > 2, what, (mostly(f), v.text()[-200:]))
            time.sleep(4)
        return check(False, what, v.text()[-500:])

    reach("a session through the service")
    sh("pkill -9 -f 'orbitdesk host --service'", quiet=True)
    time.sleep(12)
    reach("a session after the service's program was killed")
    u_ = os.getuid()
    sh(f"launchctl bootout gui/{u_}/app.orbitdesk.host; sleep 2; launchctl bootstrap gui/{u_} {plist}; sleep 5; launchctl print gui/{u_}/app.orbitdesk.host | grep -E 'state|pid|runs'")
    reach("a session after it was loaded as at signing in")
    # Another copy put over the app, as an upgrade is done on a Mac.
    pids = lambda: set(sh("pgrep -f 'host --servic[e]'", quiet=True)[1].split())
    a = pids()
    sh(f"rm -rf {APPDIR}; ditto -x -k {find('*.zip')} /Applications; touch {APPDIR}/Contents/MacOS/orbitdesk")
    ok = until(lambda: pids() and not pids() & a, 60, 1)
    check(ok, "the app replaced: the service starts the new one by itself", (a, pids()))
    i = json.loads((d / "config.json").read_text()).get("last_id")
    reach("a session after the app was replaced")
    sh(f"mv {APPDIR} ~/.Trash/")
    ok = until(lambda: not pids() and not plist.exists(), 70, 1)
    check(ok, "the app dragged to the Trash: its service goes with it", (pids(), plist.exists(), sh("launchctl list | grep -i app.orbitdesk.host", quiet=True)[1]))
    sh(f"rm -rf {APPDIR}; mv ~/.Trash/Orbitdesk.app /Applications/")
    c, out = own("service", "install")
    check(c == 0 and until(pids, 15, 1), "and can be turned on again", out)
    c, out = own("service", "uninstall")
    time.sleep(2)
    left = sh("pgrep -lf 'host --servic[e]'; launchctl list | grep -i app.orbitdesk.host; ls ~/Library/LaunchAgents | grep -i orbitdesk", quiet=True)[1].strip()
    check(c == 0 and not plist.exists() and not left, "service uninstall: no file, no program left", (out, left))


@part
def lock():
    H["p"], H["id"] = host("host", ORBITDESK_TEST_NO_REBOOT="1")
    v = visitor("v", H["id"], "--action", "lock", "--wait", "3", "--snapshot", OUT / "mac-locked.png")
    time.sleep(3)
    asked = dismiss(6)
    note("macOS asks the person at the Mac before it locks for the first time", asked)
    v.done(40)
    state = lambda: sh(["osascript", "-l", "JavaScript", "-e", "ObjC.import('CoreGraphics'); ObjC.import('Foundation'); JSON.stringify(ObjC.deepUnwrap(ObjC.castRefToObject($.CGSessionCopyCurrentDictionary())))"], quiet=True)[1]
    locked = lambda t: until(lambda: "CGSSessionScreenIsLocked" in state(), t, 1)
    said = lambda v: "\n".join(l for l in v.text().splitlines() if not l.startswith("frame"))[-300:]
    first = locked(6)
    shot("mac-locked-screen")
    note("the first lock, answered by the person at the Mac with Allow", (bool(first), said(v)))
    ok = first
    if not ok:
        v = visitor("v", H["id"], "--action", "lock", "--wait", "4", "--snapshot", OUT / "mac-locked-2.png", log="v-lock-2")
        v.done(40)
        ok = locked(6)
        shot("mac-locked-screen-2")
    check(ok, "lock locks this Mac, at the latest when it is asked again", (said(v), state()[:300]))
    if not ok:
        # Can this machine be locked at all, and by the keys?
        sh(["cliclick", "kd:ctrl,cmd", "t:q", "ku:ctrl,cmd"])
        note("control: the same keys pressed by this script lock it", bool(locked(6)))
        shot("mac-locked-control-keys")
        sh([sys.executable, "-c", "import ctypes; ctypes.CDLL('/System/Library/PrivateFrameworks/login.framework/Versions/Current/login').SACLockScreenImmediate()"])
        note("control: the system's own call locks it", bool(locked(6)))
        shot("mac-locked-control-call")


if __name__ == "__main__":
    main()

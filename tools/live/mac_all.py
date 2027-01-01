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
    v = visitor("v", H["id"], "--wait", "3", "--snapshot", f, "--move", "300,300")
    v.done(60)
    say(v.text()[-800:])
    check("connected;" in v.text() and f.exists() and mostly(f)[1] > 3, "a visitor sees this Mac", mostly(f) if f.exists() else v.text()[-400:])
    shot("mac-session-truth")
    p = pointer()
    check(p and abs(p[0] - 300) < 3 and abs(p[1] - 300) < 3, "and moves its pointer", p)


@part
def session_from_this_mac():
    quiet_config("visitor", default_password=PW)
    w = H["w"] = Win("visitor")
    w.connect(H["id"])
    shot("mac-visitor-session")
    check(w.p.alive(), "a session from this Mac's window", w.words()[:300])


@part
def screenshot():
    w = H["w"]
    d = pathlib.Path.home() / "Pictures" / "Orbitdesk"
    before = set(d.glob("*")) if d.exists() else set()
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
    sh(["cliclick", "m:200,200"], quiet=True)
    sh(["cliclick", "m:260,220"], quiet=True)
    check(pointer() == (260, 220), "the person's mouse moves before", pointer())
    sh("osascript -e 'tell application \"TextEdit\" to activate' -e 'tell application \"TextEdit\" to make new document'; sleep 2", quiet=True)
    typed = lambda: sh(["osascript", "-e", 'tell application "TextEdit" to get text of document 1'], quiet=True)[1].strip()
    type_text("before it all")
    shot("mac-block-before")
    if not check("before it all" in typed(), "what the person types arrives before (the check itself works)", typed()):
        return
    v = visitor("v", H["id"], "--action", "block-input", "--wait", "12")
    ok = v.wait_for("BlockInputOn done", 15)
    check(ok, "the visitor blocks the mouse and keyboard", v.text()[-300:])
    time.sleep(0.5)
    a = pointer()
    sh(["cliclick", "m:500,500"], quiet=True)
    b = pointer()
    note("the person's mouse while blocked", (a, b))
    type_text("person types")
    said = sh(["osascript", "-e", 'tell application "TextEdit" to get text of document 1'], quiet=True)[1].strip()
    check("person types" not in said, "blocked: what the person types doesn't arrive", said)
    v.done(40)
    time.sleep(1)
    type_text("after the session")
    said = sh(["osascript", "-e", 'tell application "TextEdit" to get text of document 1'], quiet=True)[1].strip()
    check("after the session" in said, "after the session the keyboard works again", said)
    v = visitor("v", H["id"], "--action", "block-input", "--wait", "60")
    v.wait_for("BlockInputOn done", 15)
    H["p"].kill()
    time.sleep(1)
    type_text("host killed")
    said = sh(["osascript", "-e", 'tell application "TextEdit" to get text of document 1'], quiet=True)[1].strip()
    check("host killed" in said, "the host's program killed: the keyboard works again", said)
    v.kill()
    sh("osascript -e 'tell application \"TextEdit\" to quit saving no'", quiet=True)
    H["p"], H["id"] = host("host", ORBITDESK_TEST_NO_REBOOT="1")


@part
def actions():
    for a in ("restart", "ctrl-alt-del", "elevate"):
        v = visitor("v", H["id"], "--action", a, "--wait", "1")
        v.done(40)
        note(f"action {a}", v.text()[-250:])
    size = lambda: sh("system_profiler SPDisplaysDataType | grep Resolution", quiet=True)[1].strip()
    a = size()
    v = visitor("v", H["id"], "--wait", "1")
    v.done(40)
    m = re.search(r"can switch to ([^\n]+)", v.text())
    note("sizes this Mac offers", (a, m and m.group(1)[:300]))
    other = next((s for s in re.findall(r"\d+x\d+", m.group(1) if m else "") if s.replace("x", " x ") not in a), None)
    if other:
        v = visitor("v", H["id"], "--resolution", other, "--wait", "6")
        check(until(lambda: size() != a, 15, 1), f"the visitor changes the resolution to {other}", size())
        v.done(40)
        check(until(lambda: size() == a, 10, 1), "put back when the session ends", size())
        v = visitor("v", H["id"], "--resolution", other, "--wait", "60")
        until(lambda: size() != a, 15, 1)
        H["p"].kill()
        check(until(lambda: size() == a, 12, 1), "put back when the host's program is killed", size())
        v.kill()
        H["p"], H["id"] = host("host", ORBITDESK_TEST_NO_REBOOT="1")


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
    p = w.find("Connect")
    b = w.box()
    click_at(b[0] + 352, p[1], wait=1)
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
    w.click_text("Sessions", wait=1.5)
    p = w.find("Home")
    click_at(*p, wait=0)
    fs = [image(shot(f"{name}-{i}")).resize((400, 300)) for i in range(6)]
    time.sleep(1.5)
    last = image(shot(f"{name}-end")).resize((400, 300))
    return [round(sum(1 for a, b in zip(f.getdata(), last.getdata()) if max(abs(x - y) for x, y in zip(a[:3], b[:3])) > 24) / 120000, 4) for f in fs]


@part
def reduced_motion():
    quiet_config("motion")
    w = Win("motion")
    a = moving(w, "mac-motion-on")
    c, out = sh("defaults write com.apple.universalaccess reduceMotion -bool true; defaults read com.apple.universalaccess reduceMotion")
    sh(["osascript", "-l", "JavaScript", "-e", "ObjC.import('Cocoa'); $.NSWorkspace.sharedWorkspace.accessibilityDisplayShouldReduceMotion"])
    time.sleep(2)
    b = moving(w, "mac-motion-off-live")
    w.p.stop()
    w = Win("motion")
    d = moving(w, "mac-motion-off-start")
    note("part still moving, picture by picture", dict(on=a, off_while_running=b, off_at_start=d))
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
    p = where(f, "Answer")
    if check(p, "the host is asked", text_of(f)[:500]):
        click_at(*p, wait=4)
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
    c, out = own("service", "uninstall")
    time.sleep(2)
    left = sh("pgrep -lf 'host --servic[e]'; launchctl list | grep -i orbitdesk; ls ~/Library/LaunchAgents | grep -i orbitdesk", quiet=True)[1].strip()
    check(c == 0 and not plist.exists() and not left, "service uninstall: no file, no program left", (out, left))


@part
def lock():
    H["p"], H["id"] = host("host", ORBITDESK_TEST_NO_REBOOT="1")
    v = visitor("v", H["id"], "--action", "lock", "--wait", "3", "--snapshot", OUT / "mac-locked.png")
    v.done(40)
    time.sleep(2)
    c, out = sh(["osascript", "-l", "JavaScript", "-e", "ObjC.import('CoreGraphics'); ObjC.import('Foundation'); JSON.stringify(ObjC.deepUnwrap(ObjC.castRefToObject($.CGSessionCopyCurrentDictionary())))"])
    check("CGSSessionScreenIsLocked" in out, "lock locks this Mac", (v.text()[-250:], out[:400]))
    shot("mac-locked-screen")


if __name__ == "__main__":
    main()

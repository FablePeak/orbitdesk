"""Privacy mode when the screens change under it, and a changed resolution after both programs are killed, on a Mac."""
from mac import *
import killed

H = {}


@part
def begin():
    tools()
    check(install_app(), "installed")
    allow("ScreenCapture", "Accessibility", "PostEvent", "ListenEvent")
    c, out = sh(f"clang -fobjc-arc -framework Cocoa {ROOT}/tools/live/virtual_display.m -o {WORK}/vd")
    H["vd"] = c == 0
    server()
    again()
    v = visitor("v", H["id"], "--wait", "1", log="v-first")
    v.done(60)
    say(v.text()[-900:])
    m = re.search(r"can switch to ([^\n]+)", v.text())
    H["sizes"] = [tuple(map(int, s.split("x"))) for s in re.findall(r"\d+x\d+", m.group(1) if m else "")]
    note("sizes this Mac's display offers", H["sizes"])


def again():
    """With LIVE_HOST_012 the released 0.1.2 shares the Mac: in /Applications while it starts, as macOS' permissions go by the place."""
    old = os.environ.get("LIVE_HOST_012") and pathlib.Path(old_program()).parents[2]
    if old:
        sh(f"rm -rf {WORK}/new.app; ditto {APPDIR} {WORK}/new.app; rm -rf {APPDIR}; ditto {old} {APPDIR}", 60)
    H["p"], H["id"] = host("host", ORBITDESK_TEST_NO_REBOOT="1")
    if old:
        say("the host says of itself:", H["p"].text()[:300])
        sh(f"rm -rf {APPDIR}; ditto {WORK}/new.app {APPDIR}", 60)


def screens():
    js = "ObjC.import('Cocoa'); var s=$.NSScreen.screens, o=[], H=s.objectAtIndex(0).frame.size.height; for (var i=0;i<s.count;i++){var f=s.objectAtIndex(i).frame; o.push([f.origin.x, H-f.origin.y-f.size.height, f.size.width, f.size.height])} JSON.stringify(o)"
    return [tuple(int(v) for v in s) for s in json.loads(sh(["osascript", "-l", "JavaScript", "-e", js], quiet=True)[1].strip().splitlines()[-1])]


def covers():
    return [w[4] for w in windows() if w[2] == "osascript" and w[5] >= 1000]


def black(what):
    time.sleep(2)
    out, cs = {}, covers()
    for s in screens():
        # The covers don't overlap, so their parts add up.
        a = sum(max(0, min(c[0] + c[2], s[0] + s[2]) - max(c[0], s[0])) * max(0, min(c[1] + c[3], s[1] + s[3]) - max(c[1], s[1])) for c in cs)
        out[str(s)] = min(100, round(100 * a / (s[2] * s[3])))
    return check(out and all(v >= 99 for v in out.values()), what, f"per cent of each display under a black window: {out}; windows {cs}")


def on_(*more, log):
    v = visitor("v", H["id"], "--privacy", *more, log=log)
    return v, until(covers, 20, 0.5)


@part
def larger():
    now = screens()[0][2:]
    small = next((s for s in sorted(H["sizes"]) if s[0] >= 800 and s != now), None)
    big = max(H["sizes"], default=None)
    note("now, a smaller size, the largest", (now, small, big))
    if not small or small == big:
        return skip("a display becomes larger on a Mac", "this machine's display offers one size only")
    v, ok = on_("--resolution", f"{big[0]}x{big[1]}", "--wait", "12", log="v-larger")
    check(ok, "privacy mode on", v.text()[-300:])
    black(f"the visitor picks the largest resolution {big}: all black")
    v.done(40)


@part
def added_and_moved():
    if not H["vd"]:
        return skip("a display is added on a Mac", "the helper didn't compile")
    v, ok = on_("--wait", "40", log="v-added")
    if not check(ok, "privacy mode on, one display", v.text()[-300:]):
        return
    black("before: all black")
    log = open(OUT / "virtual.log", "w+b")
    p = subprocess.Popen([str(WORK / "vd"), "1280", "720"], stdin=subprocess.PIPE, stdout=log, stderr=log)
    time.sleep(5)
    say((OUT / "virtual.log").read_text())
    if len(screens()) < 2:
        skip("a display is added on a Mac", "this machine takes no virtual display: " + (OUT / "virtual.log").read_text()[:200])
    else:
        black("a second display is added: every display is black")
        sh(f"screencapture -x {OUT}/mac-two-1.png {OUT}/mac-two-2.png", quiet=True)
        v.kill()
        until(lambda: not covers(), 20, 0.5)
        v, ok = on_("--wait", "40", log="v-moved")
        black("privacy mode turned on with both displays: every display is black")
        p.stdin.write(f"0 {screens()[0][3]}\n".encode())
        p.stdin.flush()
        time.sleep(3)
        say((OUT / "virtual.log").read_text())
        black("the second display is moved below the first: every display is black")
    p.stdin.close()
    v.kill()


@part
def resolution_left():
    size = lambda: screens()[0][2:]
    a = size()
    b = next((s for s in H["sizes"] if s != a), None)
    if not b:
        return skip("a changed resolution on a Mac", "this machine's display offers one size only")
    for who in ("session", "visitor", "host", "both"):
        v = visitor("v", H["id"], "--resolution", f"{b[0]}x{b[1]}", "--wait", "12" if who == "session" else "60", log=f"v-res-{who}")
        # Ten seconds and more where the sound system asks somebody first: the session waits for it.
        if not check(until(lambda: size() != a, 20, 0.5), f"{who} ends: the resolution was changed before", (size(), v.text()[-200:])):
            v.kill()
            continue
        if who in ("host", "both"):
            H["p"].kill()
        if who in ("visitor", "both"):
            v.kill()
        check(until(lambda: size() == a, 25, 0.5), f"{who} ends or is killed: the resolution is put back", size())
        v.kill()
        if who in ("host", "both"):
            again()
            check(until(lambda: size() == a, 10, 0.5), f"{who} killed: put back at the host's next start", size())


@part
def a_file_halfway():
    killed.file_halfway(H, again)


if __name__ == "__main__":
    main()

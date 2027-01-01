"""Row 66 on a Mac: lock. One way of locking on each machine, as nobody here knows the password to unlock it with: menu, insert, end, killed, fails; and rdp for row 22."""
from mac import *

H = {}
WAY = next((a[1:] for a in sys.argv[1:] if a.startswith("+")), "menu")
sys.argv = sys.argv[:1]
ASKERS = ("UserNotificationCenter", "CoreServicesUIAgent", "universalAccessAuthWarn")


def state():
    return sh(["osascript", "-l", "JavaScript", "-e", "ObjC.import('CoreGraphics'); ObjC.import('Foundation'); JSON.stringify(ObjC.deepUnwrap(ObjC.castRefToObject($.CGSessionCopyCurrentDictionary())))"], quiet=True)[1]


def locked(t):
    return until(lambda: "CGSSessionScreenIsLocked" in state(), t, 0.5)


def asks():
    return [(w[2], w[4]) for w in windows() if w[2] in ASKERS and w[4][2] > 150]


def told(v):
    return [l for l in v.text().splitlines() if "LockScreen" in l]


@part
def begin():
    tools()
    check(install_app(), "the packaged program is in /Applications")
    allow("ScreenCapture", "Accessibility", "PostEvent", "ListenEvent", "Microphone", "AudioCapture")
    server()
    note("before", (locked(1), asks(), state()[:300]))


def through_the_lock(what):
    """The same Mac, locked: does a visitor see it, and do the mouse and the pictures go on?"""
    v = visitor("v", H["id"], "--move", "420,330", "--wait", "5", "--snapshot", OUT / f"lock-{WAY}-seen.png", log="v-while-locked")
    time.sleep(5)
    p = pointer()
    v.done(40)
    f = OUT / f"lock-{WAY}-seen.png"
    check("connected;" in v.text() and f.exists() and mostly(f)[1] > 3, f"{what}: a visitor who comes then sees the locked screen", mostly(f) if f.exists() else v.text()[-300:])
    check(p and abs(p[0] - 420) < 3 and abs(p[1] - 330) < 3, f"{what}: and moves its mouse", p)


@part
def from_the_menu():
    if WAY != "menu":
        return
    t0 = time.time()
    H["p"], H["id"] = host("host", ORBITDESK_TEST_NO_REBOOT="1")
    v = visitor("v", H["id"], "--action", "lock", "--wait", "14", "--snapshot", OUT / "lock-menu-session.png")
    at = until(lambda: told(v), 30, 0.1)
    n, t = len(re.findall(r"^frame", v.text(), re.M)), time.time()
    q = asks()
    shot("lock-menu-screen")
    check(at and any("done" in l for l in at) and locked(2), "Lock, soon after the host started: locked, and answered done", (at, f"{t - t0:.1f} s after the host's start", state()[:400]))
    check(not q and not asks(), "no question of macOS' for it", q or asks())
    time.sleep(8)
    more = len(re.findall(r"^frame", v.text(), re.M)) - n
    v.done(40)
    check("connected;" in v.text() and not re.search(r"ended|closed by|disconnected", v.text()[-300:]), "the session goes on while the Mac is locked", v.text()[-300:])
    note("pictures in the 8 s after it", more)
    through_the_lock("locked from the menu")


def bar(w, phrase, tries=range(-9, 1)):
    """Opens the menu of the session's bar that has this entry; gives the bar's middle, height and number of buttons."""
    dismiss(3)
    w.front()
    b = w.box()
    mid, y = b[0] + 72 + (b[2] - b[0] - 72) / 2, b[1] + (b[3] - b[1] - 720 if b[3] - b[1] > 720 else 28) + 98
    for k in tries:
        click_at(mid + k * 23, y, wait=0.8)
        if w.find(phrase, t=0.5):
            return mid, y, k
        key("esc", 0.3)
    raise RuntimeError(f"no menu with {phrase!r}: {w.words()[:400]}")


@part
def from_the_window():
    if WAY != "insert":
        return
    H["p"], H["id"] = host("host", ORBITDESK_TEST_NO_REBOOT="1")
    quiet_config("visitor", default_password=PW)
    w = Win("visitor")
    w.connect(H["id"])
    bar(w, "Insert Lock", (3, 4, 5, 2))
    shot("lock-insert-menu")
    n = len(H["p"].text())
    w.click_text("Insert Lock", wait=0.3)
    got = locked(15)
    check(got and w.p.alive(), "Insert Lock in the window's menu: locked", H["p"].text()[n:][-400:])
    check(not asks(), "no question of macOS' for it", asks())
    time.sleep(3)
    check(not re.search(r"session.*(ended|closed)|disconnected", (H["p"].text()[n:] + w.p.text()[-300:]), re.I), "the window's session goes on", (H["p"].text()[n:][-300:], w.p.text()[-300:]))
    through_the_lock("locked from the window")


@part
def when_the_session_ends():
    if WAY not in ("end", "killed"):
        return
    H["p"], H["id"] = host("host", ORBITDESK_TEST_NO_REBOOT="1")
    quiet_config("visitor", default_password=PW)
    w = Win("visitor")
    w.connect(H["id"])
    mid, y, k = bar(w, "when the session ends")
    shot("lock-end-menu")
    w.click_text("when the session ends", wait=0.8)
    # The ticked line is bold, which the reader of words misses: only the picture is kept.
    click_at(mid + k * 23, y, wait=0.8)
    shot("lock-end-ticked")
    key("esc", 0.5)
    check(not locked(1), "not locked while the session goes on", state()[:200])
    n, t0 = len(H["p"].text()), time.time()
    if WAY == "end":
        # The keyboard's menu is the third button, so this is how many there are, and the last one ends the session.
        many = 5 - k
        click_at(mid + (many - 1) / 2 * 46, y, wait=1.5)
        shot("lock-end-after")
    else:
        w.p.kill()
    got = locked(30 if WAY == "end" else 150)
    shot(f"lock-{WAY}-screen")
    how = "the visitor closes the session" if WAY == "end" else "the visitor's program is killed"
    check(got, f"Lock the computer when the session ends, {how}: locked", (f"{time.time() - t0:.1f} s", H["p"].text()[n:][-500:]))
    check(not asks(), "no question of macOS' for it", asks())
    if got:
        through_the_lock(how)


@part
def a_mac_that_does_not_lock():
    """A copy whose call for locking does nothing, as where macOS no longer has it."""
    if WAY != "fails":
        return
    d = WORK / "nolock"
    d.mkdir(exist_ok=True)
    (d / "n.c").write_text("""#include <dlfcn.h>
#include <string.h>
static void nothing(void) {}
static void *look(void *h, const char *n) { return !strcmp(n, "SACLockScreenImmediate") ? (void *)nothing : dlsym(h, n); }
__attribute__((used, section("__DATA,__interpose"))) static struct { const void *a, *b; } i[] = {{(void *)look, (void *)dlsym}};
""")
    sh(f"cd {d}; clang -dynamiclib -o n.dylib n.c; rm -rf O.app; cp -R {APPDIR} O.app; codesign -f --deep -s - O.app 2>&1; codesign -dv O.app 2>&1 | grep -i flags")
    quiet_config("host-nolock")
    p = Proc([d / "O.app/Contents/MacOS/orbitdesk", "host"], "host-nolock", env_of("host-nolock", ORBITDESK_TEST_NO_REBOOT="1", DYLD_INSERT_LIBRARIES=str(d / "n.dylib")))
    m = p.wait_for(r"ID: ([\w -]+?)   one-time", 40)
    i = re.sub(r"\s", "", m.group(1)) if m else None
    dismiss(3)
    v = visitor("v", i, "--action", "lock", "--wait", "3", log="v-nolock")
    v.done(40)
    if not check(not locked(1), "this copy doesn't lock the Mac (the check itself works)", state()[:200]):
        return
    check(told(v) and not any("done" in l for l in told(v)), "the visitor is told that it didn't lock", told(v) or v.text()[-300:])
    quiet_config("visitor", default_password=PW)
    w = Win("visitor")
    w.connect(i)
    bar(w, "Insert Lock", (3, 4, 5, 2))
    shot("nolock-menu")
    w.click_text("Insert Lock", wait=4.5)
    shot("nolock-said")
    t = w.words()
    check(re.search(r"lock", t, re.I) and re.search(r"didn|not|n.t", t), "the visitor's window says so", t[:600])
    note("the host's log", p.text()[-400:])


@part
def remote_desktop():
    if WAY != "rdp":
        return
    H["p"], H["id"] = host("host", ORBITDESK_TEST_NO_REBOOT="1")
    quiet_config("visitor", default_password=PW)
    w = Win("visitor")
    went = pathlib.Path("/tmp/rdp-went.txt")

    def rdp(name):
        w.front()
        w.click_text("Home", wait=1.2)
        w.click_text("Enter Remote ID", must=False) or click_at(w.box()[0] + 243, w.box()[1] + 116)
        sh(["osascript", "-e", 'tell application "System Events" to keystroke "a" using command down'], quiet=True)
        type_text(H["id"])
        b = w.box()
        click_at(b[0] + 354, b[1] + 175, wait=1)
        w.click_text("RDP", wait=2)
        if w.find("Password Required", t=4):
            type_text(PW)
            key("return", 4)
        time.sleep(3)
        shot(name)
        return w.words()

    t = rdp("rdp-no-app")
    from PIL import Image
    # Red words on white aren't read as they are: only how dark the blue is counts.
    red = WORK / "red.png"
    image(OUT / "rdp-no-app.png").split()[2].save(red)
    t2 = text_of(red)
    check(re.search(r"127\.0\.0\.1[:.]\s?\d{4,5}", t + t2) and re.search(r"RDP app", t + t2), "no app for it: the window says so, with the address to use", t2[:700])
    shot("rdp-no-app-later")
    check(w.click_text("Settings", must=False) and w.find("Language", t=5) or w.find("General", t=2), "the window goes on working", w.words()[:200])
    a = pathlib.Path("/Applications/RdpTaker.app")
    sh(["osacompile", "-o", str(a), "-e", "on open location u", "-e", f'do shell script "echo " & quoted form of u & " >> {went}"', "-e", "end open location"])
    pb = "/usr/libexec/PlistBuddy"
    for c in ("Add :CFBundleIdentifier string test.rdptaker", "Add :CFBundleURLTypes array", "Add :CFBundleURLTypes:0 dict", "Add :CFBundleURLTypes:0:CFBundleURLName string rdp", "Add :CFBundleURLTypes:0:CFBundleURLSchemes array", "Add :CFBundleURLTypes:0:CFBundleURLSchemes:0 string rdp"):
        sh([pb, "-c", c, str(a / "Contents/Info.plist")], quiet=True)
    sh(f"codesign -f -s - {a} 2>&1; /System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f {a}; sleep 3; open 'rdp://the-check-itself'; sleep 4; cat {went}")
    if not check(went.exists() and "itself" in went.read_text(), "an app for rdp:// is there (the check itself works)", went.exists()):
        return
    forms = {}
    d = WORK / "to.rdp"
    d.write_text("full address:s:127.0.0.1:49999\r\n")
    for n, line in (("open, as Orbitdesk does", "open 'rdp://full%20address=s:127.0.0.1:49999'"), ("open, colons encoded", "open 'rdp://full%20address=s%3A127.0.0.1%3A49999'"), ("open, plain", "open 'rdp://127.0.0.1:49999'"),
                    ("AppleScript's open location", "osascript -e 'open location \"rdp://full%20address=s:127.0.0.1:49999\"'"), ("open, a file", f"open {d}")):
        went.write_text("")
        c, out = sh(line)
        time.sleep(4)
        forms[n] = (c, out.strip()[:160], went.read_text().strip())
    note("which ways reach an app for rdp:// on this macOS", forms)
    check(forms["open, as Orbitdesk does"][2] != "", "the address Orbitdesk gives to open reaches the app", forms["open, as Orbitdesk does"])
    went.unlink()
    t = rdp("rdp-with-app")
    check(went.exists() and re.search(r"127\.0\.0\.1:\d+", went.read_text()), "with an app for it: it opens, with the tunnel's address", went.read_text() if went.exists() else t[:400])
    check("No " not in t[:0] and not re.search(r"no (rdp|remote desktop|app)", t, re.I), "and nothing says that there is none", t[:500])
    w.p.stop()
    # Microsoft's own app, which is what people have.
    sh(f"rm -rf {a}; HOMEBREW_NO_AUTO_UPDATE=1 brew install --cask windows-app 2>&1 | tail -4; ls -d /Applications/Windows*", 400)
    if not list(pathlib.Path("/Applications").glob("Windows App*")):
        return note("Microsoft's app could not be had")
    for n, line in (("url", "open 'rdp://full%20address=s:127.0.0.1:49999'"), ("encoded", "open 'rdp://full%20address=s%3A127.0.0.1%3A49999'"), ("location", "osascript -e 'open location \"rdp://full%20address=s:127.0.0.1:49999\"'"), ("file", f"open {d}")):
        c, out = sh(line)
        time.sleep(14)
        shot(f"rdp-microsoft-{n}")
        note(f"Microsoft's app, {n}", (c, out.strip()[:200], [(x[2], x[3], x[4]) for x in windows() if "Windows" in x[2] or "Desktop" in x[2]]))
        sh("pkill -f 'Windows App'; sleep 3", quiet=True)


if __name__ == "__main__":
    main()

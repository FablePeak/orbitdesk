"""The packages that release.yml made, taken out of its own run (its number is in release-run.txt), as a person meets them: the seal after ditto and hdiutil, macOS' words, the app once the browser's mark is off, the rights it is asked for and under which name, a session into it; and what is left of the rights that were given to 0.1.2."""
import hashlib, urllib.request
import live
from mac import *
from mac_gate import brought, tried, unmarked, says, stop, shown, answered, runs
live.PARTS.clear()

H = {}
TCC = "/Library/Application Support/com.apple.TCC/TCC.db"
ASKERS = ("UserNotificationCenter", "universalAccessAuthWarn", "CoreServicesUIAgent", "SecurityAgent")
typed = lambda: (time.sleep(0.5), (WORK / "typed.txt").read_text() if (WORK / "typed.txt").exists() else "")[1]


def asked_rows():
    """What macOS itself wrote down about the app: the right, for whom, given or not, and the signature it is for."""
    out = []
    for db, su in ((TCC, ["sudo"]), (str(pathlib.Path.home() / TCC.lstrip("/")), [])):
        c, o = sh([*su, "sqlite3", db, "SELECT service, client, client_type, auth_value, hex(csreq) FROM access WHERE client LIKE '%rbitdesk%'"], 20, quiet=True)
        out += [l.split("|") for l in o.strip().splitlines() if l.count("|") == 4]
    return out


def requirement(h):
    """A signature rule as macOS keeps it, in words."""
    f = WORK / "csreq.bin"
    f.write_bytes(bytes.fromhex(h))
    return sh(["csreq", "-r", str(f), "-t"], 20, quiet=True)[1].strip()


def give():
    """The switches in System Settings: what macOS wrote down as asked for is given, for the very signature it wrote it for."""
    for db, su in ((TCC, ["sudo"]), (str(pathlib.Path.home() / TCC.lstrip("/")), [])):
        sh([*su, "sqlite3", db, f"UPDATE access SET auth_value = 2, auth_reason = 4 WHERE client = '{BUNDLE}'"], 20)
    sh("sudo killall tccd; killall tccd", quiet=True)
    time.sleep(2)


def forget():
    sh(["tccutil", "reset", "All", BUNDLE], 20)
    sh(["sudo", "sqlite3", TCC, "DELETE FROM access WHERE client LIKE '%rbitdesk%'"], 20, quiet=True)
    sh("sudo killall tccd; killall tccd", quiet=True)
    time.sleep(2)


def hosting(name, answer=False):
    """The app as a host, started as Finder starts it; macOS' questions stay open unless they are to be answered."""
    if not (WORK / name / "config.json").exists():
        quiet_config(name)
    p = Opened(["host"], name, env_of(name, ORBITDESK_TEST_NO_REBOOT="1"))
    m = p.wait_for(r"ID: ([\w -]+?)   one-time", 30)
    if not m:
        raise RuntimeError(f"no ID: {p.text()[-600:]}")
    if answer:
        dismiss(4)
    return p, re.sub(r"\s", "", m.group(1))


def session(i, name, text, t=3):
    """One session: whether the picture shows this Mac's window, and whether the keys arrive in it."""
    f = OUT / f"release-{name}-seen.png"
    v = visitor("v", i, "--snapshot", f, "--move", "300,300", "--type", text, "--wait", str(t), log=f"v-{name}")
    v.done(50)
    seen = f.exists() and "Typed here" in text_of(f)
    return "connected;" in v.text(), seen, text in typed(), v.text()[-250:]


@part
def begin():
    tools()
    note("this Mac", sh("sw_vers -productVersion", quiet=True)[1].strip())
    note("the run of release.yml", (ROOT / "tools/live/release-run.txt").read_text().strip())
    sh("sudo spctl --global-enable 2>&1")
    c = sh("spctl --status 2>&1", quiet=True)[1].strip()
    check("enabled" in c, "macOS assesses what is opened", c)
    for e in ("zip", "dmg"):
        H[e] = find(f"*-macos-aarch64.{e}", "released")
        note(f"the .{e}", (pathlib.Path(H[e]).name, hashlib.sha256(pathlib.Path(H[e]).read_bytes()).hexdigest()))
    H["version"] = re.search(r"-(\d+\.\d+\.\d+)-", pathlib.Path(H["zip"]).name).group(1)


@part
def as_downloaded():
    """The seal, and what a double click says; then with the mark taken off."""
    for e in ("zip", "dmg"):
        what = f"release.yml's .{e}"
        stop()
        a = brought(H[e])
        if not check(a, f"{what}: it unpacks"):
            continue
        out = sh(f"codesign --verify --deep --strict -vv '{a}' 2>&1", quiet=True)[1]
        check("valid on disk" in out and "satisfies" in out, f"{what}: the seal is whole", out)
        d = sh(f"codesign -dvv '{a}' 2>&1", quiet=True)[1]
        check(f"Identifier={BUNDLE}" in d and re.search(r"Sealed Resources version=2", d), f"{what}: signed as a whole, as {BUNDLE}", d[:700])
        v = sh(["defaults", "read", str(a / "Contents/Info"), "CFBundleShortVersionString"], quiet=True)[1].strip()
        check(v == H["version"], f"{what}: its version", v)
        up, w = tried(f"{what}, as downloaded", f"release-{e}", a)
        check(not up and "damaged" not in w and "Not Opened" in w, f"{what}: macOS doesn't call it damaged, but asks to check it", w[:500])
        answered()
        unmarked(what, f"release-{e}", a)
        H["app"] = a


@part
def what_macos_asks():
    """A first session with no right given: macOS' questions and the name in them."""
    forget()
    server()
    sh(f"clang -fobjc-arc -framework Cocoa {ROOT}/tools/live/typed.m -o {WORK}/typed")
    os.environ["LIVE_APP"] = str(APPDIR / "Contents/MacOS/orbitdesk")
    H["p"], H["id"] = hosting("host")
    time.sleep(3)
    shot("release-asks-1")
    note("macOS' questions when the host starts", says(*ASKERS)[:700])
    p = Proc([WORK / "typed", WORK / "typed.txt"], "typed")
    time.sleep(2)
    note("a session without the rights: connected, the window seen, the keys there", session(H["id"], "without", "no rights yet"))
    f = shot("release-asks-2")
    w = says(*ASKERS)
    note("macOS' questions after a session", w[:900] or text_of(f)[:500])
    names = set(re.findall(r"[“\"]([^”\"]+)[”\"]", w + text_of(f)))
    check("Orbitdesk" in names or "Orbitdesk" in w, "they name Orbitdesk", (sorted(names), w[:300]))
    rows = asked_rows()
    note("what macOS wrote down", [(r[0], r[1], r[2], r[3], requirement(r[4]) if r[4] else None) for r in rows])
    for pane, name in (("Privacy_ScreenCapture", "screen"), ("Privacy_Accessibility", "access")):
        sh("killall 'System Settings'", quiet=True)
        sh(["open", f"x-apple.systempreferences:com.apple.preference.security?{pane}"], quiet=True)
        time.sleep(7)
        f = shot(f"release-settings-{name}")
        t = text_of(f)
        check("Orbitdesk" in t, f"System Settings, {name}: Orbitdesk is in the list under that name", t[-500:])
    sh("killall 'System Settings'", quiet=True)


@part
def a_session():
    """With the rights given, for the signature macOS wrote down."""
    H["p"].stop()
    rows = {r[0] for r in asked_rows() if r[1] == BUNDLE}
    say("asked for so far:", rows)
    give()
    # A right that macOS hadn't asked for yet on this machine is given by name.
    missing = [s for s in ("ScreenCapture", "Accessibility", "PostEvent") if f"kTCCService{s}" not in rows]
    note("rights that macOS hadn't asked for by itself", missing)
    if missing:
        allow(*missing)
    H["p"], H["id"] = hosting("host", answer=True)
    session(H["id"], "first", "warming up")
    dismiss(4)
    for _ in range(3):
        ws = [x for x in windows() if x[2] == "typed" and x[4][2] > 100]
        if ws:
            x, y, w, h = ws[0][4]
            click_at(x + w // 2, y + 12)
            click_at(x + w // 2, y + h // 2)
            break
        time.sleep(2)
    r = session(H["id"], "with", "Plain keys & CAPITALS")
    shot("release-session-truth")
    check(r[0] and r[1] and r[2], "a session into the released app: connected, the picture shows this Mac's window, the keys arrive", r)
    H["p"].stop()


@part
def rights_given_to_the_old_one():
    """0.1.2 with its rights given, then this app in its place: a Mac's rights are for one signature."""
    z = WORK / "orbitdesk-0.1.2-macos-aarch64.zip"
    urllib.request.urlretrieve("https://github.com/FablePeak/orbitdesk/releases/download/v0.1.2/orbitdesk-0.1.2-macos-aarch64.zip", z)
    new = WORK / "new.app"
    sh(["ditto", str(APPDIR), str(new)], 60)
    sh(f"rm -rf {APPDIR}; ditto -x -k {z} /Applications", 60)
    forget()
    p, i = hosting("host")
    session(i, "old-asks", "old one asks")
    p.stop()
    note("what macOS wrote down for 0.1.2", [(r[0], r[1], r[3], requirement(r[4]) if r[4] else None) for r in asked_rows()])
    give()
    p, i = hosting("host", answer=True)
    dismiss(3)
    note("0.1.2 with its rights: connected, the window seen, the keys there", session(i, "old", "typed by the old one"))
    p.stop()
    sh(f"rm -rf {APPDIR}; ditto {new} {APPDIR}", 60)
    p, i = hosting("host")
    r = session(i, "updated", "typed after the update")
    shot("release-after-update")
    note("this version in its place, rights as they were: connected, the window seen, the keys there", r)
    note("and macOS asks", says(*ASKERS)[:700])
    note("what macOS has written down then", [(x[0], x[1], x[3], requirement(x[4]) if x[4] else None) for x in asked_rows()])
    p.stop()


if __name__ == "__main__":
    main()

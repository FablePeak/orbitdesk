"""The packages that release.yml made, taken out of its own run (its number is in release-run.txt), as a person meets them: the seal after ditto and hdiutil, macOS' words, the app once the browser's mark is off, the rights it is asked for and under which name, a session into it; and what is left of the rights that were given to 0.1.2."""
import hashlib, urllib.request
import live
from mac import *
import shutil, zipfile
from admin import *
from mac_gate import brought, tried, unmarked, settings_offer, right_click, saved, into_applications, says, stop, shown, answered, runs
live.PARTS.clear()

H = {}
# x86_64: the one for Intel Macs, on such a Mac.
ARCH = os.environ.get("LIVE_ARCH", "aarch64")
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
    note("the run of release.yml", os.environ.get("LIVE_OF") or (ROOT / "tools/live/release-run.txt").read_text().strip())
    note("the processor", sh("uname -m; sysctl -n machdep.cpu.brand_string", quiet=True)[1].split("\n")[:2])
    sh("sudo spctl --global-enable 2>&1")
    c = sh("spctl --status 2>&1", quiet=True)[1].strip()
    check("enabled" in c, "macOS assesses what is opened", c)
    for e in ("zip", "dmg"):
        H[e] = find(f"*-macos-{ARCH}.{e}", "released")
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
        seen = w + " " + text_of(OUT / f"gate-release-{e}.png")
        check(not up and "damaged" not in seen and re.search(r"Not\s+Opened", seen), f"{what}: macOS doesn't call it damaged, but asks to check it", seen[-400:])
        offered = settings_offer(what, f"release-{e}") if not up else None
        note(f"{what}: System Settings offers Open Anyway", offered)
        if e == "zip" and not up:
            right_click(what, "release-zip", a)
        answered()
        unmarked(what, f"release-{e}", a)
        H["app"] = a


@part
def a_custom_client():
    """Made by the server of the same commit out of the released .zip, with a name that a shell stumbles over; the line in its README.txt run as it stands there."""
    stop()
    srv = server(ORBITDESK_CLIENT_DIR=str(pathlib.Path(H["zip"]).parent))
    a, name = Admin(), "O'Brien's Remote Desk"
    c = a.api("/custom-clients", dict(name="obrien", app_name=name, server=f"ws://{SERVER}", password=PW))
    z = WORK / "obrien-macos.zip"
    z.write_bytes(a.api(f"/custom-clients/{c['id']}/download/macos-{ARCH}", raw=True))
    f = saved(z)
    sh(["open", str(f)])
    app_ = until(lambda: next(f.parent.rglob(f"{name}.app"), None), 40, 1)
    time.sleep(3)
    readme = next(f.parent.rglob("README.txt"), None)
    if not check(app_ and readme, "the client's .zip unpacks to the app and its README.txt", [str(x.relative_to(f.parent)) for x in f.parent.rglob("*")][:8]):
        return
    words = readme.read_text()
    say(words)
    line = next((l.strip() for l in words.splitlines() if l.strip().startswith("xattr")), None)
    check(line and "right-click" not in words and "Open Anyway" not in words, "its README.txt gives the line for Terminal and no way that doesn't work", line)
    to = into_applications(app_)
    up, w = tried("the client as downloaded", "client-downloaded", to)
    check(not up, "the client as downloaded doesn't open (so the line is needed)", w[:400])
    answered()
    # As pasted into Terminal: the Mac's own shell, from the person's home.
    c, out = sh(["zsh", "-c", line], 20)
    check(c == 0 and not out.strip(), "the line runs without a word", (c, out))
    mark = sh(f"find \"{to}\" -exec xattr {{}} + 2>/dev/null | grep quarantine", quiet=True)[1]
    check(not mark.strip(), "and the mark is off everything in the app", mark[:300])
    up, w = tried("the client after its README's line", "client-after", to)
    check(up, "after that line the client opens", w[:400])
    stop()
    cfg = WORK / "obrien-settings"
    cfg.mkdir()
    log = OUT / "obrien.log"
    log.write_text("")
    subprocess.Popen(["open", "-n", "--stdout", str(log), "--stderr", str(log), "--env", f"ORBITDESK_CONFIG_DIR={cfg}", "--env", "RUST_LOG=info", str(to)])
    i = until(lambda: (cfg / "config.json").exists() and json.loads((cfg / "config.json").read_text()).get("last_id"), 30, 1)
    time.sleep(3)
    shot("release-client")
    ws = [x[3] for x in windows() if str(x[1]) in runs()]
    check(i and any(name in x for x in ws), "it has its name and reaches its server", (i, ws, log.read_text()[-300:]))
    stop()
    sh(["rm", "-rf", str(to)])
    srv.kill()
    shutil.rmtree(WORK / "srv", ignore_errors=True)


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


def box_in_front():
    """A box of its own for each session, in front: a click beside a question lands on the wallpaper, and macOS then sweeps every window aside."""
    sh(["defaults", "write", "com.apple.WindowManager", "EnableStandardClickToShowDesktop", "-bool", "false"], 20, quiet=True)
    sh("killall WindowManager; killall typed", quiet=True)
    time.sleep(3)
    (WORK / "typed.txt").unlink(missing_ok=True)
    Proc([WORK / "typed", WORK / "typed.txt"], "typed")
    time.sleep(3)
    sh(["osascript", "-e", 'tell application "System Events" to set frontmost of process "typed" to true'], 20, quiet=True)
    time.sleep(1)
    note("in front before the session", (sh(["osascript", "-e", 'tell application "System Events" to name of first process whose frontmost is true'], 20, quiet=True)[1].strip(), [x[4] for x in windows() if x[2] == "typed"]))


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
    # What macOS asked before the rights were given still stands there and would take the keys.
    sh("killall UserNotificationCenter universalAccessAuthWarn", quiet=True)
    H["p"], H["id"] = hosting("host", answer=True)
    session(H["id"], "first", "warming up")
    dismiss(4)
    shot("release-before-session")
    box_in_front()
    r = session(H["id"], "with", "Plain keys & CAPITALS")
    shot("release-session-truth")
    check(r[0] and r[1] and r[2], "a session into the released app: connected, the picture shows this Mac's window, the keys arrive", r)
    H["p"].stop()


@part
def rights_given_to_the_old_one():
    """0.1.2 with its rights given, then this app in its place: a Mac's rights are for one signature."""
    z = WORK / f"orbitdesk-0.1.2-macos-{ARCH}.zip"
    urllib.request.urlretrieve(f"https://github.com/FablePeak/orbitdesk/releases/download/v0.1.2/orbitdesk-0.1.2-macos-{ARCH}.zip", z)
    new = WORK / "new.app"
    sh(["ditto", str(APPDIR), str(new)], 60)
    sh(f"rm -rf {APPDIR}; ditto -x -k {z} /Applications", 60)
    forget()
    p, i = hosting("host")
    session(i, "old-asks", "old one asks")
    p.stop()
    note("what macOS wrote down for 0.1.2", [(r[0], r[1], r[3], requirement(r[4]) if r[4] else None) for r in asked_rows()])
    give()
    sh("killall UserNotificationCenter universalAccessAuthWarn", quiet=True)
    p, i = hosting("host", answer=True)
    dismiss(3)
    box_in_front()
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

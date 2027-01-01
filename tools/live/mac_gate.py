"""What a person meets who downloads the app for a Mac with a browser and opens it: macOS' own words, whether System Settings offers Open Anyway, and what opens it after all. Our packages as they are and 0.1.2's released ones; the app signed ad hoc as a whole; and the client that our own server makes with an organization's name in it, out of each."""
import shutil, urllib.request, uuid
from mac import *
from admin import *

H = {}
AX = '''
set out to ""
tell application "System Events"
  repeat with p in (every process whose name is in {NAMES})
    repeat with w in windows of p
      set out to out & "[" & (name of p) & "] "
      repeat with e in (entire contents of w)
        try
          set c to (class of e) as text
          if c is "static text" then set out to out & (value of e) & " | "
          if c is "button" then
            set t to ""
            try
              set t to title of e
            end try
            if t is "" or t is missing value then set t to description of e
            set out to out & "<" & t & "> "
          end if
        end try
      end repeat
      set out to out & linefeed
    end repeat
  end repeat
end tell
return out'''
PRESS = '''
tell application "System Events" to tell process "System Settings"
  repeat with e in (entire contents of window 1)
    try
      if (class of e) is button and (title of e is "Open Anyway" or description of e is "Open Anyway" or name of e is "Open Anyway") then
        click e
        return "pressed"
      end if
    end try
  end repeat
end tell
return "not found"'''


def says(*names, t=60):
    """Every word and <button> in the windows of these programs, as macOS gives them."""
    c, out = sh(["osascript", "-e", AX.replace("{NAMES}", "{" + ", ".join(f'"{n}"' for n in names) + "}")], t, quiet=True)
    return re.sub(r"[ \t]+", " ", out).strip()


def runs():
    return subprocess.run(["pgrep", "-f", "Contents/MacOS/orbitdesk"], capture_output=True, text=True).stdout.split()


def stop():
    sh("pkill -f Contents/MacOS/orbitdesk; killall CoreServicesUIAgent; killall 'System Settings'", quiet=True)
    time.sleep(1.5)


def saved(f):
    """A copy as a browser leaves it in Downloads, with its mark."""
    d = WORK / f"down-{uuid.uuid4().hex[:6]}"
    d.mkdir()
    t = d / pathlib.Path(f).name
    shutil.copy(f, t)
    sh(["xattr", "-w", "com.apple.quarantine", f"0083;{int(time.time()):x};Safari;{uuid.uuid4()}", str(t)])
    return t


def into_applications(src):
    to = pathlib.Path("/Applications") / src.name
    sh(f"rm -rf '{to}'")
    c, out = sh(["osascript", "-e", f'tell application "Finder" to duplicate POSIX file "{src}" to POSIX file "/Applications" with replacing'], 90, quiet=True)
    if not to.exists():
        note("Finder didn't copy it, so it was copied without Finder", out[-200:])
        sh(["cp", "-pR", str(src), str(to)], 60)
    return to


def brought(f):
    """Unpacked and put into Applications as a person does it."""
    f = saved(f)
    if f.suffix == ".dmg":
        before = set(pathlib.Path("/Volumes").iterdir())
        sh(["open", str(f)])
        v = until(lambda: next((x for x in set(pathlib.Path("/Volumes").iterdir()) - before if next(x.glob("*.app"), None)), None), 40, 1)
        if not v:
            note("the .dmg doesn't open; macOS says", says("CoreServicesUIAgent", "DiskImageMounter", "UserNotificationCenter"))
            shot("gate-dmg")
            return None
        time.sleep(2)
        to = into_applications(next(v.glob("*.app")))
        sh(["hdiutil", "detach", "-force", str(v)], 60, quiet=True)
        return to
    sh(["open", str(f)])
    a = until(lambda: next(f.parent.glob("*.app"), None), 40, 1)
    time.sleep(3)
    if not a:
        note("Archive Utility didn't unpack it, ditto does", "")
        sh(["ditto", "-x", "-k", str(f), str(f.parent)], 60)
        a = next(f.parent.glob("*.app"))
    return into_applications(a)


def tried(what, name, app_, t=12):
    """Opened by a double click: whether it runs, and macOS' words when it doesn't."""
    sh(["open", str(app_)], 30, quiet=True)
    time.sleep(t)
    up = bool(runs())
    w = says("CoreServicesUIAgent", "UserNotificationCenter", "SecurityAgent")
    shot(f"gate-{name}")
    note(f"{what}: it runs, and macOS says", (up, w[:900]))
    return up, w


def settings_offer(what, name):
    """System Settings, Privacy & Security: what it says of a blocked program, and where its button leads, up to the password."""
    sh("killall CoreServicesUIAgent", quiet=True)
    sh(["open", "x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension?Security"], quiet=True)
    time.sleep(7)
    w = says("System Settings")
    shot(f"gate-{name}-settings")
    line = next((x.strip() for x in re.split(r"[|\n]", w) if "blocked" in x or "was prevented" in x), None)
    there = "Open Anyway" in w
    note(f"{what}: System Settings offers Open Anyway", (there, line, "" if there else w[-500:]))
    if there:
        say(sh(["osascript", "-e", PRESS], 60, quiet=True)[1])
        time.sleep(4)
        shot(f"gate-{name}-anyway")
        note(f"{what}: Open Anyway pressed, then macOS asks", "nothing: it runs" if runs() else says("CoreServicesUIAgent", "SecurityAgent", "UserNotificationCenter")[:600])
    sh("killall 'System Settings' SecurityAgent", quiet=True)
    return there


def measured(what, name, f):
    stop()
    a = brought(f)
    if not a:
        return None
    mark = sh(["xattr", "-p", "com.apple.quarantine", str(a)], quiet=True)[1].strip()
    check(re.match(r"[0-9a-f]{4};", mark), f"{what}: it carries the browser's mark (the check itself works)", mark)
    note(f"{what}: codesign and spctl say", sh(f"codesign --verify --deep --strict -vv '{a}' 2>&1 | head -4; codesign -dv '{a}' 2>&1 | grep -E 'flags|Signature|Sealed|Identifier'; spctl -a -vv '{a}' 2>&1 | head -4", quiet=True)[1])
    up, w = tried(what, name, a)
    if not up:
        settings_offer(what, name)
    stop()
    return a


def unmarked(what, name, a):
    """What a person can do in Terminal."""
    sh(["xattr", "-dr", "com.apple.quarantine", str(a)])
    up, w = tried(f"{what}, after `xattr -dr com.apple.quarantine`", f"{name}-unmarked", a)
    check(up, f"{what}: after `xattr -dr com.apple.quarantine` it opens", w[:400])
    stop()


@part
def begin():
    tools()
    note("this Mac", sh("sw_vers -productVersion", quiet=True)[1].strip())
    was = sh("spctl --status 2>&1", quiet=True)[1].strip()
    sh("sudo spctl --global-enable 2>&1")
    now = sh("spctl --status 2>&1", quiet=True)[1].strip()
    note("whether macOS assesses what is opened: as the machine came, and now", (was, now))
    check("enabled" in now, "the assessment is switched on", now)
    H["zip"], H["dmg"] = find("*-macos-aarch64.zip"), find("*-macos-aarch64.dmg")
    for e in ("zip", "dmg"):
        H[f"old-{e}"] = WORK / f"orbitdesk-0.1.2-macos-aarch64.{e}"
        urllib.request.urlretrieve(f"https://github.com/FablePeak/orbitdesk/releases/download/v0.1.2/orbitdesk-0.1.2-macos-aarch64.{e}", H[f"old-{e}"])
    d = WORK / "whole"
    sh(["ditto", "-x", "-k", H["zip"], str(d)], 60)
    say(sh(f"codesign --force --deep --sign - '{d}/Orbitdesk.app' 2>&1; ls {d}/Orbitdesk.app/Contents")[1])
    (WORK / "clients-b").mkdir()
    H["zip-b"] = WORK / "clients-b" / pathlib.Path(H["zip"]).name
    sh(["ditto", "-c", "-k", "--keepParent", f"{d}/Orbitdesk.app", str(H["zip-b"])], 60)
    (WORK / "img").mkdir()
    sh(f"mv '{d}/Orbitdesk.app' {WORK}/img/; ln -s /Applications {WORK}/img/Applications; hdiutil create -volname 'Orbitdesk signed' -srcfolder {WORK}/img -ov -format UDZO {WORK}/signed.dmg", 120)
    H["dmg-b"] = WORK / "signed.dmg"


@part
def as_they_are():
    for what, name, f in (("a) the .zip as it is now", "a-zip", H["zip"]), ("a) the .dmg as it is now", "a-dmg", H["dmg"])):
        a = measured(what, name, f)
        if a and name == "a-zip":
            unmarked(what, name, a)


@part
def signed_as_a_whole():
    for what, name, f in (("b) the .zip, signed ad hoc as a whole", "b-zip", H["zip-b"]), ("b) the .dmg, signed ad hoc as a whole", "b-dmg", H["dmg-b"])):
        a = measured(what, name, f)
        if a and name == "b-zip":
            unmarked(what, name, a)


def client(what, name, folder):
    """A custom client, from a server whose release files are in this folder."""
    stop()
    if H.get("srv"):
        H["srv"].kill()
        shutil.rmtree(WORK / "srv", ignore_errors=True)
    H["srv"] = server(ORBITDESK_CLIENT_DIR=str(folder))
    a = Admin()
    c = a.api("/custom-clients", dict(name=name, app_name="Acme Remote", server=f"ws://{SERVER}", password=PW))
    z = WORK / f"{name}-acme-remote-macos.zip"
    z.write_bytes(a.api(f"/custom-clients/{c['id']}/download/macos-aarch64", raw=True))
    p = measured(what, name, z)
    if not p:
        return
    check((p / "Contents/Resources/orbitdesk.cfg").exists(), f"{what}: the settings are in it")
    note(f"{what}: signed again on the Mac", sh(f"codesign --force --deep --sign - '{p}' 2>&1", quiet=True)[1])
    up, w = tried(f"{what}, still marked, signed again on the Mac", f"{name}-signed", p)
    if not up:
        settings_offer(f"{what}, signed again", f"{name}-signed")
    stop()
    # And without signing it again.
    p = brought(z)
    unmarked(what, name, p)
    cfg = WORK / f"{name}-settings"
    cfg.mkdir()
    log = OUT / f"{name}.log"
    log.write_text("")
    subprocess.Popen(["open", "-n", "--stdout", str(log), "--stderr", str(log), "--env", f"ORBITDESK_CONFIG_DIR={cfg}", "--env", "RUST_LOG=info", str(p)])
    i = until(lambda: (cfg / "config.json").exists() and json.loads((cfg / "config.json").read_text()).get("last_id"), 30, 1)
    time.sleep(3)
    shot(f"gate-{name}-client")
    ws = [x[3] for x in windows() if str(x[1]) in runs()]
    check(i and any("Acme Remote" in x for x in ws), f"{what}: once open it has the organization's name and reaches its server", (i, ws, log.read_text()[-300:]))
    stop()


@part
def an_organizations_client():
    client("c) a custom client made from a)", "c-a", pathlib.Path(H["zip"]).parent)


@part
def an_organizations_client_signed():
    client("c) a custom client made from b)", "c-b", WORK / "clients-b")


@part
def released():
    for what, name, f in (("0.1.2's .zip", "old-zip", H["old-zip"]), ("0.1.2's .dmg", "old-dmg", H["old-dmg"])):
        measured(what, name, f)
    stop()


if __name__ == "__main__":
    main()

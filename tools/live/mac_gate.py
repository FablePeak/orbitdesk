"""What a person meets who downloads the app for a Mac with a browser and opens it: macOS' own words, whether System Settings offers Open Anyway, and what opens it after all. Our packages as they are and 0.1.2's released ones; the app signed ad hoc as a whole; and the client that our own server makes with an organization's name in it, out of each."""
import shutil, urllib.request, uuid
from mac import *
from admin import *

H = {}
# Where System Settings and the right-click are looked at too: a minute or two each.
LONG = ("a-zip", "b-zip", "b-dmg")
AX = '''
set out to ""
tell application "System Events"
  repeat with n in {NAMES}
    set n to n as text
    if exists process n then
      tell process n
        repeat with w in windows
          set out to out & "[" & n & "] "
          repeat with e in (entire contents of w)
            try
              set c to (class of e) as text
              if c is "static text" then set out to out & (value of e) & " | "
              if c is "button" then
                set t to ""
                try
                  set t to (title of e) as text
                end try
                if t is "" or t is "missing value" then set t to (description of e) as text
                set out to out & "<" & t & "> "
              end if
            end try
          end repeat
          set out to out & linefeed
        end repeat
      end tell
    end if
  end repeat
end tell
return out'''
PRESS = '''
tell application "System Events"
  if not (exists process "{WHO}") then return "no such program"
  tell process "{WHO}"
    repeat with w in windows
      repeat with e in (entire contents of w)
        try
          if (class of e) is button then
            set t to ""
            try
              set t to (title of e) as text
            end try
            if t is "" or t is "missing value" then set t to (description of e) as text
            if t is in {WHAT} then
              click e
              return "pressed " & t
            end if
          end if
        end try
      end repeat
    end repeat
  end tell
end tell
return "not found"'''


def listed(names):
    return "{" + ", ".join(f'"{n}"' for n in names) + "}"


def press(who, *what, t=90):
    return sh(["osascript", "-e", PRESS.replace("{WHO}", who).replace("{WHAT}", listed(what))], t, quiet=True)[1].strip()


def says(*names, t=60):
    """Every word and <button> in the windows of these programs, as macOS gives them."""
    c, out = sh(["osascript", "-e", AX.replace("{NAMES}", listed(names))], t, quiet=True)
    return re.sub(r"[ \t]+", " ", out).strip()


def runs():
    return subprocess.run(["pgrep", "-f", "Contents/MacOS/orbitdesk"], capture_output=True, text=True).stdout.split()


def shown():
    """Whether its window is there. A refused program is there as well while macOS asks, held back before its first step."""
    mine = runs()
    return [w[3] for w in windows() if str(w[1]) in mine and w[4][2] > 400 and w[4][3] > 300]


def answered():
    """macOS' questions closed, each with the button that changes nothing."""
    for _ in range(8):
        if not any(w[2] in ("CoreServicesUIAgent", "UserNotificationCenter") and w[4][2] > 150 for w in windows()):
            return True
        said = press("CoreServicesUIAgent", "Done", "Cancel", "OK")
        if "pressed" not in said:
            f = shot("look")
            q = where(f, "Done") or where(f, "Cancel")
            if not q:
                return False
            click_at(*q)
        time.sleep(1)


def stop():
    answered()
    sh("pkill -f Contents/MacOS/orbitdesk; killall 'System Settings'; osascript -e 'tell application \"Finder\" to close windows'", quiet=True)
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
    up = bool(shown())
    f = shot(f"gate-{name}")
    w = says("CoreServicesUIAgent", "UserNotificationCenter", "SecurityAgent") or ("" if up else "read off the picture: " + text_of(f)[:500])
    note(f"{what}: it opens, and macOS says", (up, w[:900]))
    return up, w


def settings_offer(what, name):
    """System Settings, Privacy & Security: what it says of a blocked program, and where its button leads, up to the password, which is nobody's but the person's."""
    answered()
    sh(["open", "x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension?Security"], quiet=True)
    time.sleep(8)
    f = shot(f"gate-{name}-settings")
    w = says("System Settings", t=120)
    t = text_of(f)
    there = "Open Anyway" in w or bool(re.search(r"Open\s*Anyway", t))
    line = next((x.strip() for x in re.split(r"[|\n]", w) if "blocked" in x or "was prevented" in x), None)
    note(f"{what}: System Settings offers Open Anyway", (there, line, "" if there else (w[-300:], t[-300:])))
    if there:
        # Settings' own button isn't in what it tells scripts: the mouse, then.
        q = where(f, "Open Anyway") or where(f, "Anyway")
        say("the button is at", q)
        if q:
            click_at(*q)
        else:
            say(press("System Settings", "Open Anyway", t=120))
        for n in (1, 2, 3):
            time.sleep(4)
            g = shot(f"gate-{name}-anyway-{n}")
            if shown():
                note(f"{what}: Open Anyway pressed: it opens", n)
                break
            w = says("CoreServicesUIAgent", "SecurityAgent", "UserNotificationCenter", "coreauthd", "LocalAuthenticationRemoteService")
            on_top = sorted({x[2] for x in windows() if x[5] > 0 and x[4][2] > 150 and x[4][3] > 100})
            note(f"{what}: Open Anyway pressed, step {n}: macOS says", (w[:600], on_top, text_of(g)[:500]))
            if "password" in (w + text_of(g)).lower():
                note(f"{what}: it asks for the password; this check goes no further", n)
                c = where(g, "Cancel")
                if c:
                    click_at(*c)
                    time.sleep(2)
                # Its list of saved passwords may lie over Cancel: Escape closes the list, then the question.
                for _ in range(4):
                    if not any(x[2] == "coreautha" and x[4][2] > 100 for x in windows()):
                        break
                    sh(["osascript", "-e", 'tell application "System Events" to key code 53'], 20, quiet=True)
                    time.sleep(1.5)
                note(f"{what}: the question for the password is closed again", not any(x[2] == "coreautha" and x[4][2] > 100 for x in windows()))
                break
            if "pressed" not in press("CoreServicesUIAgent", "Open Anyway"):
                q = next((x for x in (where(g, "Open Anyway", i) for i in range(3)) if x and x != q), None)
                if not q:
                    break
                click_at(*q)
    sh("killall 'System Settings' SecurityAgent", quiet=True)
    return there


def right_click(what, name, app_):
    """A right-click on its icon and Open, which opened such a program on older systems."""
    answered()
    d = pathlib.Path.home() / "Desktop" / app_.name
    sh(f"rm -rf '{d}'; ditto '{app_}' '{d}'")
    say("its mark:", sh(["xattr", "-p", "com.apple.quarantine", str(d)], quiet=True)[1].strip())
    time.sleep(3)
    c, at = sh(["osascript", "-e", f'tell application "Finder" to get desktop position of item "{app_.name}" of desktop'], quiet=True)
    n = [int(x) for x in re.findall(r"-?\d+", at)[:2]]
    if c != 0 or len(n) < 2:
        return note(f"{what}: its icon isn't found on the desktop", at[:200])
    click_at(*n, wait=1.5, right=True)
    f = shot(f"gate-{name}-right-click")
    q = where(f, "Open")
    if not q:
        sh(["cliclick", "kp:esc"], quiet=True)
        return note(f"{what}: no menu with Open", text_of(f)[:300])
    click_at(*q)
    time.sleep(10)
    f = shot(f"gate-{name}-right-click-open")
    note(f"{what}: right-click, Open: it opens, and macOS says", (bool(shown()), says("CoreServicesUIAgent", "UserNotificationCenter", "SecurityAgent")[:600] or text_of(f)[:400]))
    stop()
    sh(f"rm -rf '{d}'")


def measured(what, name, f):
    stop()
    a = brought(f)
    if not a:
        return None
    mark = sh(["xattr", "-p", "com.apple.quarantine", str(a)], quiet=True)[1].strip()
    check(re.match(r"[0-9a-f]{4};", mark), f"{what}: it carries the browser's mark (the check itself works)", mark)
    note(f"{what}: codesign says", sh(f"codesign --verify --deep --strict -vv '{a}' 2>&1 | head -4", quiet=True)[1])
    note(f"{what}: spctl says", sh(f"spctl -a -vv '{a}' 2>&1 | head -4", quiet=True)[1])
    up, w = tried(what, name, a)
    if not up and name in LONG:
        settings_offer(what, name)
        right_click(what, name, a)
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
    tried(f"{what}, still marked, signed again on the Mac", f"{name}-signed", p)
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

"""Row 107, the way every user of 0.1.2 takes: the released 0.1.2 updates itself to the next release. `me` or `everyone`: how it is installed.
After each: which program runs, as whom, in a window or the tray, and whether the settings, the ID and the password are as before."""
import win_update as U
from win_update import *
from win_update import S

PARTS[:] = [U.begin]
SCOPE = next((a for a in sys.argv[1:] if a in ("me", "everyone")), "me")
sys.argv = [a for a in sys.argv if a not in ("me", "everyone")]
EXE = MINE if SCOPE == "me" else ALL
FLAG = "/CURRENTUSER" if SCOPE == "me" else "/ALLUSERS"
POLICY = r"HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System"
PEER = {"alias": "Máy kế toán", "hostname": "accounts-pc", "username": "someone", "os": "windows", "favorite": True, "last": 1798700000, "macs": ["02:11:22:33:44:55"], "lan_ip": "192.0.2.7", "tags": ["office"]}
VITAL = ("uuid", "secret", "keypair", "salt", "permanent", "last_id", "server", "theme", "language", "check_updates", "auto_update", "lan_discovery", "direct_access")


def elevated(pid):
    h = k.OpenProcess(0x1000, False, pid)
    t = W.HANDLE()
    if not C.windll.advapi32.OpenProcessToken(W.HANDLE(h), 8, C.byref(t)):
        return None
    v, n = W.DWORD(), W.DWORD()
    C.windll.advapi32.GetTokenInformation(t, 20, C.byref(v), 4, C.byref(n))
    return bool(v.value)


def now():
    """Every copy of the program: [pid, path, command line, owner, elevated, session, the size of its window or None]."""
    out = ps("Get-CimInstance Win32_Process -Filter \"Name='orbitdesk.exe'\" | % { $o = Invoke-CimMethod -InputObject $_ -MethodName GetOwner; \"$($_.ProcessId)|$($_.ExecutablePath)|$($_.CommandLine)|$($o.User)|$($_.SessionId)\" }", quiet=True)[1]
    r = []
    for l in out.splitlines():
        if l.count("|") >= 4:
            pid, path, cmd, who, ses = l.split("|")[:5]
            win = next((w[4][2:] for w in windows(int(pid)) if w[3].startswith("Orbitdesk") and w[4][2] > 400), None)
            r.append([int(pid), path, cmd, who, elevated(int(pid)), ses, win])
    return r


def person(exe):
    """Opens the program as the person at the computer does: without administrator rights."""
    bat = WORK / "person.cmd"
    bat.write_text(f"@echo off\r\nset SSL_CERT_FILE={CERT}\r\nset ORBITDESK_CONFIG_DIR=\r\nset ORBITDESK_SERVER=ws://{SERVER}\r\nset RUST_LOG=info\r\nstart \"\" \"{exe}\"\r\n")
    sh(f'schtasks /create /tn live-person /tr "\\"{bat}\\"" /sc once /st 00:00 /rl limited /it /f', quiet=True)
    sh("schtasks /run /tn live-person", quiet=True)
    return until(lambda: next((p[0] for p in now() if p[1].lower() == str(exe).lower() and "--service" not in p[2] and "service run" not in p[2]), None), 30, 0.5)


def window(pid, t=25):
    return until(lambda: next((w for w in windows(pid) if w[3].startswith("Orbitdesk") and w[4][2] > 400), None), t, 0.2)


def settings_now():
    return json.loads((SETTINGS / "config.json").read_text(encoding="utf-8"))


def clean():
    stop_all()
    sh("taskkill /F /IM consent.exe", quiet=True)
    for e in (MINE, ALL):
        if (e.parent / "uninstall.exe").exists():
            sh([e.parent / "uninstall.exe", "/S"], quiet=True)
            until(lambda: not (e.parent / "uninstall.exe").exists(), 15, 0.5)
    stop_all()
    for d in pathlib.Path(tempfile.gettempdir()).glob("orbitdesk-update-*"):
        shutil.rmtree(d, ignore_errors=True)


def have_012(auto, *more):
    """The released 0.1.2, set up and used by a person: a password, a theme, a language, a saved computer."""
    clean()
    c = setup(S["released"], FLAG, "/NORUN", *more)
    sh([EXE, "set-password", PW], env=env(), quiet=True)
    s = settings_now()
    s.update(server=f"ws://{SERVER}", lan_discovery=False, direct_access=False, language="vi", theme="dark", check_updates=False, auto_update=False)
    s.setdefault("peers", {})["123456789"] = PEER
    (SETTINGS / "config.json").write_text(json.dumps(s), encoding="utf-8")
    # Used once before, so that it has its ID and has written its settings itself.
    person(EXE)
    i = until(lambda: settings_now().get("last_id"), 40, 0.5)
    time.sleep(1)
    if not S.get("control"):
        S["control"] = True
        r = reachable(i)
        check(r[0], f"{SCOPE}: 0.1.2 is reachable with its ID and password before all this (the check itself works)", r[1])
        note("0.1.2 before", [p[1:] for p in now()])
        shot("upd012-before")
    stop_all()
    s = settings_now()
    s.update(check_updates=True, auto_update=auto)
    (SETTINGS / "config.json").write_text(json.dumps(s), encoding="utf-8")
    assert c == 0 and version(EXE) == "0.1.2", ("0.1.2 isn't installed", c, version(EXE))


def reachable(i):
    """A visitor with the same ID and the same password."""
    v = visitor("vis", i, "--wait", "1", "--snapshot", OUT / "reach.png", log="vis-reach")
    v.done(40)
    return "connected;" in v.text(), v.text()[-250:]


def same(c0, what):
    c = settings_now()
    off = {x: (c0[x], c.get(x)) for x in VITAL if x in c0 and c.get(x) != c0[x]}
    p0, p = c0["peers"].get("123456789", {}), (c.get("peers") or {}).get("123456789", {})
    off.update({f"peer.{x}": (v, p.get(x)) for x, v in p0.items() if x != "view" and p.get(x) != v})
    hide = lambda k_: "(differs)" if k_ in ("secret", "keypair", "salt", "permanent") else off[k_]
    check(not off, f"{what}: the settings, the ID, the password and the saved computer are as before", {x: hide(x) for x in off} or sorted(x for x in VITAL if x in c0))
    note(f"{what}: other settings that are gone or changed", sorted(x for x in c0 if c.get(x) != c0[x] and x not in VITAL and x != "peers"))


def after(what, c0, old, expect, tray=False, t=90):
    """What runs once everything is over."""
    i = c0.get("last_id")
    if expect == NEXT:
        check(until(lambda: version(EXE) == NEXT, t, 1), f"{what}: the new version is in place", version(EXE))
    mine = lambda: [p for p in now() if p[1].lower() == str(EXE).lower() and "service run" not in p[2] and "--service" not in p[2] and p[0] != (old if expect == NEXT else -1)]
    back = until(mine, 40, 1)
    time.sleep(6)
    shot("upd012-" + re.sub(r"[^a-z]+", "-", what.lower()).strip("-"))
    runs = mine()
    note(f"{what}: what runs", [(p[1:]) for p in now()])
    ok = check(runs, f"{what}: the program runs afterwards", f"version {version(EXE)}" if runs else f"nothing of the person's runs 40 s later; on the disk: {version(EXE)}")
    if runs:
        check(len(runs) == 1 and runs[0][3].lower() == os.environ["USERNAME"].lower() and runs[0][4] is False, f"{what}: once, as the person, without administrator rights", runs)
        note(f"{what}: window or tray", f"window {runs[0][6]}" if runs[0][6] else "no window: the tray" + (" (it was in the tray before)" if tray else " (it had a window before)"))
    same(c0, what)
    r = reachable(i)
    check(r[0], f"{what}: reachable with the same ID and password, without anyone at the computer", r[1])
    if not ok:
        pid = person(EXE)
        window(pid or 0)
        time.sleep(3)
        r = reachable(i)
        check(r[0] and settings_now().get("last_id") == i, f"{what}: opened by hand, it has the same ID and password", r[1])
        shot("upd012-by-hand-" + re.sub(r"[^a-z]+", "-", what.lower()).strip("-"))


def press(pid):
    """The Update button of 0.1.2's banner: at the right end, in the line that names the version."""
    w = window(pid)
    u.SetWindowPos(w[0], None, 40, 40, 0, 0, 0x5)
    send(key_event(0x87), key_event(0x87, flags=2))
    u.SetForegroundWindow(w[0])
    time.sleep(1)
    r = W.RECT()
    u.GetWindowRect(w[0], C.byref(r))
    a = until(lambda: where(shot("look"), NEXT, box=(r.left, r.top, r.right, r.bottom)), 25, 1)
    if not check(a, "0.1.2 says that there is a newer version", text_of(shot("look"), box=(r.left, r.top, r.right, r.bottom))[:300] if not a else ""):
        return False
    click_at(r.right - 66, a[1], wait=0.4)
    return True


def to_tray(pid):
    w = window(pid)
    if w:
        u.PostMessageW(w[0], 0x10, 0, 0)
    gone = until(lambda: not window(pid, 0.1), 8, 0.3)
    return gone and pid in [p[0] for p in now()]


@part
def whose():
    """How rights work on this machine."""
    note("EnableLUA", ps(f"(Get-ItemProperty '{POLICY}').EnableLUA", quiet=True)[1].strip())
    # A question of Windows for administrator rights is answered with yes, unless a check says otherwise.
    ps(f"Set-ItemProperty '{POLICY}' ConsentPromptBehaviorAdmin 0; Set-ItemProperty '{POLICY}' PromptOnSecureDesktop 0", quiet=True)
    # A program that Windows starts with administrator rights has none of this script's surroundings.
    sh(f'certutil -addstore Root "{CERT}"', quiet=True)


@part
def by_itself():
    S["mode"] = "newer"
    have_012(True)
    pid = person(EXE)
    window(pid)
    c0 = settings_now()
    after(f"{SCOPE}, by itself", c0, pid, NEXT)


@part
def by_itself_in_the_tray():
    """The window is closed while it asks whether there is a newer version."""
    S["mode"] = "newer"
    have_012(True)
    S["wait"] = 12
    pid = person(EXE)
    window(pid)
    time.sleep(3)
    c0 = settings_now()
    ok = to_tray(pid)
    S["wait"] = 0
    check(ok, f"{SCOPE}, in the tray: closing the window leaves 0.1.2 running there")
    after(f"{SCOPE}, by itself from the tray", c0, pid, NEXT, tray=True)


@part
def by_pressing_update():
    S["mode"] = "newer"
    have_012(False)
    pid = person(EXE)
    window(pid)
    time.sleep(5)
    c0 = settings_now()
    if press(pid):
        shot(f"upd012-pressed-{SCOPE}")
        after(f"{SCOPE}, Update pressed", c0, pid, NEXT)


@part
def pressed_then_to_the_tray():
    S["mode"] = "newer"
    have_012(False)
    pid = person(EXE)
    window(pid)
    time.sleep(5)
    c0 = settings_now()
    S["slow"] = 8
    if press(pid):
        note("in the tray while it downloads", to_tray(pid))
        S["slow"] = 0
        after(f"{SCOPE}, Update pressed, then the window closed", c0, pid, NEXT, tray=True)
    S["slow"] = 0


@part
def damaged_file():
    S["mode"] = "damaged"
    have_012(False)
    pid = person(EXE)
    window(pid)
    time.sleep(5)
    c0 = settings_now()
    if press(pid):
        time.sleep(6)
        shot(f"upd012-damaged-said-{SCOPE}")
        note("what it says about a damaged file", text_of(shot("look"))[:500])
        after(f"{SCOPE}, a damaged file", c0, pid, "0.1.2")
        check(version(EXE) == "0.1.2", f"{SCOPE}, a damaged file: the old version stays", version(EXE))


def held(path):
    """A file that another program holds open, as a virus scanner does: it can be read but not written."""
    k.CreateFileW.restype = C.c_void_p
    return k.CreateFileW(str(path), 0x80000000, 1, None, 3, 0, None)


@part
def failed_installation():
    """The installer can't replace the program, or one of the files beside it."""
    for f, what in (("orbitdesk.exe", "the program can't be replaced"), ("uninstall.exe", "a file beside the program can't be replaced")):
        S["mode"] = "newer"
        have_012(False)
        h = held(EXE.parent / f)
        pid = person(EXE)
        window(pid)
        time.sleep(5)
        c0 = settings_now()
        if press(pid):
            time.sleep(14)
            until(lambda: "setup.exe" not in sh("tasklist", quiet=True)[1], 30, 1)
            after(f"{SCOPE}, failed: {what}", c0, pid, "0.1.2")
        k.CloseHandle(C.c_void_p(h))


if SCOPE == "everyone":

    @part
    def refused():
        """Windows asks for administrator rights and the person says no."""
        S["mode"] = "newer"
        have_012(False)
        ps(f"Set-ItemProperty '{POLICY}' ConsentPromptBehaviorAdmin 5", quiet=True)
        pid = person(EXE)
        window(pid)
        time.sleep(5)
        c0 = settings_now()
        if press(pid):
            asked = until(lambda: "consent.exe" in sh("tasklist", quiet=True)[1], 25, 0.5)
            check(asked, "everyone: Windows asks for administrator rights")
            shot("upd012-asked")
            sh("taskkill /F /IM consent.exe", quiet=True)
            time.sleep(4)
            shot("upd012-refused-said")
            after("everyone, administrator rights refused", c0, pid, "0.1.2")
        ps(f"Set-ItemProperty '{POLICY}' ConsentPromptBehaviorAdmin 0", quiet=True)

    @part
    def with_the_service():
        for auto in (True, False):
            what = "everyone with the service, " + ("by itself" if auto else "Update pressed")
            S["mode"] = "newer"
            have_012(auto, "/SERVICE")
            note(f"{what}: the service before", sh("sc query Orbitdesk", quiet=True)[1][-200:])
            pid = person(EXE)
            window(pid)
            time.sleep(0 if auto else 5)
            c0 = settings_now()
            if auto or press(pid):
                after(what, c0, pid, NEXT)
                s = sh("sc query Orbitdesk", quiet=True)[1]
                check("RUNNING" in s and any("service run" in p[2] for p in now()), f"{what}: the service runs again", s[-200:])


@part
def end_():
    clean()
    U.end()


if __name__ == "__main__":
    main()

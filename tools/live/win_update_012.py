"""Row 107, the way every user of 0.1.2 takes: the released 0.1.2 updates itself to the next release. `me` or `everyone`: how it is installed.
After each: which program runs, as whom, in a window or the tray, and whether the settings, the ID and the password are as before."""
import secrets
import win_update as U
from win_update import *
from win_update import S

PARTS[:] = [U.begin]
SCOPE = next((a for a in sys.argv[1:] if a in ("me", "everyone")), "me")
sys.argv = [a for a in sys.argv if a not in ("me", "everyone")]
# A person of this throwaway machine, gone with it: an administrator as most people are at home, whose programs have no administrator rights until Windows is asked.
WHO, WPW = "liveperson", "Lp-" + secrets.token_hex(8) + "!"
HOME = pathlib.Path("C:/Users") / WHO
PUB = pathlib.Path("C:/live-pub")
SETTINGS = HOME / "AppData" / "Roaming" / "orbitdesk"
MINE = HOME / "AppData" / "Local" / "Programs" / "Orbitdesk" / "orbitdesk.exe"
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


class STARTUP(C.Structure):
    _fields_ = [("cb", W.DWORD), ("r", W.LPWSTR), ("desk", W.LPWSTR), ("title", W.LPWSTR)] + [(f"n{i}", W.DWORD) for i in range(8)] + [("show", W.WORD), ("r2", W.WORD), ("r3", C.c_void_p), ("i", W.HANDLE), ("o", W.HANDLE), ("e", W.HANDLE)]


class PROC(C.Structure):
    _fields_ = [("p", W.HANDLE), ("t", W.HANDLE), ("pid", W.DWORD), ("tid", W.DWORD)]


def as_person(line, wait=0):
    """A command of the person's, in their own surroundings, in front of this screen."""
    bat = PUB / f"run-{secrets.token_hex(4)}.cmd"
    bat.write_text(f"@echo off\r\ncd /d %USERPROFILE%\r\n{'' if U.PUBLIC else f'set SSL_CERT_FILE={PUB}/ca.pem'}\r\nset ORBITDESK_SERVER=ws://{SERVER}\r\nset RUST_LOG=info\r\n{line}\r\n")
    si, pi = STARTUP(), PROC()
    si.cb, si.n7, si.show = C.sizeof(si), 1, 0
    if not adv.CreateProcessWithLogonW(WHO, ".", WPW, 1, None, C.create_unicode_buffer(f'cmd.exe /c "{bat}"'), 0x08000000, None, "C:\\", C.byref(si), C.byref(pi)):
        raise RuntimeError(f"the person can't start anything: {C.get_last_error()}")
    if wait:
        k.WaitForSingleObject(W.HANDLE(pi.p), int(wait * 1000))
        c = W.DWORD()
        k.GetExitCodeProcess(W.HANDLE(pi.p), C.byref(c))
        return c.value


def person(exe):
    """Opens the program as the person at the computer does: without administrator rights."""
    as_person(f'start "" "{exe}"')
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
            if e == MINE:
                as_person(f'"{e.parent}\\uninstall.exe" /S', 30)
            else:
                sh([e.parent / "uninstall.exe", "/S"], quiet=True)
            until(lambda: not (e.parent / "uninstall.exe").exists(), 15, 0.5)
    stop_all()
    for d in (HOME / "AppData/Local/Temp").glob("orbitdesk-update-*"):
        shutil.rmtree(d, ignore_errors=True)


def have_012(auto, *more):
    """The released 0.1.2, set up and used by a person: a password, a theme, a language, a saved computer."""
    clean()
    a = " ".join(["/S", FLAG, "/NORUN", *more])
    # For everyone: the person allows it the administrator rights it asks for.
    c = as_person(f'"{PUB}\\setup-012.exe" {a}' if SCOPE == "me" else f"powershell -NoProfile -Command \"exit (Start-Process -Wait -PassThru -Verb RunAs '{PUB}\\setup-012.exe' '{a}').ExitCode\"", 90)
    time.sleep(1)
    as_person(f'"{EXE}" set-password {PW}', 30)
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


def newer(pid):
    """Windows gives a number again soon after its program has ended: it is another program if it was started after the file was replaced."""
    t = ps(f"$p = Get-Process -Id {pid} -ErrorAction SilentlyContinue; if ($p) {{ ($p.StartTime - (Get-Item -LiteralPath '{EXE}').CreationTime).TotalSeconds; $p.MainModule.FileVersionInfo.ProductVersion }}", quiet=True)[1].split()
    note("the number of the old program again: seconds since the file was made, version", t)
    return len(t) > 1 and t[1].startswith(NEXT)


def after(what, c0, old, expect, tray=False, t=90):
    """What runs once everything is over."""
    i = c0.get("last_id")
    if expect == NEXT:
        check(until(lambda: version(EXE) == NEXT, t, 1), f"{what}: the new version is in place", version(EXE))
    mine = lambda: [p for p in now() if p[1].lower() == str(EXE).lower() and "service run" not in p[2] and "--service" not in p[2] and (expect != NEXT or p[0] != old or newer(p[0]))]
    back = until(mine, 40, 1)
    time.sleep(6)
    shot("upd012-" + re.sub(r"[^a-z]+", "-", what.lower()).strip("-"))
    runs = mine()
    note(f"{what}: what runs", [(p[1:]) for p in now()])
    ok = check(runs, f"{what}: the program runs afterwards", f"version {version(EXE)}" if runs else f"nothing of the person's runs 40 s later; on the disk: {version(EXE)}")
    if runs:
        check(len(runs) == 1 and runs[0][3].lower() == WHO and runs[0][4] is False, f"{what}: once, as the person, without administrator rights", runs)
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
    PUB.mkdir(exist_ok=True)
    sh(["icacls", str(PUB), "/grant", "Everyone:(OI)(CI)RX"], quiet=True)
    if not U.PUBLIC:
        shutil.copy(CERT, PUB / "ca.pem")
    shutil.copy(S["released"], PUB / "setup-012.exe")
    sh(["net", "user", WHO, WPW, "/add", "/y"], quiet=True)
    sh(f"net localgroup Administrators {WHO} /add", quiet=True)
    sh("sc start seclogon", quiet=True)
    as_person("whoami /groups > %USERPROFILE%\\who.txt", 60)
    w = (HOME / "who.txt").read_text(errors="replace")
    check("S-1-16-8192" in w, "the person's programs run without administrator rights, as at home", re.findall(r"S-1-16-\d+", w))
    note("EnableLUA", ps(f"(Get-ItemProperty '{POLICY}').EnableLUA", quiet=True)[1].strip())
    # A question of Windows for administrator rights is answered with yes, unless a check says otherwise.
    ps(f"Set-ItemProperty '{POLICY}' ConsentPromptBehaviorAdmin 0; Set-ItemProperty '{POLICY}' PromptOnSecureDesktop 0", quiet=True)
    # A program that Windows starts with administrator rights has none of this script's surroundings.
    if not U.PUBLIC:
        sh(f'certutil -addstore Root "{CERT}"', quiet=True)
    # The desktop is the person's own, as at home: the installer asks it for whom to open the program.
    sh(r'reg add "HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon" /v AutoRestartShell /t REG_DWORD /d 0 /f', quiet=True)
    sh("taskkill /F /IM explorer.exe", quiet=True)
    time.sleep(2)
    as_person("start explorer.exe")
    u.GetShellWindow.restype = W.HWND

    def owner():
        p = W.DWORD()
        h = u.GetShellWindow()
        return h and u.GetWindowThreadProcessId(W.HWND(h), C.byref(p)) and ps(f"(Invoke-CimMethod -InputObject (Get-CimInstance Win32_Process -Filter 'ProcessId={p.value}') -MethodName GetOwner).User", quiet=True)[1].strip()

    who = until(owner, 40, 1)
    time.sleep(5)
    shot("upd012-desktop")
    check(str(who).lower() == WHO, "the desktop is the person's (the check itself works)", who)


@part
def by_itself():
    S["mode"] = "newer"
    have_012(True)
    pid = person(EXE)
    window(pid)
    c0 = settings_now()
    after(f"{SCOPE}, by itself", c0, pid, NEXT)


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
def window_closed_while_it_downloads():
    """0.1.2 has no life without its window on Windows: closing it ends it, tray icon or not."""
    S["mode"] = "newer"
    have_012(False)
    pid = person(EXE)
    window(pid)
    time.sleep(5)
    c0 = settings_now()
    S["slow"] = 8
    if press(pid):
        note("0.1.2 goes on in the tray when its window is closed", to_tray(pid))
        time.sleep(15)
        S["slow"] = 0
        check(version(EXE) in ("0.1.2", NEXT), f"{SCOPE}, the window closed during the download: a whole version is there", version(EXE))
        pid = person(EXE)
        check(window(pid or 0), "and it opens")
        same(c0, f"{SCOPE}, the window closed during the download")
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
            # Setting 0.1.2 up ended every copy of the program, the service's too.
            sh("sc start Orbitdesk", quiet=True)
            time.sleep(4)
            note(f"{what}: the service before", sh("sc query Orbitdesk", quiet=True)[1][-200:])
            pid = person(EXE)
            window(pid)
            time.sleep(0 if auto else 5)
            c0 = settings_now()
            if auto or press(pid):
                after(what, c0, pid, NEXT)
                s = sh("sc query Orbitdesk", quiet=True)[1]
                check("RUNNING" in s and any("service run" in p[2] for p in now()), f"{what}: the service runs again", s[-200:])


if SCOPE == "me":

    @part
    def with_the_service():
        """Installed for the person, the service turned on by an administrator: the person's installer may not end the service's program."""
        for auto in (True, False):
            what = "me with the service, " + ("by itself" if auto else "Update pressed")
            S["mode"] = "newer"
            have_012(auto)
            sh([EXE, "service", "install"], 60, dict(os.environ, ORBITDESK_CONFIG_DIR=str(SETTINGS)))
            time.sleep(3)
            note(f"{what}: the service before", (sh("sc query Orbitdesk", quiet=True)[1][-200:], sh("sc qc Orbitdesk", quiet=True)[1][-400:]))
            pid = person(EXE)
            window(pid)
            time.sleep(0 if auto else 5)
            c0 = settings_now()
            if auto or press(pid):
                after(what, c0, pid, NEXT)
                s = sh("sc query Orbitdesk", quiet=True)[1]
                check("RUNNING" in s and any("service run" in p[2] for p in now()), f"{what}: the service still runs", s[-200:])
                note(f"{what}: files", [x.name for x in EXE.parent.glob("*")])
            sh("sc stop Orbitdesk & sc delete Orbitdesk", quiet=True)
            time.sleep(3)


@part
def end_():
    clean()
    U.end()


if __name__ == "__main__":
    main()

"""Row 110 on Windows: service, start with the system, printer; and with the service the lock screen, the real Ctrl+Alt+Del and unlocking (66)."""
import secrets
import live
from win32 import *

H = {}
REG = r"HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System"
NEWPW = "Lc-" + secrets.token_hex(8)


def cfgdir():
    return pathlib.Path(os.environ["APPDATA"]) / "orbitdesk"


def own(*args, t=90, quiet=False):
    """The program with the usual settings folder."""
    e = dict(os.environ)
    e.pop("ORBITDESK_CONFIG_DIR", None)
    return sh([app(), *args], t, e, quiet)


def procs():
    return ps("Get-CimInstance Win32_Process -Filter \"Name='orbitdesk.exe'\" | % { \"$($_.ProcessId) s$($_.SessionId) $($_.CommandLine)\" }", quiet=True)[1].strip()


def leftovers():
    """Everything a service or a printer could leave behind."""
    return ps(rf"""
"service: " + [bool](Get-Service Orbitdesk -ErrorAction SilentlyContinue)
"SASGeneration: " + (Get-ItemProperty {REG} -Name SoftwareSASGeneration -ErrorAction SilentlyContinue).SoftwareSASGeneration
"printer: " + (Get-Printer -ErrorAction SilentlyContinue | ? Name -like '*rbitdesk*' | % Name)
"port: " + (Get-PrinterPort -ErrorAction SilentlyContinue | ? Name -like '*rbitdesk*' | % Name)
"ProgramData: " + (Get-ChildItem -Recurse "$env:ProgramData\Orbitdesk" -ErrorAction SilentlyContinue | % FullName)
"run: " + (Get-ItemProperty HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Run -ErrorAction SilentlyContinue | Out-String -Width 200).Trim()
"firewall: " + (Get-NetFirewallRule -ErrorAction SilentlyContinue | ? DisplayName -like '*rbitdesk*' | % DisplayName)
""", quiet=True)[1]


@part
def begin():
    set_resolution(1920, 1080)
    server()
    note("before", leftovers())
    # Where this machine keeps its work everybody may write: no place for a service.
    c, out = own("service", "install")
    check(c != 0 and "Program Files" in out and "service: False" in leftovers(), "from a folder others can change: refused, with the reason", (c, out))
    d = pathlib.Path(os.environ["ProgramFiles"]) / "Orbitdesk live"
    d.mkdir(exist_ok=True)
    shutil.copy(app(), d / "orbitdesk.exe")
    # What this program makes is its account's own, not Administrators' (see win_owner.py).
    sh(["icacls", str(d), "/setowner", "*S-1-5-32-544", "/T"])
    sh(["icacls", str(d), "/reset", "/T"])
    live.APP = str(d / "orbitdesk.exe")
    own("set-password", PW, quiet=True)
    c = json.loads((cfgdir() / "config.json").read_text(encoding="utf-8"))
    c.update(server=f"ws://{SERVER}", lan_discovery=False, direct_access=False, check_updates=False, language="en")
    (cfgdir() / "config.json").write_text(json.dumps(c), encoding="utf-8")


def reach(what, *more, name=None, wait="2", tries=4):
    n = name or re.sub(r"[^a-z]+", "-", what.lower()).strip("-")
    i = None
    for _ in range(30):
        i = json.loads((cfgdir() / "config.json").read_text(encoding="utf-8")).get("last_id")
        if i:
            break
        time.sleep(1)
    f = OUT / f"service-{n}.png"
    for _ in range(tries):
        v = visitor("v", i or "000", "--wait", wait, "--snapshot", f, *more, log="v-" + n)
        v.done(60)
        if "connected;" in v.text() and f.exists():
            check(mostly(f)[1] > 2, what, (mostly(f), v.text()[-250:]))
            return v.text()
        time.sleep(4)
    check(False, what, v.text()[-500:])
    return v.text()


@part
def service():
    c, out = own("service", "install")
    check(c == 0, "service install", out)
    sh("sc qc Orbitdesk & sc query Orbitdesk")
    q = sh("sc qc Orbitdesk", quiet=True)[1]
    check("AUTO_START" in q, "it starts with the system", q[-500:])
    ok = until(lambda: "--service" in procs(), 20, 1)
    check(ok, "its host runs in the session at the screen", procs())
    reach("a session through the service")
    # Its host is killed: another one comes.
    pid = re.search(r"(\d+) s\d+ .*--service", procs())
    if pid:
        sh(f"taskkill /F /PID {pid.group(1)}", quiet=True)
        ok = until(lambda: (m := re.search(r"(\d+) s\d+ .*--service", procs())) and m.group(1) != pid.group(1), 20, 1)
        check(ok, "its host killed: another one starts", procs())
        reach("a session after that")
    # As at the start of the system: the service manager starts it.
    sh("sc stop Orbitdesk & ping -n 6 127.0.0.1 >nul & sc query Orbitdesk", quiet=False)
    check(not re.search(r"--service|service run", procs()), "stopped: none of its programs is left", procs())
    sh("sc start Orbitdesk")
    reach("a session after the service was started again")


@part
def window_beside_the_service():
    e = dict(os.environ)
    e.pop("ORBITDESK_CONFIG_DIR", None)
    p = Proc([app()], "service-window", e)
    time.sleep(8)
    shot("service-window")
    reach("a session while the window is open too")
    p.stop()
    time.sleep(3)
    reach("a session after the window was closed")


def sas_from_session_0():
    """The same call as the program's (SendSAS(FALSE)), but from a real service's place: SYSTEM in session 0."""
    f = WORK / "sas.ps1"
    f.write_text("Add-Type 'using System.Runtime.InteropServices; public class S { [DllImport(\"sas.dll\")] public static extern void SendSAS(int u); }'; [S]::SendSAS(0); (Get-Process -Id $PID).SessionId | Out-File " + str(WORK / "sas.txt"))
    (WORK / "sas.txt").unlink(missing_ok=True)
    sh(f'schtasks /create /tn live-sas /tr "powershell -NoProfile -ExecutionPolicy Bypass -File {f}" /sc once /st 00:00 /ru SYSTEM /f & schtasks /run /tn live-sas', quiet=True)
    until(lambda: (WORK / "sas.txt").exists(), 20, 0.3)
    time.sleep(3)


def at_winlogon(o, what):
    sh(f'schtasks /create /tn live-look /tr "\\"{sys.executable}\\" \\"{ROOT}\\tools\\live\\winlogon.py\\" spawn {this_session()} {o} {what}" /sc once /st 00:00 /ru SYSTEM /f & schtasks /run /tn live-look', quiet=True)
    until(lambda: pathlib.Path(f"{o}.txt").exists(), 15, 0.3)


def really(name):
    """What is on Windows' own screen, taken by this script and not by the program."""
    o = OUT / f"really-{name}"
    sh(f'schtasks /create /tn live-look /tr "\\"{sys.executable}\\" \\"{ROOT}\\tools\\live\\winlogon.py\\" spawn {this_session()} {o}" /sc once /st 00:00 /ru SYSTEM /f & schtasks /run /tn live-look', quiet=True)
    until(lambda: pathlib.Path(f"{o}.txt").exists(), 15, 0.3)
    time.sleep(0.5)
    t = pathlib.Path(f"{o}.txt").read_text(encoding="utf-8") if pathlib.Path(f"{o}.txt").exists() else "nothing: " + (pathlib.Path(f"{o}.spawn.txt").read_text() if pathlib.Path(f"{o}.spawn.txt").exists() else "not started")
    p = pathlib.Path(f"{o}.png")
    note(f"really on the screen ({name})", (mostly(p) if p.exists() else None, t))
    return p


logonui = lambda: "LogonUI.exe" in sh("tasklist", quiet=True)[1]


@part
def ctrl_alt_del_on_the_desktop():
    i = json.loads((cfgdir() / "config.json").read_text(encoding="utf-8"))["last_id"]
    check(not logonui(), "Windows' own screen isn't there before")
    v = visitor("v", i, "--action", "ctrl-alt-del", "--wait", "3", log="v-cad")
    v.done(40)
    time.sleep(2)
    note("Ctrl+Alt+Del on the desktop: what is said", re.findall(r"CtrlAltDel[^\n]*|[^\n]*Ctrl[^\n]*", v.text()))
    if not check(logonui(), "Ctrl+Alt+Del on the desktop brings Windows' own screen"):
        sas_from_session_0()
        check(logonui(), "control: the same call from session 0 brings it, so this machine can do it")
    really("cad-screen")
    reach("the visitor sees what Ctrl+Alt+Del brought", name="cad-screen")
    v = visitor("v", i, "--type", "\x1b", "--wait", "2", log="v-esc")
    v.done(40)
    note("gone again after Escape from the visitor", not logonui())


@part
def locked_screen():
    """The lock screen through the service, the real Ctrl+Alt+Del, and in again with the password."""
    me = os.environ["USERNAME"]
    # This machine's own throwaway account; nobody knows its password, and it is gone with the machine.
    sh(["net", "user", me, NEWPW], quiet=True)
    check(session_locked() is False, "not locked before", session_locked())
    i = json.loads((cfgdir() / "config.json").read_text(encoding="utf-8"))["last_id"]

    def act(a, log):
        v = visitor("v", i, "--action", a, "--wait", "3", log=log)
        v.done(40)
        time.sleep(2)
        return v.text()

    def unlock(what):
        v = visitor("v", i, "--type", NEWPW + "\n", "--wait", "3", log="v-unlock")
        v.done(40)
        v.stop()
        v.f.close()
        ok = until(lambda: session_locked() is False, 12)
        for _ in range(20):
            try:
                (OUT / "v-unlock.log").unlink(missing_ok=True)
                break
            except PermissionError:
                time.sleep(0.5)
        return check(ok, what)

    said = act("lock", "v-lock")
    check(until(session_locked, 10), "lock locks it", said[-250:])
    reach("the visitor sees the lock screen", name="lock-screen")
    said = act("ctrl-alt-del", "v-lock-cad")
    note("Ctrl+Alt+Del on the lock screen: what is said", re.findall(r"CtrlAltDel[^\n]*|[^\n]*Ctrl[^\n]*", said))
    really("lock-password")
    reach("the visitor sees the place for the password", name="lock-password")
    if not unlock("locked: the visitor presses Ctrl+Alt+Del, types the password, and it is unlocked"):
        sas_from_session_0()
        really("lock-password-control")
        reach("control: after the call from session 0 the visitor sees the place for the password", name="lock-password-control")
        time.sleep(5)
        reach("control: and some seconds later", name="lock-password-control-later")
        really("lock-password-control-later")
        unlock("control: with Ctrl+Alt+Del from session 0 the typed password unlocks")
    if session_locked():
        # Typed on that screen by this script: whether the machine can be unlocked with keys at all.
        o = WORK / "typed-here"
        pathlib.Path(f"{o}.in").write_text(NEWPW)
        at_winlogon(o, "type")
        ok = until(lambda: session_locked() is False, 12)
        note("control: the password typed on that screen by this script itself unlocks", (bool(ok), pathlib.Path(f"{o}.txt").read_text() if pathlib.Path(f"{o}.txt").exists() else "didn't run"))
    really("unlocked")
    reach("and sees the desktop again", name="unlocked")


@part
def service_gone():
    c, out = own("service", "uninstall")
    check(c == 0, "service uninstall", out)
    time.sleep(6)
    l = leftovers()
    check("service: False" in l and not re.search(r"--service|service run", procs()), "no service and none of its programs", procs() + "\n" + l)
    check(re.search(r"SASGeneration:\s*$", l, re.M), "the permission for programs to press Ctrl+Alt+Del is taken back (SoftwareSASGeneration)", l)
    c, out = own("service", "uninstall")
    check(c == 0 and "wasn't installed" in out, "a second uninstall says so", out)


@part
def switch_in_settings():
    """The switch "Start with the system" in Settings."""
    tesseract()
    e = dict(os.environ)
    e.pop("ORBITDESK_CONFIG_DIR", None)
    w = Win.__new__(Win)
    w.name, w.p = "settings-window", Proc([app()], "settings-window", e)
    w.attach()
    w.click(36, w.size()[1] - 100, wait=1.5)
    f = shot("service-settings")
    check(where(f, "Start with the system", box=w.box()), "Settings has Start with the system", text_of(f, box=w.box())[:400])
    # Further down where a note says that there is no graphics card.
    p = where(f, "Run as a service", box=w.box())
    y = p[1] - w.origin()[1] if p else 385
    w.click(884, y, wait=9)
    shot("service-settings-on")
    check("service: True" in leftovers(), "switched on: the service is there", leftovers())
    note("the page then", w.says()[:500])
    w.click(884, y, wait=9)
    shot("service-settings-off")
    check("service: False" in leftovers(), "switched off: the service is gone", leftovers())
    w.p.stop()


@part
def printer():
    c, out = own("printer", "install")
    l = leftovers()
    check(c == 0 and "printer: Orbitdesk Printer" in l, "printer install", (out, l))
    p, i = host("phost")
    d = pathlib.Path.home() / "Downloads" / "Orbitdesk prints"
    for x in d.glob("*") if d.exists() else []:
        x.unlink()
    v = visitor("v", i, "--wait", "40", log="v-print")
    v.wait_for("connected;", 20)
    time.sleep(2)
    ps("'LIVE CHECK PAGE ONE', 'second line' | Out-Printer -Name 'Orbitdesk Printer'")
    got = until(lambda: [x for x in d.glob("*.pdf") if x.stat().st_size] if d.exists() else None, 35, 0.5)
    if check(got, "a page printed on the host in a session arrives at the visitor", v.text()[-400:]):
        b = got[0].read_bytes()
        shutil.copy(got[0], OUT / "printed.pdf")
        check(b[:5] == b"%PDF-" and b"%%EOF" in b[-64:], "as a whole PDF", (len(b), b[:8]))
    time.sleep(4)
    note("what the visitor says about printing it", v.text()[-500:])
    sh("reg query HKCR\\.pdf /ve & reg query HKCR\\MSEdgePDF\\shell /s", quiet=False)
    shot("printed")
    ps("Get-PrintJob -PrinterName 'Orbitdesk Printer' -ErrorAction SilentlyContinue | Out-String; Get-ChildItem -Recurse $env:ProgramData\\Orbitdesk | Out-String")
    v.stop()
    # Nobody connected: what happens to a page then, and does it go to the next visitor?
    ps("'PRINTED WITH NOBODY CONNECTED' | Out-Printer -Name 'Orbitdesk Printer'")
    time.sleep(4)
    before = set(d.glob("*"))
    v = visitor("v", i, "--wait", "8", log="v-print-later")
    v.done(40)
    new = set(d.glob("*")) - before if d.exists() else set()
    check(not new, "a page printed while nobody was connected isn't handed to whoever connects next", [(x.name, x.stat().st_size) for x in new])
    p.stop()
    # The same with the permission taken away at the host.
    c0 = config("phost")
    change_config("phost", access_mode="custom", own_perms=dict({k: True for k in ("view", "input", "clipboard", "audio", "file_transfer", "terminal", "tunnel", "camera", "recording", "privacy", "block_input", "actions")}, printer=False))
    p, i = host("phost")
    before = set(d.glob("*"))
    v = visitor("v", i, "--wait", "22", log="v-print-not-allowed")
    v.wait_for("connected;", 20)
    time.sleep(2)
    ps("'PRINTED WITHOUT LEAVE' | Out-Printer -Name 'Orbitdesk Printer'")
    v.done(40)
    new = set(d.glob("*")) - before
    check("connected;" in v.text() and not new, "without the permission for the remote printer a page doesn't leave the computer", ([x.name for x in new], v.text()[-300:]))
    p.stop()
    (WORK / "phost" / "config.json").write_text(json.dumps(c0), encoding="utf-8")
    c, out = own("printer", "uninstall")
    l = leftovers()
    check(c == 0 and re.search(r"printer:\s*$", l, re.M) and re.search(r"port:\s*$", l, re.M), "printer uninstall: no printer, no port", (out, l))
    check(re.search(r"ProgramData:\s*$", l, re.M), "and no files", l)


@part
def printer_by_itself():
    """A session alone, without installing anything: does it add the printer?"""
    p, i = host("phost2")
    v = visitor("v", i, "--wait", "12", log="v-print2")
    v.done(40)
    l = leftovers()
    note("after a plain session on a host that runs as administrator", l)
    p.stop()


if __name__ == "__main__":
    main()

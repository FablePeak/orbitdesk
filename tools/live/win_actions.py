"""Row 66 on Windows: lock, lock at the end, Ctrl+Alt+Del, restart, elevation, and what is left after each."""
from live import *
from win32 import *
import person

H = {}


def elevated(pid):
    """Whether a program runs with administrator rights."""
    h = k.OpenProcess(0x1000, False, pid)
    t = W.HANDLE()
    if not adv.OpenProcessToken(W.HANDLE(h), 8, C.byref(t)):
        return None
    v, n = W.DWORD(), W.DWORD()
    adv.GetTokenInformation(t, 20, C.byref(v), 4, C.byref(n))
    return bool(v.value)


def orbitdesks():
    """{pid: command line} of every copy that runs."""
    out = ps("Get-CimInstance Win32_Process -Filter \"Name='orbitdesk.exe'\" | % { \"$($_.ProcessId)|$($_.CommandLine)\" }", quiet=True)[1]
    return {int(l.split("|")[0]): l.split("|", 1)[1] for l in out.splitlines() if "|" in l}


@part
def begin():
    set_resolution(1920, 1080)
    quiet_desktop()
    server()
    H["p"], H["id"] = host("host", ORBITDESK_TEST_NO_REBOOT="1")
    note("the host runs as administrator", elevated(H["p"].pid))


def act(*args, t=40, log="v"):
    v = visitor(log, H["id"], *args)
    v.done(t)
    return v.text()


@part
def snapshot():
    t = act("--snapshot", OUT / "act-desktop.png")
    f = OUT / "act-desktop.png"
    check(f.exists() and mostly(f)[1] > 3, "a session shows the desktop", mostly(f) if f.exists() else t[-500:])


@part
def ctrl_alt_del_without_service():
    t = act("--action", "ctrl-alt-del", "--wait", "2", "--snapshot", OUT / "act-cad.png")
    note("Ctrl+Alt+Del to a host that isn't the service", t[-300:])
    time.sleep(1)
    check(not session_locked() and "LogonUI.exe" not in sh("tasklist", quiet=True)[1], "nothing is left behind by it")
    # No key may stay down.
    down = [v for v in (16, 17, 18, 46, 91) if u.GetAsyncKeyState(v) & 0x8000]
    check(not down, "no key stays down", down)


@part
def restart_shown():
    t = act("--action", "restart", "--wait", "2")
    check("Restart done" in t and "would restart this computer" in H["p"].text(), "restart reaches the host", t[-200:])


@part
def block_input_with_hooks():
    """What the person types is not blocked when a program types it, so only the switch itself is seen here."""
    v = visitor("v", H["id"], "--action", "block-input", "--wait", "6")
    check(v.wait_for("BlockInputOn done", 15), "the visitor blocks the mouse and keyboard", v.text()[-300:])
    v.done(30)
    check(H["p"].wait_for("user input unblocked", 5), "unblocked when the session ends", H["p"].text()[-300:])
    v = visitor("v", H["id"], "--action", "block-input", "--wait", "60")
    v.wait_for("BlockInputOn done", 15)
    n = len(H["p"].text())
    v.kill()
    t0 = time.time()
    check(H["p"].wait_for("user input unblocked", 40, n), "unblocked when the visitor's program is killed", f"{round(time.time() - t0, 1)} s")
    H["p"].stop()


def start_plain_host(log):
    """A host of a person without administrator rights, with its own settings where they usually are."""
    sh("taskkill /F /IM orbitdesk.exe", quiet=True)
    H["exe"] = H.get("exe") or person.make()
    c = person.HOME / "AppData/Roaming/orbitdesk/config.json"
    if not c.exists():
        person.run(f'"{H["exe"]}" set-password {PW}', 30)
        s = json.loads(c.read_text(encoding="utf-8"))
        s.update(server=f"ws://{SERVER}", lan_discovery=False, direct_access=False, check_updates=False, language="en")
        c.write_text(json.dumps(s), encoding="utf-8")
    if log:
        person.run(f'"{H["exe"]}" host > {person.PUB}\\logs\\{log}.log 2>&1', ORBITDESK_TEST_NO_REBOOT="1", RUST_LOG="info")
    else:
        person.run(f'start "" "{H["exe"]}"', ORBITDESK_TEST_NO_REBOOT="1")
    pid = until(lambda: next((p for p, l in orbitdesks().items() if "undo-watch" not in l), None), 20, 0.5)
    H["id"] = until(lambda: json.loads(c.read_text(encoding="utf-8")).get("last_id"), 30, 0.5)
    time.sleep(3)
    return pid


def as_system(what, name):
    """winlogon.py on the screen that takes the keys now."""
    o = OUT / name
    sh(f'schtasks /create /tn live-{what} /tr "\\"{sys.executable}\\" \\"{ROOT}\\tools\\live\\winlogon.py\\" spawn {this_session()} {o} {what}" /sc once /st 00:00 /ru SYSTEM /f & schtasks /run /tn live-{what}', quiet=True)
    until(lambda: pathlib.Path(f"{o}.txt").exists(), 15, 0.5)
    return o


@part
def elevation():
    pid = start_plain_host("plain")
    check(pid and elevated(pid) is False, "a host without administrator rights", pid)
    # The person says no: the question is closed for them.
    ps("Set-ItemProperty HKLM:\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Policies\\System ConsentPromptBehaviorAdmin 5; Set-ItemProperty HKLM:\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Policies\\System PromptOnSecureDesktop 1", quiet=True)
    v = visitor("v", H["id"], "--action", "elevate", "--wait", "60", log="v-elevate-refused")
    asked = until(lambda: "consent.exe" in sh("tasklist", quiet=True)[1], 20, 0.5)
    time.sleep(3)
    as_system("look", "act-uac")
    check(asked, "Windows asks the person at the computer", v.text()[-300:])
    # Escape is No. The question is on Windows' own screen, where only SYSTEM's keys go.
    o = as_system("no", "act-no")
    check(until(lambda: "consent.exe" not in sh("tasklist", quiet=True)[1], 20, 0.5), "No was pressed", pathlib.Path(f"{o}.txt").read_text() if pathlib.Path(f"{o}.txt").exists() else "the key wasn't sent")
    told = v.wait_for("failed: .*didn't allow", 40)
    check(told, "refused: the visitor is told", "\n".join(l for l in v.text().splitlines() if not l.startswith("frame"))[-500:])
    note("the question is gone", "consent.exe" not in sh("tasklist", quiet=True)[1])
    shot("act-uac-after")
    v.stop()
    check(pid in orbitdesks(), "refused: the host goes on as before")
    # And yes.
    ps("Set-ItemProperty HKLM:\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Policies\\System ConsentPromptBehaviorAdmin 0", quiet=True)
    v = visitor("v", H["id"], "--action", "elevate", "--wait", "15")
    v.done(60)
    time.sleep(6)
    now = orbitdesks()
    check(pid not in now and any(elevated(p) for p in now), "allowed: a copy with administrator rights took over", {p: elevated(p) for p in now})
    t = act("--wait", "2", "--snapshot", OUT / "act-elevated.png")
    check("connected;" in t, "and the visitor can connect to it again with the same ID", t[-400:])
    t = act("--action", "elevate", "--wait", "1")
    check("already runs with administrator rights" in t, "asking again says it has them already", t[-200:])
    sh("taskkill /F /IM orbitdesk.exe", quiet=True)


@part
def run_as_administrator_entry():
    """The entry of the ID's own menu on Home."""
    tesseract()
    pid = start_plain_host(None)
    w = Win.__new__(Win)
    w.p, w.name = Proc.__new__(Proc), "plain-window"
    w.p.path = OUT / "plain-window.log"
    w.attach(pid=pid)
    check(elevated(pid) is False, "the window runs without administrator rights")
    f = shot("admin-home")
    p = where(f, "ID", box=w.box())
    note("words on Home", w.says()[:400])
    # The three dots beside the ID.
    q = where(f, "Your Desktop", box=w.box())
    found = None
    for dx in (184, 190, 178, 196, 172):
        if not q:
            break
        click_at(q[0] + dx, q[1] + 32, wait=0.8)
        if w.sees("Run with administrator rights", 1.2):
            found = True
            break
    check(found, "the ID's menu offers Run with administrator rights", (p, q))
    shot("admin-menu")
    w.click_text("Run with administrator rights", wait=6)
    now = orbitdesks()
    check(pid not in now and any(elevated(x) for x in now), "the program runs again with administrator rights, the first one ended", {x: elevated(x) for x in now})
    f = shot("admin-after")
    check(any(w2[3] == "Orbitdesk" and w2[2] == "NshWindow" for w2 in windows()), "and has its window", [w2[2:5] for w2 in windows() if w2[2] == "NshWindow"])
    sh("taskkill /F /IM orbitdesk.exe", quiet=True)


@part
def restart_without_the_right():
    """The real call, in a program that Windows doesn't let restart the computer: its answer shows that it was asked. With the right the machine is gone, and the log with it (job win-restart)."""
    class PRIV(C.Structure):
        _pack_ = 4
        _fields_ = [("luid", C.c_int64), ("attr", W.DWORD)]

    t, r, p_ = W.HANDLE(), W.HANDLE(), PRIV()
    k.GetCurrentProcess.restype = W.HANDLE
    adv.OpenProcessToken(W.HANDLE(k.GetCurrentProcess()), 0xF01FF, C.byref(t))
    adv.LookupPrivilegeValueW(None, "SeShutdownPrivilege", C.byref(p_))
    if not adv.CreateRestrictedToken(t, 0, 0, None, 1, C.byref(p_), 0, None, C.byref(r)):
        raise RuntimeError(f"no token: {C.get_last_error()}")
    quiet_config("host3")
    log = OUT / "host3.log"
    bat = WORK / "host3.cmd"
    e = env_of("host3")
    bat.write_text("@echo off\r\n" + "".join(f"set {n}={v}\r\n" for n, v in e.items() if n.startswith("ORBITDESK") and n != "ORBITDESK_TEST_NO_REBOOT") + f"set ORBITDESK_TEST_NO_REBOOT=\r\nset RUST_LOG=info\r\n\"{app()}\" host > \"{log}\" 2>&1\r\n")

    class SI(C.Structure):
        _fields_ = [("cb", W.DWORD), ("a", W.LPWSTR), ("desk", W.LPWSTR), ("b", W.LPWSTR)] + [(f"n{i}", W.DWORD) for i in range(8)] + [("show", W.WORD), ("r2", W.WORD), ("r3", C.c_void_p), ("i", W.HANDLE), ("o", W.HANDLE), ("e", W.HANDLE)]

    class PI(C.Structure):
        _fields_ = [("p", W.HANDLE), ("t", W.HANDLE), ("pid", W.DWORD), ("tid", W.DWORD)]

    si, pi = SI(), PI()
    si.cb = C.sizeof(si)
    if not adv.CreateProcessAsUserW(r, None, C.create_unicode_buffer(f'cmd.exe /c "{bat}"'), None, None, False, 0x08000000, None, None, C.byref(si), C.byref(pi)):
        raise RuntimeError(f"not started: {C.get_last_error()}")
    i = until(lambda: config("host3").get("last_id"), 30, 0.5)
    time.sleep(2)
    v = visitor("v", i, "--action", "restart", "--wait", "3", log="v-restart")
    v.done(40)
    check("can't restart" in v.text(), "restart asks Windows itself, and the visitor is told its answer", v.text()[-300:] + " | " + (log.read_text(errors="replace")[-400:] if log.exists() else ""))
    sh("taskkill /F /IM orbitdesk.exe", quiet=True)


@part
def restart_for_real():
    """A window that says no to the restart writes down that it was asked; the event log says who asked."""
    guard = WORK / "guard.ps1"
    guard.write_text(r'''
Add-Type -AssemblyName System.Windows.Forms
Add-Type 'using System; using System.Runtime.InteropServices; using System.Windows.Forms; public class G : Form { [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern bool ShutdownBlockReasonCreate(IntPtr h, string s); public string F; protected override void OnHandleCreated(EventArgs e) { base.OnHandleCreated(e); ShutdownBlockReasonCreate(Handle, "live check"); } protected override void WndProc(ref Message m) { if (m.Msg == 0x11) { System.IO.File.AppendAllText(F, "asked " + m.LParam + "\n"); m.Result = IntPtr.Zero; return; } base.WndProc(ref m); } }' -ReferencedAssemblies System.Windows.Forms, System.Drawing
$f = New-Object G; $f.F = $args[0]; $f.Text = 'guard'; [System.Windows.Forms.Application]::Run($f)
''')
    asked = WORK / "asked.txt"
    Proc(["powershell", "-NoProfile", "-File", guard, asked], "guard")
    check(until(lambda: any(w[3] == "guard" for w in windows()), 20), "the window that says no is there")
    p, i = host("host2")
    v = visitor("v", i, "--action", "restart", "--wait", "3")
    v.done(40)
    ok = until(lambda: asked.exists() and "asked" in asked.read_text(), 15)
    check(ok, "Windows was told to restart", v.text()[-300:])
    sh("shutdown /a", quiet=True)
    ps("Get-WinEvent -FilterHashtable @{LogName='System'; Id=1074} -MaxEvents 2 -ErrorAction SilentlyContinue | % { $_.TimeCreated.ToString() + ' ' + $_.Message }")
    shot("act-restart")


@part
def lock_at_the_end_and_lock():
    """Last: nobody here knows the password to unlock with."""
    sh("taskkill /F /IM orbitdesk.exe", quiet=True)
    H["p"], H["id"] = host("host")
    check(session_locked() is False, "not locked before", session_locked())
    t = act("--action", "lock", "--wait", "2", "--snapshot", OUT / "act-locked.png")
    check("LockScreen done" in t and until(session_locked, 8), "lock locks this computer", t[-300:])
    f = OUT / "act-locked.png"
    note("what the visitor sees of a locked computer without the service", mostly(f) if f.exists() else t[-300:])


if __name__ == "__main__":
    main()

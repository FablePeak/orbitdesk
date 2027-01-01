"""The command line on Windows as a person uses it: typed into cmd's and PowerShell's own window. What is there to read, and whether Ctrl+C ends `orbitdesk host`. This version and 0.1.2."""
from win32 import *
import live, person, win_service
from win_actions import elevated, orbitdesks
from admin import Admin
live.PARTS.clear()
# A runner starts this script with Ctrl+C switched off, and whatever it starts inherits that: switched on, as in a terminal a person opens.
C.WinDLL("kernel32").SetConsoleCtrlHandler(None, False)

H = {}


@part
def begin():
    set_resolution(1920, 1080)
    tesseract()
    server()
    # The first administrator has to choose a password before anything else lets them in.
    Admin()
    quiet_config("t")
    # It has an ID once it was with the server.
    host("t")[0].stop()
    c, out = cli("t", "get-id")
    check(c == 0 and re.search(r"\d{3} ?\d{3} ?\d{3}", out), "through a pipe the program says its ID (the check itself works)", out)
    for v, exe in (("this version", app()), ("0.1.2", old_program())):
        d = pathlib.Path(rf"C:\live\{'new' if v[0] == 't' else 'old'}")
        d.mkdir(parents=True, exist_ok=True)
        shutil.copy(exe, d / "orbitdesk.exe")
        H[v] = d


def press_keys(t):
    """By the keys of an American keyboard: PowerShell's line takes no characters that come without one."""
    for c in t:
        r = u.VkKeyScanW(ord(c))
        vk, shift = r & 0xFF, r >> 8 & 1
        scan = u.MapVirtualKeyW(vk, 0)
        if shift:
            send(key_event(0x10, 0x2A))
        send(key_event(vk, scan), key_event(vk, scan, 2))
        if shift:
            send(key_event(0x10, 0x2A, 2))
        time.sleep(0.03)
    time.sleep(0.3)


def buffer(pid):
    """The words in that console window."""
    code = f"""
import ctypes as C
k=C.windll.kernel32
k.FreeConsole()
assert k.AttachConsole({pid})
k.CreateFileW.restype=C.c_void_p
h=C.c_void_p(k.CreateFileW('CONOUT$',0xC0000000,3,None,3,0,None))
n=C.c_ulong()
s=C.create_unicode_buffer(120*200)
k.ReadConsoleOutputCharacterW(h,s,120*200,0,C.byref(n))
open(r'{WORK}\\buffer.txt','w',encoding='utf-8').write(s.value)
"""
    sh([sys.executable, "-c", code], 20, quiet=True)
    f = WORK / "buffer.txt"
    t = f.read_text(encoding="utf-8", errors="replace") if f.exists() else ""
    return re.sub(r"\s+", " ", t).strip()


def running():
    return ps("(Get-Process orbitdesk -ErrorAction SilentlyContinue).Id -join ' '", quiet=True)[1].split()


def opened(shell, d):
    """One of Windows' own terminals in front, in the folder of the program."""
    line = 'cmd.exe /k "mode con cols=120 lines=45 & prompt $G"' if shell == "cmd" else f"{'pwsh' if shell == 'pwsh' else 'powershell'}.exe -NoProfile -NoExit -Command \"function prompt {{ '> ' }}\""
    was = {w[0] for w in windows()}
    p = subprocess.Popen(line, cwd=d, env=env_of("t"), creationflags=subprocess.CREATE_NEW_CONSOLE)
    w = until(lambda: next((w for w in windows() if w[2] == "ConsoleWindowClass" and w[0] not in was), None), 20, 0.5)
    say("its window:", w)
    if not w:
        p.kill()
        raise RuntimeError(f"no window of {shell}: " + str([x[2:4] for x in windows()][:12]))
    time.sleep(3)
    u.SetWindowPos(W.HWND(w[0]), None, 0, 0, 0, 0, 0x5)
    click_at(300, 12)
    return p


def typed(p, line, name, wait=5):
    """A line and Return, and at once the next one, as proof of when the prompt is there again: what the window has to read after it."""
    press_keys(line)
    keys("enter")
    time.sleep(wait)
    shot(f"terminal-{name}")
    b = buffer(p.pid)
    return b[max(0, b.rfind(line)):] if line in b else b[-400:]


def hears(p, name):
    """Whether Ctrl+C reaches what runs in this terminal at all: Windows' own ping."""
    press_keys("ping -n 60 127.0.0.1")
    keys("enter")
    time.sleep(3)
    keys("ctrl+c")
    time.sleep(1)
    got = typed(p, "echo PING-%OS%-ENDED" if "cmd" in name else 'echo "PING-$env:OS-ENDED"', f"ping-{re.sub(r'[^A-Za-z0-9]+', '-', name)}", 2)
    return check("PING-Windows_NT-ENDED" in got, f"{name}: Ctrl+C stops a ping in this terminal (the check itself works)", got[-200:])


@part
def typed_by_a_person():
    """Each command alone: what is there to read."""
    for v, d in H.items():
        my = config("t").get("last_id") or ""
        for shell in ("cmd", "PowerShell"):
            p = opened(shell, d)
            tag = f"{d.name}-{shell}"
            for what, want in (("help", "set-server"), ("get-id", r"\d{3} ?\d{3} ?\d{3}"), (f"set-password {PW}", r"password")):
                got = typed(p, f".\\orbitdesk {what}", f"{tag}-{what.split()[0]}")
                seen = got.replace(f".\\orbitdesk {what}", "", 1)
                check(re.search(want, seen), f"{v}, {shell}: `orbitdesk {what.split()[0]}` says something", got.replace(PW, "<password>")[:500])
            hears(p, f"{v}, {shell}")
            got = typed(p, ".\\orbitdesk host", f"{tag}-host", 9)
            check("one-time password" in got, f"{v}, {shell}: `orbitdesk host` shows the ID and the password", got[:400])
            on_ = running()
            check(on_, f"{v}, {shell}: the host runs (the check itself works)", on_)
            n = typed(p, "echo PROMPT-IS-BACK", f"{tag}-host-then", 2)
            note(f"{v}, {shell}: the prompt is there while the host runs", (n.count("PROMPT-IS-BACK") > 1, n[:200]))
            keys("ctrl+c")
            check(until(lambda: not running(), 10, 0.5), f"{v}, {shell}: Ctrl+C ends the host", running())
            shot(f"terminal-{tag}-after")
            sh("taskkill /F /IM orbitdesk.exe", quiet=True)
            p.kill()
            time.sleep(1)


@part
def what_helps():
    """Ways around it that somebody may know."""
    for v, d in H.items():
        for shell, lines in (("cmd", (".\\orbitdesk get-id | more", "start /wait orbitdesk get-id", "start /wait /b orbitdesk get-id", ".\\orbitdesk get-id > id.txt & type id.txt", "start /wait orbitdesk get-id > id.txt & type id.txt")),
                             ("PowerShell", (".\\orbitdesk get-id | more", ".\\orbitdesk get-id | Out-Host", "$i = .\\orbitdesk get-id; \"is $i\"", "Start-Process -Wait -NoNewWindow .\\orbitdesk get-id", "cmd /c \".\\orbitdesk get-id | more\""))):
            p = opened(shell, d)
            for n, l in enumerate(lines):
                got = typed(p, l, f"{d.name}-{shell}-way-{n}", 5)
                note(f"{v}, {shell}: {l}", (bool(re.search(r"\d{3} ?\d{3} ?\d{3}", got.replace(l, "", 1))), got[:300]))
            # The same for the host: through a pipe it can be read; can it be ended?
            l = ".\\orbitdesk host | more" if shell == "cmd" else ".\\orbitdesk host | Out-Host"
            got = typed(p, l, f"{d.name}-{shell}-host-pipe", 9)
            keys("ctrl+c")
            time.sleep(6)
            ok = "one-time password" in got and not running()
            (check if v == "this version" else note)(*((ok,) if v == "this version" else ()), f"{v}, {shell}: {l}: shows the ID and the password, and Ctrl+C ends it", (ok, got[:300], "still running after Ctrl+C:", running()))
            sh("taskkill /F /IM orbitdesk.exe", quiet=True)
            p.kill()
            time.sleep(1)


@part
def when_it_is_done():
    """Whether the next line of a batch file, and the prompt, wait for the command: set-password takes effect before or after."""
    for v, d in H.items():
        b = d / "after.cmd"
        b.write_text("@echo off\r\necho start %TIME%\r\n\"%~dp0orbitdesk.exe\" get-id\r\necho code %ERRORLEVEL% then %TIME%\r\n")
        p = opened("cmd", d)
        got = typed(p, "after.cmd", f"{d.name}-batch", 6)
        note(f"{v}: in a batch file", got[:300])
        got = typed(p, ".\\orbitdesk get-id & echo NEXT %TIME%", f"{d.name}-and", 5)
        note(f"{v}: typed with & and a second command", got[:300])
        p.kill()


@part
def scripts_as_before():
    """A batch file and a PowerShell script that read what the program says and its code: the same with both versions."""
    got = {}
    for v, d in H.items():
        b = d / "reads.cmd"
        b.write_text("@echo off\r\ncd /d %~dp0\r\norbitdesk get-id > id.txt\r\necho A %ERRORLEVEL%\r\nfindstr /v INFO id.txt\r\n"
                     "for /f \"delims=\" %%i in ('orbitdesk get-id ^| findstr /v INFO') do echo B [%%i]\r\norbitdesk no-such-command > no.txt 2>&1\r\necho C %ERRORLEVEL%\r\ntype no.txt\r\n"
                     "orbitdesk book no-such-thing > no.txt 2>&1\r\necho D %ERRORLEVEL%\r\ntype no.txt\r\norbitdesk whoami 2>nul | findstr /r .\r\necho E %ERRORLEVEL%\r\n")
        s = d / "reads.ps1"
        s.write_text("Set-Location $PSScriptRoot\r\n$i = .\\orbitdesk get-id | Out-String; \"A $LASTEXITCODE \" + ($i -split \"`r?`n\" | Select-String '^\\d+$')\r\n"
                     "$p = Start-Process .\\orbitdesk 'get-id' -Wait -PassThru -NoNewWindow -RedirectStandardOutput id2.txt; \"B $($p.ExitCode) \" + (Get-Content id2.txt | Select-String '^\\d+$')\r\n"
                     "$n = .\\orbitdesk book no-such-thing 2>&1 | Out-String; \"C $LASTEXITCODE $n\"\r\n"
                     "$q = New-Object Diagnostics.ProcessStartInfo (Resolve-Path .\\orbitdesk.exe).Path, 'get-id'; $q.UseShellExecute = $false; $q.RedirectStandardOutput = $true; $r = [Diagnostics.Process]::Start($q); $t = $r.StandardOutput.ReadToEnd(); $r.WaitForExit(); \"D $($r.ExitCode) \" + ($t -split \"`r?`n\" | Select-String '^\\d+$')\r\n")
        e = env_of("t")
        for how, line in (("batch", ["cmd.exe", "/c", str(b)]), ("PowerShell", ["powershell.exe", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", str(s)])):
            # In a window of its own, as from Explorer or the task scheduler, and with its output read by this script.
            for where_, kw in (("read through a pipe", {}), ("in a console of its own", dict(creationflags=subprocess.CREATE_NEW_CONSOLE))):
                f = WORK / f"script-{d.name}-{how}-{len(kw)}.txt"
                with open(f, "wb") as o:
                    p = subprocess.Popen(line, stdout=o, stderr=subprocess.STDOUT, env=e, **kw)
                    try:
                        p.wait(60)
                    except subprocess.TimeoutExpired:
                        p.kill()
                t = re.sub(r"\d{4}-\d\d-\d\dT\S+Z?", "<time>", re.sub(r"\x1b\[[0-9;]*m", "", f.read_text(encoding="utf-8", errors="replace")))
                t = re.sub(r"orbitdesk_desktop::", "orbitdesk::", t).replace(str(d), "<folder>")
                got[v, how, where_] = re.sub(r"\s+", " ", t).strip()
    for how in ("batch", "PowerShell"):
        for where_ in ("read through a pipe", "in a console of its own"):
            a, b = got["this version", how, where_], got["0.1.2", how, where_]
            ok = a == b and (a.count(re.search(r"\d{9}", a).group(0)) >= 2 if re.search(r"\d{9}", a) else False)
            check(ok, f"{how} script, {where_}: output and exit codes read as with 0.1.2", (a[:500], b[:500]))


@part
def the_app_from_a_terminal_that_is_closed():
    for v, d in H.items():
        for shell in ("cmd", "PowerShell"):
            for what in ("", " --tray", " host"):
                p = opened(shell, d)
                w = u.GetForegroundWindow()
                typed(p, ".\\orbitdesk" + what, f"{d.name}-{shell}-app{what.strip(' -')}", 7)
                a = running()
                words_ = buffer(p.pid)[-300:]
                u.PostMessageW(W.HWND(w), 0x10, 0, 0)
                gone = until(lambda: p.poll() is not None, 10, 0.5)
                time.sleep(4)
                b = running()
                name = f"{v}, {shell}: `orbitdesk{what}`, then the terminal closed"
                if what == " host":
                    note(name + ": the host runs on", (a, b, words_))
                else:
                    check(a and b == a, name + ": the app stays", (a, b))
                    check(not re.search(r"INFO|WARN|ERROR|panick", words_), name + ": it wrote nothing into the terminal", words_)
                sh("taskkill /F /IM orbitdesk.exe", quiet=True)
                p.kill()
                time.sleep(1)


class Shell:
    """A visitor's terminal: what they type goes to the host's shell, what it prints is kept."""
    n = 0

    def __init__(self, at):
        Shell.n += 1
        self.f = OUT / f"visitors-shell-{Shell.n}.log"
        self.p = subprocess.Popen([str(HANDS), at, PW, "terminal"], stdin=subprocess.PIPE, stdout=open(self.f, "wb"), stderr=subprocess.STDOUT)

    def do(self, *lines, wait=1.5):
        self.p.stdin.write("".join(l + "\n" for l in lines).encode())
        self.p.stdin.flush()
        time.sleep(wait)

    def text(self):
        return "\n".join(l[6:] for l in self.f.read_text(encoding="utf-8", errors="replace").splitlines() if l.startswith("shell "))

    def all(self):
        return self.f.read_text(encoding="utf-8", errors="replace")


HANDS = ROOT / "tools/live/hands/target/release/hands.exe"


@part
def a_visitors_terminal_into_a_typed_host():
    """The host has a console of its own terminal now: the visitor's shell is to stay out of it, and their Ctrl+C with their own command."""
    c = sh(f"cargo build --release --manifest-path {(ROOT / 'tools/live/hands/Cargo.toml').as_posix()}", 500)
    check(c[0] == 0 and HANDS.exists(), "the visitor's hands are built", c[1][-300:])
    change_config("t", direct_access=True, direct_port=21811)
    d = H["this version"]
    # Typed plainly, and with its output through a pipe: then only its input and errors are on the console.
    for shell, line in (("cmd", ".\\orbitdesk host"), ("PowerShell", ".\\orbitdesk host"), ("cmd", ".\\orbitdesk host | more")):
        name = f"{shell}, `{line[2:]}`"
        p = opened(shell, d)
        hears(p, name)
        typed(p, line, f"{shell}-visited-{len(line)}", 9)
        before = buffer(p.pid)
        if not check("one-time password" in before, f"{name}: the host is there, read in its terminal (the check itself works)", before[-300:]):
            p.kill()
            sh("taskkill /F /IM orbitdesk.exe", quiet=True)
            continue
        was = running()
        v = Shell("127.0.0.1:21811")
        ok = until(lambda: ">" in v.text(), 25, 0.5)
        check(ok, f"{name}: the visitor's shell comes up at the visitor", v.all()[-400:])
        v.do("type echo IN-%OS%-SHELL", "enter", wait=2)
        check("IN-Windows_NT-SHELL" in v.text(), f"{name}: what it prints comes to the visitor", v.text()[-300:])
        t0 = time.time()
        v.do("type ping -n 40 127.0.0.1", "enter", wait=4)
        v.do("ctrl-c", wait=1.5)
        v.do("type echo STILL-%OS%-HERE", "enter", wait=2)
        check("STILL-Windows_NT-HERE" in v.text() and time.time() - t0 < 20, f"{name}: the visitor's Ctrl+C stops their own command", (round(time.time() - t0), v.text()[-300:]))
        check(running() == was, f"{name}: and the host goes on", (was, running()))
        after = buffer(p.pid)
        shot(f"terminal-visited-{shell}-{len(line)}")
        new = after[after.rfind(line):] if line in after else after[-800:]
        check(not re.search(r"IN-|STILL|ping|Reply|Microsoft|Users", new), f"{name}: nothing of the visitor's shell shows in the host's terminal", new[-400:])
        # Keys at the host's own terminal don't go into the visitor's shell either.
        press_keys("echo OWN")
        time.sleep(1)
        check("OWN" not in v.text(), f"{name}: what is typed at the host's terminal doesn't reach the visitor's shell", v.text()[-200:])
        keys("esc")
        shells = lambda: ps("(Get-CimInstance Win32_Process | ? { $_.Name -eq 'cmd.exe' -and $_.ParentProcessId -in @(" + ",".join(was) + ") }).ProcessId -join ' '", quiet=True)[1].split()
        mine = shells()
        keys("ctrl+c")
        check(until(lambda: not running(), 10, 0.5), f"{name}: Ctrl+C at the host ends it, with the visitor's shell open", running())
        time.sleep(2)
        left = [x for x in mine if x in ps("(Get-Process cmd -ErrorAction SilentlyContinue).Id -join ' '", quiet=True)[1].split()]
        check(mine and not left, f"{name}: and the visitor's shell with it", (mine, left))
        v.p.kill()
        sh("taskkill /F /IM orbitdesk.exe", quiet=True)
        p.kill()
        time.sleep(1)


@part
def the_lines_of_the_readme():
    """As README has them, with the program's folder on the path; login with a user of this machine's own server."""
    d = H["this version"]
    num = r"\d{3} ?\d{3} ?\d{3}"
    path = os.environ["PATH"]
    os.environ["PATH"] = f"{d};{path}"
    try:
        p = opened("cmd", WORK)
        got = typed(p, 'start /wait "" orbitdesk get-id & echo AFTER-IT', "readme-cmd-get-id", 6)
        i = re.search(num, got)
        check(i and got.rfind("AFTER-IT") > i.start(), "cmd: `start /wait` shows the ID, and the prompt waits for it", got[:300])
        typed(p, "orbitdesk login admin", "readme-cmd-login", 5)
        got = buffer(p.pid)
        check("--ask" in got and "start /wait" in got, "cmd: `login` asks for no password there and says how", got[:700])
        typed(p, "echo NOT-A-PASSWORD", "readme-cmd-login-then", 1)
        check("NOT-A-PASSWORD" in buffer(p.pid), "cmd: and the prompt is the shell's", buffer(p.pid)[-200:])
        got = typed(p, 'start /wait "" orbitdesk login admin --ask', "readme-cmd-login-ask", 5)
        check("Password for admin" in got, "cmd: with --ask it asks", got[:300])
        press_keys("live-admin-pass-10")
        check("live-admin-pass" not in buffer(p.pid), "cmd: the password doesn't show")
        keys("enter")
        got = until(lambda: "logged in as" in buffer(p.pid), 20, 0.5)
        shot("terminal-readme-cmd-logged-in")
        check(got, "cmd: and logs in", buffer(p.pid)[-300:])
        got = typed(p, "orbitdesk whoami", "readme-cmd-whoami", 8)
        check(re.search(r"account: *admin", got), "cmd: whoami has the user", got[:400])
        typed(p, "orbitdesk logout", "readme-cmd-logout", 8)
        check("logged out" in buffer(p.pid), "cmd: logout says so", buffer(p.pid)[-200:])
        # Ctrl+C at the question, as somebody who changed their mind.
        typed(p, 'start /wait "" orbitdesk login admin --ask', "readme-cmd-login-no", 5)
        keys("ctrl+c")
        check(until(lambda: not running(), 8, 0.5), "cmd: Ctrl+C at the question ends it", running())
        typed(p, "echo BACK-%OS%", "readme-cmd-login-no-then", 2)
        check("BACK-Windows_NT" in buffer(p.pid), "cmd: and the prompt is back", buffer(p.pid)[-200:])
        p.kill()
        p = opened("PowerShell", WORK)
        got = typed(p, "Start-Process -Wait -NoNewWindow orbitdesk -ArgumentList get-id; echo AFTER-IT", "readme-ps-get-id", 8)
        i = re.search(num, got)
        check(i and got.rfind("AFTER-IT") > i.start(), "PowerShell: `Start-Process -Wait -NoNewWindow` shows the ID, and waits", got[:300])
        got = typed(p, '$i = orbitdesk get-id | Out-String; "is [$($i.Trim())]"', "readme-ps-out-string", 6)
        check(re.search(r"is \[.*" + num + r"\]", got), "PowerShell: `| Out-String` reads it into a variable", got[:300])
        got = typed(p, "orbitdesk login admin", "readme-ps-login", 5)
        m = re.search(r"Start-Process -Wait -NoNewWindow orbitdesk -ArgumentList login, ?admin, ?--ask", got)
        check(m, "PowerShell: `login` says how", got[:700])
        typed(p, "Start-Process -Wait -NoNewWindow orbitdesk -ArgumentList login,admin,--ask", "readme-ps-login-ask", 6)
        check("Password for admin" in buffer(p.pid)[-400:], "PowerShell: the line it names asks", buffer(p.pid)[-300:])
        press_keys("live-admin-pass-10")
        keys("enter")
        check(until(lambda: "logged in as" in buffer(p.pid), 20, 0.5), "PowerShell: and logs in", buffer(p.pid)[-300:])
        check("live-admin-pass" not in buffer(p.pid), "PowerShell: the password doesn't show")
        shot("terminal-readme-ps-logged-in")
        cli("t", "logout", quiet=True)
        p.kill()
    finally:
        os.environ["PATH"] = path
        sh("taskkill /F /IM orbitdesk.exe", quiet=True)


@part
def administrator_rights_from_a_typed_host():
    """Somebody without administrator rights types `orbitdesk host`; a visitor asks for them and they say yes. The new one isn't the terminal's."""
    exe = person.make()
    c = person.HOME / "AppData/Roaming/orbitdesk/config.json"
    person.run(f'"{exe}" set-password {PW}', 30)
    s = json.loads(c.read_text(encoding="utf-8"))
    s.update(server=f"ws://{SERVER}", lan_discovery=False, direct_access=False, check_updates=False, language="en")
    c.write_text(json.dumps(s), encoding="utf-8")
    # Windows' question is answered with yes by its own setting: this is a throwaway machine.
    ps("Set-ItemProperty HKLM:\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Policies\\System ConsentPromptBehaviorAdmin 0", quiet=True)
    for shell in ("cmd", "PowerShell"):
        was = {w[0] for w in windows()}
        person.run(f'cd /d "{exe.parent}"\r\nstart "typed" ' + ('cmd.exe /k "mode con cols=120 lines=45"' if shell == "cmd" else 'powershell.exe -NoProfile -NoExit'), ORBITDESK_TEST_NO_REBOOT="1")
        w = until(lambda: next((w for w in windows() if w[2] == "ConsoleWindowClass" and w[0] not in was), None), 20, 0.5)
        if not check(w, f"{shell} of a person without administrator rights (the check itself works)", [x[2:4] for x in windows()][:12]):
            continue
        pid = W.DWORD()
        u.GetWindowThreadProcessId(W.HWND(w[0]), C.byref(pid))
        time.sleep(3)
        u.SetWindowPos(W.HWND(w[0]), None, 0, 0, 0, 0, 0x5)
        click_at(300, 12)
        press_keys(".\\orbitdesk host")
        keys("enter")
        first = until(lambda: next((x for x, l in orbitdesks().items() if "undo-watch" not in l), None), 20, 0.5)
        time.sleep(6)
        words_ = buffer(pid.value)
        shot(f"terminal-person-{shell}")
        # Another account's console can't be read from here: what it shows is in the picture.
        check(first and not elevated(first), f"{shell}: the host typed there, without administrator rights", (first, words_[-300:]))
        i = json.loads(c.read_text(encoding="utf-8")).get("last_id")
        f = Flashes()
        v = visitor("v", i, "--action", "elevate", "--wait", "15", log=f"v-elevate-{shell}")
        v.done(60)
        time.sleep(6)
        now = {x: l for x, l in orbitdesks().items() if "undo-watch" not in l}
        new = [x for x in now if elevated(x)]
        got = f.end()
        shot(f"terminal-elevated-{shell}")
        check(first not in now and new, f"{shell}: answered yes, the one with administrator rights took over", now)
        check(not got, f"{shell}: and brought no console window", got)
        after = buffer(pid.value)
        note(f"{shell}: the terminal then", after[-400:])
        u.PostMessageW(W.HWND(w[0]), 0x10, 0, 0)
        gone = until(lambda: w[0] not in {x[0] for x in windows()}, 10, 0.5)
        time.sleep(6)
        check(gone and new and new[0] in orbitdesks(), f"{shell}: the terminal closed, it stays", (gone, orbitdesks()))
        v = visitor("v", i, "--wait", "2", "--snapshot", OUT / f"terminal-elevated-{shell}-seen.png", log=f"v-after-{shell}")
        v.done(40)
        check("connected;" in v.text(), f"{shell}: and takes the visitor again", v.text()[-300:])
        sh("taskkill /F /IM orbitdesk.exe", quiet=True)
        time.sleep(1)


@part
def no_console_flashes():
    """Started as people start it: no console window, not even for a moment."""
    d = H["this version"]
    # That it would be seen: a console window of half a second.
    f = Flashes()
    subprocess.Popen(["cmd.exe", "/c", "title seen & ping -n 2 127.0.0.1 >nul"], creationflags=subprocess.CREATE_NEW_CONSOLE).wait()
    got = f.end()
    check(got, "a console window of a moment is seen (the check itself works)", (got, f.looks))

    def watched(what, do, wait=8):
        f = Flashes()
        do()
        time.sleep(wait)
        a, got = running(), f.end()
        check(a and not got, f"{what}: no console window", (a, got, f"looked {f.looks} times"))
        sh("taskkill /F /IM orbitdesk.exe", quiet=True)
        time.sleep(1)
    e = env_of("t")
    shell32 = C.WinDLL("shell32")
    os.environ.update({k: e[k] for k in e if k.startswith("ORBITDESK")})
    watched("the app by a double click", lambda: shell32.ShellExecuteW(None, "open", str(d / "orbitdesk.exe"), None, str(d), 1))
    watched("with --tray, as at the start of Windows", lambda: shell32.ShellExecuteW(None, "open", str(d / "orbitdesk.exe"), "--tray", str(d), 1))
    watched("`host` by a shortcut", lambda: shell32.ShellExecuteW(None, "open", str(d / "orbitdesk.exe"), "host", str(d), 1))
    for k in [k for k in os.environ if k.startswith("ORBITDESK")]:
        os.environ.pop(k)
    # The service, for this person and for the system. It is refused from a folder that others can change.
    exe, d = d / "orbitdesk.exe", pathlib.Path(r"C:\Program Files\Orbitdesk-live")
    d.mkdir(exist_ok=True)
    shutil.copy(exe, d / "orbitdesk.exe")
    sh(f'icacls "{d}" /setowner *S-1-5-32-544 /T', quiet=True)
    # And without the entry that the folder's maker got.
    sh(f'icacls "{d}" /reset /T', quiet=True)
    note("who may change that folder", sh(f'icacls "{d}" & icacls "{d}\\orbitdesk.exe"', quiet=True)[1][-900:])
    live.APP = str(d / "orbitdesk.exe")
    win_service.own("set-password", PW, quiet=True)
    for what, args in (("the service", ()),):
        f = Flashes()
        c, out = win_service.own("service", "install", *args)
        until(lambda: "--service" in win_service.procs(), 20, 1)
        time.sleep(3)
        got, r = f.end(), win_service.procs()
        check(c == 0 and "--service" in r and not got, f"{what}, installed and started: no console window", (got, out[-200:], r[:300]))
        line = ps(r"(Get-ItemProperty HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Run).PSObject.Properties | ? Value -like '*orbitdesk*' | % Value", quiet=True)[1].strip()
        if line:
            sh("taskkill /F /IM orbitdesk.exe", quiet=True)
            watched("what Windows starts at sign-in: " + line.replace(str(d), ""), lambda: subprocess.Popen(line, creationflags=0x8))
        if "Orbitdesk" in sh("sc query Orbitdesk", quiet=True)[1]:
            f = Flashes()
            sh("sc stop Orbitdesk", quiet=True)
            time.sleep(6)
            sh("sc start Orbitdesk", quiet=True)
            until(lambda: "--service" in win_service.procs(), 20, 1)
            time.sleep(3)
            got = f.end()
            check(not got and "--service" in win_service.procs(), "the system's service stopped and started: no console window", (got, win_service.procs()[:200]))
        win_service.own("service", "uninstall", quiet=True)
        time.sleep(2)


if __name__ == "__main__":
    main()
